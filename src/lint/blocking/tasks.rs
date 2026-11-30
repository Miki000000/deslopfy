//! Async rules about work that outlives a call: an HTTP client that waits forever, and a spawned
//! task whose outcome nobody reads.

use ra_ap_syntax::ast::{self, AstNode as _, HasArgList as _, HasName as _};
use ra_ap_syntax::{SyntaxKind, SyntaxNode};

use super::super::Findings;
use super::super::flow;
use super::super::paths::Uses;

const NO_TIMEOUT: &str = "http-no-timeout";
const IGNORED: &str = "ignored-task-result";
/// `connect_timeout` is left out: it does not bound a response that hangs after connecting.
const TIMEOUTS: [&str; 2] = ["timeout", "read_timeout"];
/// Constructors of a client that has no timeout until one is set.
const CLIENTS: [&[&str]; 4] = [
    &["reqwest", "Client", "new"],
    &["reqwest", "get"],
    &["reqwest", "blocking", "Client", "new"],
    &["reqwest", "blocking", "get"],
];
/// Constructors of a builder: only a chain that goes on to `.build()` is judged.
const BUILDERS: [&[&str]; 4] = [
    &["reqwest", "Client", "builder"],
    &["reqwest", "ClientBuilder", "new"],
    &["reqwest", "blocking", "Client", "builder"],
    &["reqwest", "blocking", "ClientBuilder", "new"],
];

pub fn check(cx: &mut Findings<'_>, root: &SyntaxNode, uses: &Uses) {
    for call in root.descendants().filter_map(ast::CallExpr::cast) {
        if cx.in_test(call.syntax()) {
            continue;
        }
        let Some((callee, full)) = resolved_callee(&call, uses) else {
            continue;
        };
        let at = callee.syntax().text_range().start().into();
        let shown = full.join("::");
        if CLIENTS.iter().any(|known| full == **known) && !requests_all_timed(&call) {
            cx.at(
                at,
                NO_TIMEOUT,
                format!("`{shown}(..)` builds an HTTP client with no timeout, so a server that stops answering hangs the request forever; build the client with `.timeout(..)`"),
            );
        } else if BUILDERS.iter().any(|known| full == **known)
            && builds_without_timeout(&call)
            && !requests_all_timed(&call)
        {
            cx.at(
                at,
                NO_TIMEOUT,
                format!("`{shown}(..)` is built without `.timeout(..)`, so a server that stops answering hangs the request forever; add `.timeout(..)` (not only `.connect_timeout(..)`) before `.build()`"),
            );
        }
    }
    for stmt in root.descendants().filter_map(ast::Stmt::cast) {
        if cx.in_test(stmt.syntax()) {
            continue;
        }
        if let Some(msg) = ignored_result(&stmt, uses) {
            cx.at(stmt.syntax().text_range().start().into(), IGNORED, msg);
        }
    }
}

fn resolved_callee(call: &ast::CallExpr, uses: &Uses) -> Option<(ast::PathExpr, Vec<String>)> {
    let ast::Expr::PathExpr(callee) = call.expr()? else {
        return None;
    };
    let full = uses.resolve(&callee.path()?)?;
    Some((callee, full))
}

/// Whether the method chain that starts at the builder reaches `.build()` without a timeout.
fn builds_without_timeout(start: &ast::CallExpr) -> bool {
    let mut node = start.syntax().clone();
    let (mut built, mut timed) = (false, false);
    while let Some(parent) = node.parent().and_then(ast::MethodCallExpr::cast) {
        let named = parent.name_ref().map(|name| name.text().to_owned());
        built |= named.as_deref() == Some("build");
        timed |= named.is_some_and(|name| TIMEOUTS.contains(&name.as_str()));
        node = parent.syntax().clone();
    }
    built && !timed
}

fn is_spawn(call: &ast::CallExpr, uses: &Uses) -> Option<Vec<String>> {
    let (_, full) = resolved_callee(call, uses)?;
    matches!(
        full.last().map(String::as_str),
        Some("spawn" | "spawn_blocking")
    )
    .then_some(full)
}

fn is_tokio_spawn(full: &[String]) -> bool {
    matches!(
        full.iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .as_slice(),
        ["tokio", "spawn"] | ["tokio", "task", "spawn"]
    )
}

fn ignored_result(stmt: &ast::Stmt, uses: &Uses) -> Option<String> {
    match stmt {
        ast::Stmt::ExprStmt(stmt) => {
            let expr = stmt.expr()?;
            if let ast::Expr::CallExpr(call) = &expr {
                return dropped_call(call, uses);
            }
            let ast::Expr::AwaitExpr(awaited) = expr else {
                return None;
            };
            lost_closure_result(&awaited.expr()?, uses)
        }
        ast::Stmt::LetStmt(binding) => {
            matches!(binding.pat()?, ast::Pat::WildcardPat(_)).then_some(())?;
            let init = binding.initializer()?;
            if let ast::Expr::CallExpr(call) = &init
                && is_spawn(call, uses).is_some_and(|full| is_tokio_spawn(&full))
            {
                return Some(DISCARDED.to_owned());
            }
            if let Some(msg) = lost_closure_result(&init, uses) {
                return Some(msg);
            }
            let handle = handle_of(&init)?;
            spawned(&handle, uses).then(|| DISCARDED.to_owned())
        }
        ast::Stmt::Item(_) => None,
    }
}

const DISCARDED: &str = "`let _ =` on a spawned task discards its error or panic; await the handle and handle its result, or log inside the task";

/// A bare call statement: `drop(handle)`, a task block that drops its `?`, or a thread whose `Result` is lost.
fn dropped_call(call: &ast::CallExpr, uses: &Uses) -> Option<String> {
    if let Some(handle) = dropped_handle(call) {
        return (spawned(&handle, uses) || declared_join_handle(&handle)).then(|| {
            "`drop(handle)` of a spawned task discards its error or panic; await the handle and handle its result, or log inside the task".to_owned()
        });
    }
    if let Some(msg) = lost_closure_result(&ast::Expr::CallExpr(call.clone()), uses) {
        return Some(msg);
    }
    let full = is_spawn(call, uses).filter(|full| is_tokio_spawn(full))?;
    let ast::Expr::BlockExpr(block) = call.arg_list()?.args().next()? else {
        return None;
    };
    (block.async_token().is_some() && uses_question_mark(&block)).then(|| {
        format!("`{}(async {{ .. ? }})` drops the task's `Result`, so its error vanishes unseen; await the handle and handle the result, or log inside the task", full.join("::"))
    })
}

/// The argument of a call to `drop`.
fn dropped_handle(call: &ast::CallExpr) -> Option<ast::Expr> {
    let ast::Expr::PathExpr(callee) = call.expr()? else {
        return None;
    };
    let name = callee.path()?.segment()?.name_ref()?;
    (name.text() == "drop").then_some(())?;
    call.arg_list()?.args().next()
}

/// A name declared as a `JoinHandle` by a parameter or a typed `let`.
fn declared_join_handle(handle: &ast::Expr) -> bool {
    let ast::Expr::PathExpr(path) = handle else {
        return false;
    };
    let Some(name) = path.path().and_then(|path| path.as_single_name_ref()) else {
        return false;
    };
    let is_handle_type = |ty: Option<ast::Type>| {
        ty.is_some_and(|ty| ty.syntax().text().to_string().contains("JoinHandle"))
    };
    let named = |pat: Option<ast::Pat>| matches!(pat, Some(ast::Pat::IdentPat(ident)) if ident.name().is_some_and(|n| n.text() == name.text()));
    path.syntax()
        .ancestors()
        .find_map(ast::Fn::cast)
        .is_some_and(|func| {
            func.syntax().descendants().any(|node| {
                match (ast::Param::cast(node.clone()), ast::LetStmt::cast(node)) {
                    (Some(param), _) => named(param.pat()) && is_handle_type(param.ty()),
                    (_, Some(binding)) => named(binding.pat()) && is_handle_type(binding.ty()),
                    _ => false,
                }
            })
        })
}

/// A thread or blocking task whose closure returns a `Result` and whose handle is not kept.
fn lost_closure_result(expr: &ast::Expr, uses: &Uses) -> Option<String> {
    let ast::Expr::CallExpr(call) = expr else {
        return None;
    };
    let full = is_spawn(call, uses)?;
    let blocking = full.last().is_some_and(|last| last == "spawn_blocking");
    let thread = full.ends_with(&["thread".to_owned(), "spawn".to_owned()]);
    if !(blocking || thread) {
        return None;
    }
    let ast::Expr::ClosureExpr(closure) = call.arg_list()?.args().next()? else {
        return None;
    };
    closure_returns_result(&closure, blocking).then(|| {
        format!("`{}(..)` runs a closure that returns a `Result` and drops its handle, so its error vanishes unseen; keep the handle and handle the result, or log inside the closure", full.join("::"))
    })
}

fn closure_returns_result(closure: &ast::ClosureExpr, blocking: bool) -> bool {
    if closure
        .ret_type()
        .and_then(|arrow| arrow.ty())
        .is_some_and(|ty| ty.syntax().text().to_string().contains("Result"))
    {
        return true;
    }
    let tail = match closure.body() {
        Some(ast::Expr::BlockExpr(block)) => block.tail_expr(),
        other => other,
    };
    let Some(ast::Expr::CallExpr(last)) = tail else {
        return false;
    };
    let Some(ast::Expr::PathExpr(callee)) = last.expr() else {
        return false;
    };
    let Some(name) = callee.path().and_then(|path| path.segment()?.name_ref()) else {
        return false;
    };
    name.text() == "Ok" || (blocking && crate_fn_returns_result(closure, &name))
}

/// Same-file lookup of a function by name; a callee in another file is not seen.
fn crate_fn_returns_result(closure: &ast::ClosureExpr, name: &ast::NameRef) -> bool {
    closure.syntax().ancestors().last().is_some_and(|root| {
        root.descendants().filter_map(ast::Fn::cast).any(|func| {
            func.name().is_some_and(|n| n.text() == name.text())
                && func
                    .ret_type()
                    .and_then(|arrow| arrow.ty())
                    .is_some_and(|ty| ty.syntax().text().to_string().contains("Result"))
        })
    })
}

/// Whether the request chain starting at this constructor sets `.timeout(..)`, or the client bound by its `let` only makes requests that do.
fn requests_all_timed(ctor: &ast::CallExpr) -> bool {
    if request_has_timeout(ctor.syntax()) {
        return true;
    }
    let Some(binding) = ctor.syntax().ancestors().find_map(ast::LetStmt::cast) else {
        return false;
    };
    let Some(ast::Pat::IdentPat(ident)) = binding.pat() else {
        return false;
    };
    let (Some(name), Some(func)) = (
        ident.name(),
        ctor.syntax().ancestors().find_map(ast::Fn::cast),
    ) else {
        return false;
    };
    let uses: Vec<_> = func
        .syntax()
        .descendants()
        .filter_map(ast::PathExpr::cast)
        .filter(|path| {
            path.path()
                .and_then(|path| path.as_single_name_ref())
                .is_some_and(|used| used.text() == name.text())
        })
        .collect();
    !uses.is_empty() && uses.iter().all(|used| request_has_timeout(used.syntax()))
}

/// Whether the method chain that starts at the client sets `.timeout(..)`.
fn request_has_timeout(client: &SyntaxNode) -> bool {
    let mut node = client.clone();
    let mut timed = false;
    let mut chained = false;
    while let Some(parent) = node.parent().and_then(ast::MethodCallExpr::cast) {
        if parent.receiver().is_none_or(|recv| *recv.syntax() != node) {
            break;
        }
        chained = true;
        timed |= parent
            .name_ref()
            .is_some_and(|name| name.text() == "timeout");
        node = parent.syntax().clone();
    }
    chained && timed
}

/// `handle` of `handle.await` and `handle.join()`.
fn handle_of(waited: &ast::Expr) -> Option<ast::Expr> {
    if let ast::Expr::AwaitExpr(awaited) = waited {
        return awaited.expr();
    }
    let ast::Expr::MethodCallExpr(joined) = waited else {
        return None;
    };
    joined
        .name_ref()
        .filter(|name| name.text() == "join")
        .and_then(|_| joined.receiver())
}

/// A spawn call, or a name initialized by one.
fn spawned(handle: &ast::Expr, uses: &Uses) -> bool {
    if let ast::Expr::CallExpr(call) = handle {
        return is_spawn(call, uses).is_some();
    }
    let ast::Expr::PathExpr(path) = handle else {
        return false;
    };
    matches!(
        flow::let_init(path),
        Some(ast::Expr::CallExpr(call)) if is_spawn(&call, uses).is_some()
    )
}

/// Whether a `?` in the block returns from the block itself, not from a nested closure or task.
fn uses_question_mark(block: &ast::BlockExpr) -> bool {
    block
        .syntax()
        .descendants()
        .filter(|node| node.kind() == SyntaxKind::TRY_EXPR)
        .any(|node| {
            node.ancestors()
                .skip(1)
                .find(is_body_boundary)
                .is_some_and(|owner| owner == *block.syntax())
        })
}

fn is_body_boundary(node: &SyntaxNode) -> bool {
    matches!(node.kind(), SyntaxKind::FN | SyntaxKind::CLOSURE_EXPR)
        || ast::BlockExpr::cast(node.clone()).is_some_and(|block| block.async_token().is_some())
}
