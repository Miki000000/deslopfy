//! Async rules about work that outlives a call: an HTTP client that waits forever, and a spawned
//! task whose outcome nobody reads.

use ra_ap_syntax::ast::{self, AstNode as _, HasArgList as _};
use ra_ap_syntax::{SyntaxKind, SyntaxNode};

use super::super::Findings;
use super::super::flow;
use super::super::paths::Uses;

const NO_TIMEOUT: &str = "http-no-timeout";
const IGNORED: &str = "ignored-task-result";
const TIMEOUTS: [&str; 3] = ["timeout", "connect_timeout", "read_timeout"];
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
        if CLIENTS.iter().any(|known| full == **known) {
            cx.at(
                at,
                NO_TIMEOUT,
                format!("`{shown}(..)` builds an HTTP client with no timeout, so a server that stops answering hangs the request forever; build the client with `.timeout(..)`"),
            );
        } else if BUILDERS.iter().any(|known| full == **known) && builds_without_timeout(&call) {
            cx.at(
                at,
                NO_TIMEOUT,
                format!("`{shown}(..)` is built without `.timeout(..)`, so a server that stops answering hangs the request forever; add `.timeout(..)` before `.build()`"),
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
            let ast::Expr::CallExpr(call) = stmt.expr()? else {
                return None;
            };
            let full = is_spawn(&call, uses).filter(|full| is_tokio_spawn(full))?;
            let ast::Expr::BlockExpr(block) = call.arg_list()?.args().next()? else {
                return None;
            };
            (block.async_token().is_some() && uses_question_mark(&block)).then(|| {
                format!("`{}(async {{ .. ? }})` drops the task's `Result`, so its error vanishes unseen; await the handle and handle the result, or log inside the task", full.join("::"))
            })
        }
        ast::Stmt::LetStmt(binding) => {
            matches!(binding.pat()?, ast::Pat::WildcardPat(_)).then_some(())?;
            let handle = handle_of(&binding.initializer()?)?;
            spawned(&handle, uses).then(|| {
                "`let _ =` on a spawned task discards its error or panic; await the handle and handle its result, or log inside the task".to_owned()
            })
        }
        ast::Stmt::Item(_) => None,
    }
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
