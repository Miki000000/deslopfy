//! Rules about `Result`s that vanish: dropped on purpose, or matched and ignored.

use ra_ap_syntax::SyntaxNode;
use ra_ap_syntax::ast::{self, AstNode as _, HasArgList as _, HasGenericArgs as _, HasName as _};

use super::Findings;
use super::flow;
use super::paths::{Uses, segments};
use super::project::{CrateFacts, FileFacts};

const DROP_RULE: &str = "drop-call-result";
const SWALLOW_RULE: &str = "swallowed-error";
const DEFAULT_RULE: &str = "result-to-default";
/// Methods that turn a `Result` into a plain value, dropping the error on the way.
const DEFAULTING: [&str; 5] = [
    "unwrap_or_default",
    "unwrap_or",
    "unwrap_or_else",
    "map_or",
    "map_or_else",
];
/// Methods that reshape a `Result` and keep it one, so the call before them is still the source.
const PASSTHROUGH: [&str; 6] = ["map", "map_err", "and_then", "inspect", "inspect_err", "ok"];
/// Std-library prefixes whose functions all return `io::Result`.
const IO_MODULES: [&[&str]; 4] = [&["std", "fs"], &["std", "io"], &["tokio", "fs"], &["dunce"]];
/// Builders whose chain ends in a `Result`: `spawn` and `build`.
const FALLIBLE_BUILDERS: [&[&str]; 3] = [
    &["std", "thread", "Builder", "new"],
    &["reqwest", "Client", "builder"],
    &["reqwest", "ClientBuilder", "new"],
];
/// Names that return a `Result` wherever they come from, so a same-named method of this crate
/// with the same arity cannot excuse them: the collision is exactly what this list is for.
const FALLIBLE: [&str; 14] = [
    "send",
    "try_send",
    "send_timeout",
    "recv",
    "try_recv",
    "recv_timeout",
    "write",
    "write_all",
    "write_fmt",
    "write_str",
    "flush",
    "sync_all",
    "sync_data",
    "set_len",
];
/// External calls whose value is not a `Result`, or is one nobody needs, so dropping it is fine.
const INFALLIBLE: [&str; 12] = [
    "remove",
    "insert",
    "take",
    "replace",
    "pop",
    "swap_remove",
    "spawn",
    "unwrap",
    "expect",
    "unwrap_or",
    "unwrap_or_else",
    "unwrap_or_default",
];

pub fn check(
    cx: &mut Findings<'_>,
    root: &SyntaxNode,
    uses: &Uses,
    file: &FileFacts<'_>,
    path: &str,
) {
    swallowed_errors(cx, root, uses);
    log_and_propagate(cx, root);
    if let Some(facts) = file.facts {
        dropped_results(cx, root, uses, facts);
        if !is_bench_or_build_script(path) {
            results_to_default(cx, root, uses, facts);
            error_to_none(cx, root, uses, facts);
        }
    }
}

/// Benchmarks and build scripts are not the shipped program: a failed read there stops a
/// build or skews a number, it does not corrupt a running service.
fn is_bench_or_build_script(path: &str) -> bool {
    let under_src = path.starts_with("src/") || path.contains("/src/");
    let file = path.rsplit('/').next().unwrap_or_default();
    !under_src && (path.starts_with("benches/") || path.contains("/benches/") || file == "build.rs")
}

fn start(node: &SyntaxNode) -> usize {
    node.text_range().start().into()
}

/// `drop(x)` is judged by every criterion; `let _x = x` by the first two only, since a name
/// with an underscore is how RAII guards (`let _guard = span.enter()`) are written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    DropArg,
    UnderscoreLet,
}

fn dropped_results(cx: &mut Findings<'_>, root: &SyntaxNode, uses: &Uses, facts: &CrateFacts) {
    for call in root.descendants().filter_map(ast::CallExpr::cast) {
        let args: Vec<ast::Expr> = call
            .arg_list()
            .into_iter()
            .flat_map(|list| list.args())
            .collect();
        let [arg] = args.as_slice() else { continue };
        if !is_drop(&call, uses) {
            continue;
        }
        let value = peel(arg.clone());
        let judged = if let ast::Expr::PathExpr(path) = &value {
            only_read_here(path).then(|| flow::let_init(path)).flatten()
        } else {
            Some(value)
        };
        let name = judged.and_then(|expr| fallible_name(&expr, Position::DropArg, uses, facts));
        if let Some(name) = name {
            cx.at(
                start(call.syntax()),
                DROP_RULE,
                format!("`drop(..)` throws away the `Result` of `{name}`; propagate it with `?`, log it, or branch on `.is_err()`"),
            );
        }
    }
    dropped_ok_statements(cx, root, uses, facts);
    for binding in root.descendants().filter_map(ast::LetStmt::cast) {
        let pat = binding.pat();
        let underscored = if let Some(ast::Pat::IdentPat(ident)) = &pat {
            ident
                .name()
                .is_some_and(|name| name.text().len() > 1 && name.text().starts_with('_'))
        } else {
            matches!(pat, Some(ast::Pat::WildcardPat(_)))
        };
        let name = binding
            .initializer()
            .and_then(|init| fallible_name(&init, Position::UnderscoreLet, uses, facts));
        if underscored && let Some(name) = name {
            cx.at(
                start(binding.syntax()),
                DROP_RULE,
                format!("`let _ = ..` throws away the `Result` of `{name}`; propagate it with `?`, log it, or branch on `.is_err()`"),
            );
        }
    }
}

fn dropped_ok_statements(
    cx: &mut Findings<'_>,
    root: &SyntaxNode,
    uses: &Uses,
    facts: &CrateFacts,
) {
    for stmt in root.descendants().filter_map(ast::ExprStmt::cast) {
        let Some(ast::Expr::MethodCallExpr(call)) = stmt.expr().map(peel) else {
            continue;
        };
        let handles_error = call
            .name_ref()
            .is_some_and(|name| name.text() == "unwrap_or_else")
            && (diverges(&call, uses, facts) || logs_its_error(&call));
        if !handles_error
            && call
                .name_ref()
                .is_some_and(|name| name.text() == "ok" || DEFAULTING.contains(&name.text()))
            && let Some(source) = call
                .receiver()
                .and_then(|receiver| fallible_source(&receiver, uses, facts))
        {
            cx.at(
                start(call.syntax()),
                DROP_RULE,
                format!("this statement throws away the `Result` of `{source}` with its error; propagate it with `?`, log it, or branch on `.is_err()`"),
            );
        }
    }
}

fn is_drop(call: &ast::CallExpr, uses: &Uses) -> bool {
    call.expr()
        .and_then(|callee| uses.resolve_expr_at(&callee, None))
        .is_some_and(|full| {
            matches!(
                full.iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .as_slice(),
                ["drop"] | ["std", "mem", "drop"]
            )
        })
}

/// Without a `?`: strips the `.await`s and parentheses around a value.
fn peel(mut expr: ast::Expr) -> ast::Expr {
    loop {
        let inner = if let ast::Expr::AwaitExpr(awaited) = &expr {
            awaited.expr()
        } else if let ast::Expr::ParenExpr(paren) = &expr {
            paren.expr()
        } else {
            None
        };
        match inner {
            Some(inner) => expr = inner,
            None => return expr,
        }
    }
}

/// Whether `path` is the only read of its binding in the function, so what the binding holds
/// is dropped unseen.
fn only_read_here(path: &ast::PathExpr) -> bool {
    let Some(name) = path.path().and_then(|full| full.as_single_name_ref()) else {
        return false;
    };
    let Some(body) = path.syntax().ancestors().find_map(ast::Fn::cast) else {
        return false;
    };
    let reads = body
        .syntax()
        .descendants()
        .filter_map(ast::PathExpr::cast)
        .filter(|other| {
            other
                .path()
                .and_then(|full| full.as_single_name_ref())
                .is_some_and(|other_name| other_name.text() == name.text())
        })
        .count();
    reads == 1
}

fn arg_count(args: Option<ast::ArgList>) -> usize {
    args.map_or(0, |list| list.args().count())
}

/// The name of the call in `expr` if it is expected to return a `Result` that is being lost.
fn fallible_name(
    expr: &ast::Expr,
    position: Position,
    uses: &Uses,
    facts: &CrateFacts,
) -> Option<String> {
    let expr = peel(expr.clone());
    let (name, known) = if let ast::Expr::MethodCallExpr(call) = &expr {
        let name = call.name_ref()?.text().to_owned();
        if name == "collect" && !collects_into_result(call) {
            return None;
        }
        if starts_in_thread_builder(&expr, uses) {
            return Some(name);
        }
        let arity = arg_count(call.arg_list());
        let known = facts.method_returns.get(&(name.clone(), arity)).copied();
        (name, known)
    } else if let ast::Expr::CallExpr(call) = &expr {
        let ast::Expr::PathExpr(callee) = call.expr()? else {
            return None;
        };
        let path = callee.path()?;
        let name = segments(&path)?.pop()?;
        let arity = arg_count(call.arg_list());
        let known = if facts.owns(&path, uses, None)? {
            Some(
                facts
                    .function_returns
                    .get(&(name.clone(), arity))
                    .copied()?,
            )
        } else {
            None
        };
        (name, known)
    } else {
        return None;
    };
    if FALLIBLE.contains(&name.as_str()) {
        return Some(name);
    }
    match known {
        Some(returns_result) => returns_result.then_some(name),
        None => {
            (position == Position::DropArg && !INFALLIBLE.contains(&name.as_str())).then_some(name)
        }
    }
}

/// Whether a `collect()` is spelled to build a `Result`, by turbofish or by the type of the
/// `let` it initializes; without either, nothing says it is one and `Vec<_>` is the usual target.
fn collects_into_result(call: &ast::MethodCallExpr) -> bool {
    let outer_is_result = |ty: &ast::Type| {
        matches!(ty, ast::Type::PathType(path)
            if path.path().and_then(|full| full.segment()?.name_ref()).is_some_and(|name| name.text() == "Result"))
    };
    let turbofish = call.generic_arg_list().is_some_and(|args| {
        args.generic_args()
            .filter_map(|arg| ast::TypeArg::cast(arg.syntax().clone()))
            .filter_map(|arg| arg.ty())
            .any(|ty| outer_is_result(&ty))
    });
    let annotated = call
        .syntax()
        .parent()
        .and_then(ast::LetStmt::cast)
        .and_then(|binding| binding.ty())
        .is_some_and(|ty| outer_is_result(&ty));
    turbofish || annotated
}

/// `std::thread::Builder::new()…spawn(..)` returns an `io::Result` however it is spelled.
fn starts_in_thread_builder(expr: &ast::Expr, uses: &Uses) -> bool {
    chain_start(expr, uses).is_some_and(|full| full == ["std", "thread", "Builder", "new"])
}

/// The resolved path of the call a method chain starts with.
fn chain_start(expr: &ast::Expr, uses: &Uses) -> Option<Vec<String>> {
    flow::chain_of(expr.syntax())
        .root
        .and_then(|root| root.expr())
        .and_then(|callee| uses.resolve_expr_at(&callee, None))
}

fn results_to_default(cx: &mut Findings<'_>, root: &SyntaxNode, uses: &Uses, facts: &CrateFacts) {
    for call in root.descendants().filter_map(ast::MethodCallExpr::cast) {
        let Some(method) = call.name_ref() else {
            continue;
        };
        let propagated = call
            .syntax()
            .parent()
            .is_some_and(|parent| parent.kind() == ra_ap_syntax::SyntaxKind::TRY_EXPR);
        if !DEFAULTING.contains(&method.text())
            || propagated
            || is_statement(&call)
            || cx.in_test(call.syntax())
        {
            continue;
        }
        if method.text() == "unwrap_or_else" && diverges(&call, uses, facts) {
            continue;
        }
        let Some(source) = call
            .receiver()
            .and_then(|receiver| fallible_source(&receiver, uses, facts))
        else {
            continue;
        };
        if falls_back_to_input(&call, facts) {
            cx.at(
                start(method.syntax()),
                SWALLOW_RULE,
                format!("`{source}` falls back to its own input on error, so the cause is lost and any later check on it (containment, dedup) would see the unresolved value; match the expected error or justify it in a `lint-allow`"),
            );
            continue;
        }
        let msg = if logs_its_error(&call) {
            format!(
                "`{source}` falls back to a made-up default; the error is logged but the program carries on with wrong data; propagate with `?` or match the expected error (e.g. `NotFound`)"
            )
        } else {
            format!(
                "`{source}` fails into a default with no trace, so the cause is lost and the program carries on with wrong data; propagate with `?`, match the expected error (e.g. `NotFound`) and log or return the rest, or justify the fallback in a `lint-allow`"
            )
        };
        cx.at(start(method.syntax()), DEFAULT_RULE, msg);
    }
}

/// `.ok()` that keeps the `Option`: the error becomes `None` and its cause is gone. When the
/// `Option` is turned into a default at once, `result-to-default` owns the finding.
fn error_to_none(cx: &mut Findings<'_>, root: &SyntaxNode, uses: &Uses, facts: &CrateFacts) {
    for call in root.descendants().filter_map(ast::MethodCallExpr::cast) {
        if call.name_ref().is_none_or(|name| name.text() != "ok")
            || is_statement(&call)
            || feeds_default(&call)
            || cx.in_test(call.syntax())
        {
            continue;
        }
        let Some(source) = call
            .receiver()
            .and_then(|receiver| fallible_source(&receiver, uses, facts))
        else {
            continue;
        };
        cx.at(
            call.name_ref().map_or_else(|| start(call.syntax()), |name| start(name.syntax())),
            SWALLOW_RULE,
            format!("`{source}` turns its error into `None`, so the cause (not found, permission, corrupt data) is lost; propagate with `?`, match the expected error and log or return the rest, or justify it in a `lint-allow`"),
        );
    }
}

/// Whether the method called on `call`'s value is one of the defaulting ones.
fn feeds_default(call: &ast::MethodCallExpr) -> bool {
    let mut current = call.clone();
    while let Some(outer) = current
        .syntax()
        .parent()
        .and_then(ast::MethodCallExpr::cast)
        .filter(|outer| {
            outer
                .receiver()
                .is_some_and(|inner| inner.syntax() == current.syntax())
        })
    {
        let Some(name) = outer.name_ref() else {
            return false;
        };
        if DEFAULTING.contains(&name.text()) {
            return true;
        }
        if !PASSTHROUGH.contains(&name.text()) {
            return false;
        }
        current = outer;
    }
    false
}

/// Calls that turn a value into its canonical form of the same type, so falling back to the
/// input says "left as it was". `read_to_string(&path).unwrap_or(path)` is not one: the path's
/// text would stand in for the file's contents.
const NORMALIZERS: [&str; 6] = [
    "canonicalize",
    "read_link",
    "resolve_symlink",
    "decode",
    "unescape",
    "normalize",
];
/// What a `Result` can pass through and still hold the call's own output.
const KEEPS_VALUE: [&str; 4] = ["map_err", "inspect", "inspect_err", "ok"];

/// `f(&x).unwrap_or(x)`: the fallback is the very value the failed call was given, possibly
/// copied (`x.clone()`, `.to_owned()`, `.to_path_buf()`, `.into()`). Not an invented default.
fn falls_back_to_input(call: &ast::MethodCallExpr, facts: &CrateFacts) -> bool {
    let Some(bound) = fallback_binding(call) else {
        return false;
    };
    let mut source = call.receiver();
    while let Some(ast::Expr::MethodCallExpr(inner)) = &source
        && inner
            .name_ref()
            .is_some_and(|n| KEEPS_VALUE.contains(&n.text()))
    {
        source = inner.receiver();
    }
    let Some((callee, args, receiver)) = source.and_then(|expr| call_parts(&expr)) else {
        return false;
    };
    let normalizes = NORMALIZERS.contains(&callee.as_str()) || facts.identity_fns.contains(&callee);
    normalizes
        && args
            .into_iter()
            .flat_map(|list| list.args())
            .chain(receiver)
            .any(|input| copied_binding(&input).is_some_and(|given| given == bound))
}

/// The binding an `unwrap_or(x)` / `unwrap_or_else(|_| x)` falls back to, if it is just one.
fn fallback_binding(call: &ast::MethodCallExpr) -> Option<String> {
    let method = call.name_ref()?;
    let first = call.arg_list().and_then(|args| args.args().next())?;
    let fallback = match (method.text(), first) {
        ("unwrap_or", value) => value,
        ("unwrap_or_else", ast::Expr::ClosureExpr(closure)) => {
            let body = closure.body()?;
            if let ast::Expr::BlockExpr(block) = &body {
                block.stmt_list().and_then(|list| list.tail_expr())?
            } else {
                body
            }
        }
        _ => return None,
    };
    copied_binding(&fallback)
}

/// The called name, argument list and receiver (for a method) of a call expression.
fn call_parts(expr: &ast::Expr) -> Option<(String, Option<ast::ArgList>, Option<ast::Expr>)> {
    if let ast::Expr::CallExpr(invoked) = expr {
        let ast::Expr::PathExpr(callee) = invoked.expr()? else {
            return None;
        };
        let function = segments(&callee.path()?)?.pop()?;
        return Some((function, invoked.arg_list(), None));
    }
    let ast::Expr::MethodCallExpr(invoked) = expr else {
        return None;
    };
    Some((
        invoked.name_ref()?.text().to_owned(),
        invoked.arg_list(),
        invoked.receiver(),
    ))
}

/// The name `x` in `x`, `&x`, `&mut x`, `x.clone()`, `x.to_owned()`, `x.to_path_buf()`, `x.into()`.
fn copied_binding(expr: &ast::Expr) -> Option<String> {
    let mut expr = peel(expr.clone());
    loop {
        if let ast::Expr::RefExpr(reference) = &expr {
            expr = reference.expr()?;
        } else if let ast::Expr::MethodCallExpr(copy) = &expr
            && copy
                .name_ref()
                .is_some_and(|n| matches!(n.text(), "clone" | "to_owned" | "to_path_buf" | "into"))
            && copy
                .arg_list()
                .is_some_and(|list| list.args().next().is_none())
        {
            expr = copy.receiver()?;
        } else {
            break;
        }
    }
    let ast::Expr::PathExpr(path) = expr else {
        return None;
    };
    Some(path.path()?.as_single_name_ref()?.text().to_owned())
}

/// Whether the closure of an `unwrap_or_else`/`map_or_else` hands its error parameter to a log
/// or print macro, so the failure leaves a trace even though the value is still invented.
fn logs_its_error(call: &ast::MethodCallExpr) -> bool {
    const LOGGERS: [&str; 7] = [
        "error", "warn", "info", "debug", "trace", "eprintln", "eprint",
    ];
    let Some(ast::Expr::ClosureExpr(closure)) = call.arg_list().and_then(|args| args.args().next())
    else {
        return false;
    };
    let Some(ast::Pat::IdentPat(param)) = closure
        .param_list()
        .and_then(|list| list.params().next())
        .and_then(|param| param.pat())
    else {
        return false;
    };
    let Some(name) = param.name().map(|name| name.text().to_owned()) else {
        return false;
    };
    closure
        .syntax()
        .descendants()
        .filter_map(ast::MacroCall::cast)
        .filter(|mac| {
            mac.path()
                .and_then(|path| path.segment()?.name_ref())
                .is_some_and(|logger| LOGGERS.contains(&logger.text()))
        })
        .any(|mac| {
            mac.syntax()
                .text()
                .to_string()
                .split(|ch: char| !ch.is_alphanumeric() && ch != '_')
                .any(|word| word == name)
        })
}

/// A call whose value is thrown away at once; `drop-call-result` owns that case.
fn is_statement(call: &ast::MethodCallExpr) -> bool {
    call.syntax()
        .parent()
        .is_some_and(|parent| parent.kind() == ra_ap_syntax::SyntaxKind::EXPR_STMT)
}

/// Whether the closure given to `unwrap_or_else` never returns: the fallback ends the program
/// or panics, so no default is ever produced.
fn diverges(call: &ast::MethodCallExpr, uses: &Uses, facts: &CrateFacts) -> bool {
    let Some(ast::Expr::ClosureExpr(closure)) = call.arg_list().and_then(|args| args.args().next())
    else {
        return false;
    };
    let last = match closure.body() {
        Some(ast::Expr::BlockExpr(block)) => block.stmt_list().and_then(|list| {
            list.tail_expr().or_else(|| {
                list.statements().last().and_then(|stmt| match stmt {
                    ast::Stmt::ExprStmt(expr) => expr.expr(),
                    ast::Stmt::Item(_) | ast::Stmt::LetStmt(_) => None,
                })
            })
        }),
        other => other,
    };
    match last {
        Some(ast::Expr::MacroExpr(mac)) => mac
            .macro_call()
            .and_then(|mac| mac.path())
            .and_then(|path| path.segment()?.name_ref())
            .is_some_and(|name| {
                matches!(
                    name.text(),
                    "panic" | "unreachable" | "todo" | "unimplemented"
                )
            }),
        Some(ast::Expr::CallExpr(invoked)) => {
            let Some(ast::Expr::PathExpr(callee)) = invoked.expr() else {
                return false;
            };
            let Some(path) = callee.path() else {
                return false;
            };
            let exits = uses.resolve(&path).is_some_and(|full| {
                matches!(
                    full_refs(&full).as_slice(),
                    ["std", "process", "exit" | "abort"]
                )
            });
            exits
                || segments(&path)
                    .and_then(|mut all| all.pop())
                    .is_some_and(|name| diverging(facts, &name))
        }
        Some(ast::Expr::MethodCallExpr(method)) => method
            .name_ref()
            .is_some_and(|name| diverging(facts, name.text())),
        _ => false,
    }
}

/// A crate function declared `-> !`, trusted only when no other function shares its name.
fn diverging(facts: &CrateFacts, name: &str) -> bool {
    facts.diverging_fns.contains(name) && facts.fn_names.get(name) == Some(&1)
}

/// The name of the call that yields the `Result` a `.ok()`-like method is applied to.
fn fallible_source(receiver: &ast::Expr, uses: &Uses, facts: &CrateFacts) -> Option<String> {
    let mut expr = peel(receiver.clone());
    while let ast::Expr::MethodCallExpr(call) = &expr
        && PASSTHROUGH.contains(&call.name_ref()?.text())
    {
        expr = peel(call.receiver()?);
    }
    if let ast::Expr::MethodCallExpr(call) = &expr {
        let name = call.name_ref()?.text().to_owned();
        let arity = arg_count(call.arg_list());
        let builder = chain_start(&expr, uses)
            .is_some_and(|full| FALLIBLE_BUILDERS.contains(&full_refs(&full).as_slice()));
        let crate_result = facts.method_returns.get(&(name.clone(), arity)) == Some(&true);
        return (builder || FALLIBLE.contains(&name.as_str()) || crate_result).then_some(name);
    }
    let ast::Expr::CallExpr(call) = &expr else {
        return None;
    };
    let ast::Expr::PathExpr(callee) = call.expr()? else {
        return None;
    };
    let path = callee.path()?;
    let name = segments(&path)?.pop()?;
    let full = uses.resolve(&path)?;
    let refs = full_refs(&full);
    let io = IO_MODULES
        .iter()
        .any(|module| refs.len() > module.len() && refs.starts_with(module));
    let file = matches!(
        refs.as_slice(),
        [.., "File", "open" | "create" | "create_new"]
    );
    let crate_result = facts.owns(&path, uses, None)? && {
        let arity = arg_count(call.arg_list());
        facts.function_returns.get(&(name.clone(), arity)) == Some(&true)
    };
    (io || file || crate_result).then_some(name)
}

fn full_refs(full: &[String]) -> Vec<&str> {
    full.iter().map(String::as_str).collect()
}

#[derive(PartialEq, Eq)]
pub enum Trivial {
    Empty,
    Unit,
    Continue,
    Break,
    Return,
    Default,
}

const ARM_BODIES: [Trivial; 4] = [
    Trivial::Empty,
    Trivial::Unit,
    Trivial::Continue,
    Trivial::Default,
];
const LET_ELSE_BODIES: [Trivial; 4] = [
    Trivial::Continue,
    Trivial::Break,
    Trivial::Return,
    Trivial::Empty,
];
const IF_LET_BODIES: [Trivial; 3] = [Trivial::Empty, Trivial::Continue, Trivial::Return];

/// What a body does when it only discards: nothing, `continue`, `break`, a bare `return`, `()`
/// or `Default::default()`. A log macro makes a body a different shape, so it is never trivial.
pub fn trivial(expr: &ast::Expr) -> Option<Trivial> {
    if matches!(expr, ast::Expr::ContinueExpr(_)) {
        return Some(Trivial::Continue);
    }
    if let ast::Expr::BreakExpr(exit) = expr {
        return exit.expr().is_none().then_some(Trivial::Break);
    }
    if let ast::Expr::ReturnExpr(exit) = expr {
        return exit.expr().is_none().then_some(Trivial::Return);
    }
    if let ast::Expr::TupleExpr(tuple) = expr {
        return tuple.fields().next().is_none().then_some(Trivial::Unit);
    }
    if let ast::Expr::CallExpr(call) = expr {
        let defaulted = call.expr()?.syntax().text() == "Default::default";
        return defaulted.then_some(Trivial::Default);
    }
    let ast::Expr::BlockExpr(block) = expr else {
        return None;
    };
    let list = block.stmt_list()?;
    let mut stmts = list.statements();
    match (stmts.next(), stmts.next(), list.tail_expr()) {
        (None, _, None) => Some(Trivial::Empty),
        (None, _, Some(tail)) => trivial(&tail),
        (Some(ast::Stmt::ExprStmt(only)), None, None) => trivial(&only.expr()?),
        _ => None,
    }
}

/// `Err(_)`, `Err(_ignored)` or `Err(..)`: an error pattern that binds nothing. For `Ok` any
/// single field counts, since what matters there is the error that the `else` swallows.
fn ignores_error(pat: Option<&ast::Pat>, variant: &str) -> bool {
    let Some(ast::Pat::TupleStructPat(tuple)) = pat else {
        return false;
    };
    let named = tuple
        .path()
        .and_then(|path| path.as_single_name_ref())
        .is_some_and(|name| name.text() == variant);
    let discards = |field: &ast::Pat| {
        if let ast::Pat::IdentPat(ident) = field {
            return ident
                .name()
                .is_some_and(|name| name.text().starts_with('_'));
        }
        matches!(field, ast::Pat::WildcardPat(_) | ast::Pat::RestPat(_))
    };
    let mut fields = tuple.fields();
    match (fields.next(), fields.next()) {
        (Some(only), None) => named && (variant == "Ok" || discards(&only)),
        _ => false,
    }
}

/// `query.single()`/`query.get_mut(entity)` on a parameter typed `Query<..>` (Bevy): the
/// `Err` only says the entity is absent this frame, and the ECS docs write the early return.
fn is_query_lookup(expr: &ast::Expr, uses: &Uses) -> bool {
    let ast::Expr::MethodCallExpr(call) = peel(expr.clone()) else {
        return false;
    };
    let Some(ast::Expr::PathExpr(receiver)) = call.receiver() else {
        return false;
    };
    let Some(name) = receiver.path().and_then(|path| path.as_single_name_ref()) else {
        return false;
    };
    let looks_up = call
        .name_ref()
        .is_some_and(|method| QUERY_LOOKUPS.contains(&method.text()));
    let Some(function) = call
        .syntax()
        .ancestors()
        .find_map(ast::Fn::cast)
        .filter(|_| looks_up)
    else {
        return false;
    };
    function
        .param_list()
        .into_iter()
        .flat_map(|list| list.params())
        .filter(|param| {
            matches!(param.pat(), Some(ast::Pat::IdentPat(ident))
                if ident.name().is_some_and(|param_name| param_name.text() == name.text()))
        })
        .filter_map(|param| param.ty())
        .any(|ty| is_bevy_query(&ty, uses))
}

/// The methods of Bevy's `Query` that fail only because the entity is absent or not unique.
const QUERY_LOOKUPS: [&str; 8] = [
    "single",
    "single_mut",
    "get",
    "get_mut",
    "get_many",
    "get_many_mut",
    "get_single",
    "get_single_mut",
];

/// A type that is `Query<..>`, unless an import shows it is some other crate's (sqlx's).
fn is_bevy_query(ty: &ast::Type, uses: &Uses) -> bool {
    ty.syntax()
        .descendants()
        .filter_map(ast::Path::cast)
        .filter(|path| {
            path.segment()
                .and_then(|segment| segment.name_ref())
                .is_some_and(|name| name.text() == "Query")
        })
        .any(|path| {
            uses.resolve(&path).is_none_or(|full| {
                full.len() < 2 || full.first().is_some_and(|root| root.starts_with("bevy"))
            })
        })
}

fn swallowed_errors(cx: &mut Findings<'_>, root: &SyntaxNode, uses: &Uses) {
    const MSG: &str = "this discards the error, so the failure goes unnoticed and its diagnosis is lost; log it, propagate it with `?`, or say in a `lint-allow` why it cannot matter";
    for arm in root.descendants().filter_map(ast::MatchArm::cast) {
        let body = arm.expr().and_then(|body| trivial(&body));
        let scrutinee = arm
            .syntax()
            .ancestors()
            .find_map(ast::MatchExpr::cast)
            .and_then(|matched| matched.expr());
        if ignores_error(arm.pat().as_ref(), "Err")
            && body.is_some_and(|kind| ARM_BODIES.contains(&kind))
            && !scrutinee.is_some_and(|value| is_query_lookup(&value, uses))
        {
            cx.at(start(arm.syntax()), SWALLOW_RULE, MSG.into());
        }
    }
    for binding in root.descendants().filter_map(ast::LetStmt::cast) {
        let body = binding
            .let_else()
            .and_then(|branch| branch.block_expr())
            .and_then(|block| trivial(&ast::Expr::BlockExpr(block)));
        if ignores_error(binding.pat().as_ref(), "Ok")
            && body.is_some_and(|kind| LET_ELSE_BODIES.contains(&kind))
            && !binding
                .initializer()
                .is_some_and(|value| is_query_lookup(&value, uses))
        {
            cx.at(start(binding.syntax()), SWALLOW_RULE, MSG.into());
        }
    }
    for branch in root.descendants().filter_map(ast::IfExpr::cast) {
        let Some(ast::Expr::LetExpr(test)) = branch.condition() else {
            continue;
        };
        let body = branch
            .then_branch()
            .and_then(|block| trivial(&ast::Expr::BlockExpr(block)));
        if ignores_error(test.pat().as_ref(), "Err")
            && body.is_some_and(|kind| IF_LET_BODIES.contains(&kind))
            && !test
                .expr()
                .is_some_and(|value| is_query_lookup(&value, uses))
        {
            cx.at(start(branch.syntax()), SWALLOW_RULE, MSG.into());
        }
    }
}

const GENERIC_RULE: &str = "generic-error-message";
/// Words that never say what failed. A message made only of these (and stopwords) is the same
/// message for every failure: this is a floor, so "an error occurred while processing the
/// request" is caught and a generic sentence with one specific word passes. `invalid`, `input`,
/// `data` and `value` stay out until measuring shows they cause no false findings.
const GENERIC_WORDS: [&str; 25] = [
    "error",
    "errors",
    "occurred",
    "failed",
    "failure",
    "something",
    "went",
    "wrong",
    "unexpected",
    "unknown",
    "unable",
    "could",
    "not",
    "complete",
    "process",
    "processing",
    "request",
    "operation",
    "please",
    "try",
    "again",
    "later",
    "oops",
    "issue",
    "problem",
];
const FILLER_WORDS: [&str; 24] = [
    "a", "an", "the", "while", "during", "to", "of", "in", "on", "at", "for", "with", "and", "or",
    "is", "was", "has", "have", "been", "be", "it", "this", "that", "s",
];
const LOG_AND_ERROR_MACROS: [&str; 5] = ["anyhow", "bail", "eyre", "format_err", "panic"];
const CONTEXT_METHODS: [&str; 5] = [
    "context",
    "with_context",
    "wrap_err",
    "wrap_err_with",
    "expect",
];

fn is_generic_message(text: &str, extra: &[String]) -> bool {
    if text.contains('{') {
        return false;
    }
    let lower = text.to_lowercase();
    let content: Vec<&str> = lower
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty() && !FILLER_WORDS.contains(word))
        .collect();
    !content.is_empty()
        && content
            .iter()
            .all(|word| GENERIC_WORDS.contains(word) || extra.iter().any(|added| added == word))
}

/// The text between the quotes of a string token.
fn quoted(token: &str) -> String {
    let open = token.find('"').map_or(0, |at| at + 1);
    let close = token.rfind('"').unwrap_or(token.len());
    token
        .get(open..close.max(open))
        .unwrap_or_default()
        .to_owned()
}

/// A message string, and whether the code around it formats `{..}` placeholders.
struct ErrorString {
    offset: usize,
    text: String,
    formatted: bool,
    /// The string is the message itself (or its format string), not an argument somewhere in
    /// the arguments, like the `" "` of `args.join(" ")`.
    direct: bool,
}

const FORMATTING_MACROS: [&str; 9] = [
    "format",
    "format_args",
    "anyhow",
    "bail",
    "eyre",
    "format_err",
    "panic",
    "write",
    "writeln",
];

/// A string in a macro that is not its first: `format!("{}", args.join(" "))` has one message
/// and the rest are values.
fn is_nested_macro_argument(tok: &ra_ap_syntax::SyntaxToken) -> bool {
    let Some(tree) = tok
        .parent_ancestors()
        .find_map(ast::MacroCall::cast)
        .and_then(|mac| mac.token_tree())
    else {
        return false;
    };
    tree.syntax()
        .descendants_with_tokens()
        .filter_map(ra_ap_syntax::SyntaxElement::into_token)
        .find(|candidate| candidate.kind() == ra_ap_syntax::SyntaxKind::STRING)
        .is_some_and(|first| first.text_range() != tok.text_range())
}

/// A literal that is itself the argument, possibly through `.to_string()`/`.into()`; a literal
/// deeper in a call (`args.join(" ")`) is a value, not the message. Tokens of a macro or an
/// attribute are the message.
fn is_direct(tok: &ra_ap_syntax::SyntaxToken) -> bool {
    let Some(literal) = tok
        .parent()
        .filter(|node| node.kind() == ra_ap_syntax::SyntaxKind::LITERAL)
    else {
        return true;
    };
    let mut current = literal;
    while let Some(outer) = current
        .parent()
        .and_then(ast::MethodCallExpr::cast)
        .filter(|call| {
            call.name_ref()
                .is_some_and(|name| matches!(name.text(), "to_string" | "into" | "to_owned"))
        })
    {
        current = outer.syntax().clone();
    }
    let Some(list) = current
        .parent()
        .filter(|parent| parent.kind() == ra_ap_syntax::SyntaxKind::ARG_LIST)
    else {
        return false;
    };
    list.parent().is_some_and(|callee| {
        if let Some(call) = ast::MethodCallExpr::cast(callee.clone()) {
            return call
                .name_ref()
                .is_some_and(|name| CONTEXT_METHODS.contains(&name.text()));
        }
        ast::CallExpr::cast(callee).is_some_and(|call| {
            matches!(call.expr(), Some(ast::Expr::PathExpr(path))
                if path.path().and_then(|full| full.as_single_name_ref()).is_some_and(|name| name.text() == "Err"))
        })
    })
}

/// Whether the string is the format string of a macro, or of an `#[error(..)]`: only there
/// does `{path}` become the value. In `.context(..)`, `.expect(..)` and `Err(..)` it is text.
fn is_formatted(tok: &ra_ap_syntax::SyntaxToken) -> bool {
    tok.parent_ancestors().any(|node| {
        if let Some(mac) = ast::MacroCall::cast(node.clone()) {
            return mac
                .path()
                .and_then(|path| path.segment()?.name_ref())
                .is_some_and(|name| FORMATTING_MACROS.contains(&name.text()));
        }
        ast::Attr::cast(node).is_some_and(|attr| super::attrs::path_of(&attr) == ["error"])
    })
}

/// The first `{..}` placeholder of a string, ignoring escaped braces.
fn placeholder_of(text: &str) -> Option<String> {
    let cleaned = text.replace("{{", "").replace("}}", "");
    let open = cleaned.find('{')?;
    let inside = cleaned.get(open..)?.split_inclusive('}').next()?;
    inside.ends_with('}').then(|| inside.to_owned())
}

/// Every string a failure is reported with: an `Err(..)` literal, the message of `anyhow!`,
/// `bail!`, `eyre!` or `panic!`, an argument of `.context(..)` or `.expect(..)`, and an
/// `#[error("..")]` attribute, each with where it starts.
fn error_strings(root: &SyntaxNode) -> Vec<ErrorString> {
    let mut found = Vec::new();
    let strings_in = |node: &SyntaxNode| -> Vec<ErrorString> {
        node.descendants_with_tokens()
            .filter_map(ra_ap_syntax::SyntaxElement::into_token)
            .filter(|tok| tok.kind() == ra_ap_syntax::SyntaxKind::STRING)
            .filter(|tok| !is_nested_macro_argument(tok))
            .map(|tok| ErrorString {
                offset: start_of(&tok),
                text: quoted(tok.text()),
                formatted: is_formatted(&tok),
                direct: is_direct(&tok),
            })
            .collect()
    };
    for call in root.descendants().filter_map(ast::CallExpr::cast) {
        let is_err = matches!(call.expr(), Some(ast::Expr::PathExpr(path))
            if path.path().and_then(|full| full.as_single_name_ref()).is_some_and(|name| name.text() == "Err"));
        if let (true, Some(args)) = (is_err, call.arg_list()) {
            found.extend(strings_in(args.syntax()));
        }
    }
    for mac in root.descendants().filter_map(ast::MacroCall::cast) {
        let named = mac
            .path()
            .and_then(|path| path.segment()?.name_ref())
            .is_some_and(|name| LOG_AND_ERROR_MACROS.contains(&name.text()));
        if let (true, Some(tree)) = (named, mac.token_tree()) {
            found.extend(strings_in(tree.syntax()).into_iter().take(1));
        }
    }
    for call in root.descendants().filter_map(ast::MethodCallExpr::cast) {
        let named = call
            .name_ref()
            .is_some_and(|name| CONTEXT_METHODS.contains(&name.text()));
        if let (true, Some(args)) = (named, call.arg_list()) {
            found.extend(strings_in(args.syntax()));
        }
    }
    for attr in root.descendants().filter_map(ast::Attr::cast) {
        if super::attrs::path_of(&attr) == ["error"] {
            found.extend(strings_in(attr.syntax()).into_iter().take(1));
        }
    }
    found
}

fn start_of(tok: &ra_ap_syntax::SyntaxToken) -> usize {
    tok.text_range().start().into()
}

pub fn generic_error_messages(cx: &mut Findings<'_>, root: &SyntaxNode, extra: &[String]) {
    for message in error_strings(root) {
        let offset = message.offset;
        if cx.in_test_at(root, offset) {
            continue;
        }
        let placeholder = placeholder_of(&message.text);
        let empty = message.direct && message.text.trim().is_empty();
        let generic = empty || is_generic_message(&message.text, extra);
        let msg = match (placeholder, generic) {
            (Some(held), _) if !message.formatted && message.direct => format!(
                "`{held}` is printed literally: `.context`, `.expect` and `Err(..)` do not format; use `.with_context(|| format!(..))`, `unwrap_or_else(|e| panic!(..))` or `Err(format!(..))`"
            ),
            (None, true) => format!(
                "`{}` would fit any failure, so whoever reads it cannot tell what to fix; say what was being done and what went wrong (the file, the field, the cause)",
                message.text
            ),
            _ => continue,
        };
        cx.at(offset, GENERIC_RULE, msg);
    }
}

const LOG_PROPAGATE_RULE: &str = "log-and-propagate";
/// Logs of an error that is also handed on. `debug!` and `trace!` are diagnostics, which are
/// meant to repeat what a caller reports.
const LOG_MACROS: [&str; 4] = ["error", "warn", "eprintln", "eprint"];
const LOG_PROPAGATE_MSG: &str = "this logs the error and the code then propagates the same error, so it is reported here and again where it is handled; log it at the boundary that decides, or add context and propagate without logging";

fn as_log_macro(expr: &ast::Expr) -> Option<ast::MacroCall> {
    let ast::Expr::MacroExpr(wrapper) = expr else {
        return None;
    };
    let mac = wrapper.macro_call()?;
    let name = mac.path()?.segment()?.name_ref()?;
    LOG_MACROS.contains(&name.text()).then_some(mac)
}

/// Whether the macro's arguments cite `binding`: as `{binding}` in a format string, or as an
/// argument. A word of the text that happens to spell it (`e` in an address) is not a citation.
fn macro_names(mac: &ast::MacroCall, binding: &str) -> bool {
    mac.token_tree().is_some_and(|tree| {
        tree.syntax()
            .descendants_with_tokens()
            .filter_map(ra_ap_syntax::SyntaxElement::into_token)
            .any(|tok| {
                if tok.kind() == ra_ap_syntax::SyntaxKind::STRING {
                    super::test_rules::placeholders(tok.text())
                        .iter()
                        .any(|held| held == binding)
                } else {
                    tok.text() == binding
                }
            })
    })
}

/// Whether the closure logs the error it was given, by name: `|_|` and a log that never cites
/// the parameter are milestones (`warn!("retrying")`), not the same error reported twice.
fn closure_logs_its_param(closure: &ast::ClosureExpr) -> bool {
    let Some(param) = closure_param(closure) else {
        return false;
    };
    closure
        .syntax()
        .descendants()
        .filter_map(ast::Expr::cast)
        .any(|expr| as_log_macro(&expr).is_some_and(|mac| macro_names(&mac, &param)))
}

/// The binding an expression starts from: `e` in `e`, `e.into()` and `e.to_string()`.
fn root_binding(expr: &ast::Expr) -> Option<String> {
    let mut current = expr.clone();
    while let ast::Expr::MethodCallExpr(call) = &current {
        current = call.receiver()?;
    }
    let ast::Expr::PathExpr(path) = current else {
        return None;
    };
    Some(path.path()?.as_single_name_ref()?.text().to_owned())
}

/// `Err(x..)` as `return Err(x..)` or `Err(x..)?`: the binding handed back.
fn returned_binding(expr: &ast::Expr) -> Option<String> {
    let err_call = if let ast::Expr::ReturnExpr(returned) = expr {
        returned.expr()?
    } else if let ast::Expr::TryExpr(tried) = expr {
        tried.expr()?
    } else {
        return None;
    };
    let ast::Expr::CallExpr(call) = err_call else {
        return None;
    };
    let ast::Expr::PathExpr(callee) = call.expr()? else {
        return None;
    };
    if callee.path()?.as_single_name_ref()?.text() != "Err" {
        return None;
    }
    root_binding(&call.arg_list()?.args().next()?)
}

fn closure_param(closure: &ast::ClosureExpr) -> Option<String> {
    let ast::Pat::IdentPat(param) = closure.param_list()?.params().next()?.pat()? else {
        return None;
    };
    Some(param.name()?.text().to_owned())
}

fn is_propagated(call: &ast::MethodCallExpr) -> bool {
    call.syntax()
        .parent()
        .is_some_and(|parent| parent.kind() == ra_ap_syntax::SyntaxKind::TRY_EXPR)
}

/// The same error logged and handed on: `.inspect_err(|e| error!(..))?`, a `map_err` that logs
/// and returns its argument, or a block that logs `e` and then returns `Err(e)`. A neighbouring
/// match arm that returns the error is another path, so only one block counts.
fn log_and_propagate(cx: &mut Findings<'_>, root: &SyntaxNode) {
    for call in root.descendants().filter_map(ast::MethodCallExpr::cast) {
        let Some(name) = call.name_ref() else {
            continue;
        };
        let Some(ast::Expr::ClosureExpr(closure)) =
            call.arg_list().and_then(|args| args.args().next())
        else {
            continue;
        };
        let logs = closure_logs_its_param(&closure);
        let hands_back = match name.text() {
            "inspect_err" => true,
            "map_err" => map_err_returns_argument(&closure),
            _ => false,
        };
        if logs && hands_back && is_propagated(&call) && !cx.in_test(call.syntax()) {
            cx.at(
                name.syntax().text_range().start().into(),
                LOG_PROPAGATE_RULE,
                LOG_PROPAGATE_MSG.into(),
            );
        }
    }
    logged_then_returned(cx, root);
}

/// A block that logs `e` and later returns `Err(e)`, both in the same block.
fn logged_then_returned(cx: &mut Findings<'_>, root: &SyntaxNode) {
    for list in root.descendants().filter_map(ast::StmtList::cast) {
        let items: Vec<ast::Expr> = list
            .statements()
            .filter_map(|stmt| match stmt {
                ast::Stmt::ExprStmt(expr) => expr.expr(),
                ast::Stmt::Item(_) | ast::Stmt::LetStmt(_) => None,
            })
            .chain(list.tail_expr())
            .collect();
        for (at, item) in items.iter().enumerate() {
            let Some(mac) = as_log_macro(item) else {
                continue;
            };
            let same_error = items
                .iter()
                .skip(at + 1)
                .filter_map(returned_binding)
                .any(|binding| macro_names(&mac, &binding));
            if same_error && !cx.in_test(mac.syntax()) {
                cx.at(
                    mac.syntax().text_range().start().into(),
                    LOG_PROPAGATE_RULE,
                    LOG_PROPAGATE_MSG.into(),
                );
            }
        }
    }
}

/// `|e| { log!(..); e }`: the closure ends by returning its own parameter, so the error is the
/// same one; a closure that builds another error transforms it and is not a log-and-propagate.
fn map_err_returns_argument(closure: &ast::ClosureExpr) -> bool {
    let Some(param) = closure_param(closure) else {
        return false;
    };
    let Some(ast::Expr::BlockExpr(block)) = closure.body() else {
        return false;
    };
    block
        .stmt_list()
        .and_then(|list| list.tail_expr())
        .and_then(|tail| root_binding(&tail).filter(|_| matches!(tail, ast::Expr::PathExpr(_))))
        .is_some_and(|returned| returned == param)
}
