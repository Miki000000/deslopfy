//! Rules about `Result`s that vanish: dropped on purpose, or matched and ignored.

use ra_ap_syntax::SyntaxNode;
use ra_ap_syntax::ast::{self, AstNode as _, HasArgList as _, HasGenericArgs as _, HasName as _};

use super::Findings;
use super::flow;
use super::paths::{Uses, segments};
use super::project::CrateFacts;
use super::types::Scope;
use crate::check::SourceFile;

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
/// Functions of the std and of serde formats that only fail on bad input: `std::env::var`, the
/// `from_str`-like constructors and `serde_json`/`toml`/`serde_yaml` deserializers. With
/// [`IO_MODULES`], `File::open` and [`FROM_STR`] this is the one table of fallible library calls,
/// read by every rule of this module through [`std_failure`].
const PARSERS: [&[&str]; 4] = [
    &["std", "env", "var"],
    &["serde_json"],
    &["toml"],
    &["serde_yaml"],
];
/// Associated functions of `FromStr` and the integer types, whatever type they are called on.
const FROM_STR: [&str; 2] = ["from_str", "from_str_radix"];
/// Methods that reshape a `Result` and keep it one, so the call before them is still the source.
const PASSTHROUGH: [&str; 6] = ["map", "map_err", "and_then", "inspect", "inspect_err", "ok"];
/// Free functions of [`IO_MODULES`] that cannot fail: they hand out a handle or a path. Types
/// of those modules (`BufReader::new`, `io::Error::other`, `OpenOptions::new`) are not free
/// functions, so they never count.
const IO_HANDLES: [&str; 7] = [
    "stdin",
    "stdout",
    "stderr",
    "sink",
    "empty",
    "repeat",
    "simplified",
];
/// Modules whose free functions return `io::Result`, but for [`IO_HANDLES`].
const IO_MODULES: [&[&str]; 4] = [&["std", "fs"], &["std", "io"], &["tokio", "fs"], &["dunce"]];
/// Builders whose chain ends in a `Result`: `spawn` and `build`.
const FALLIBLE_BUILDERS: [&[&str]; 3] = [
    &["std", "thread", "Builder", "new"],
    &["reqwest", "Client", "builder"],
    &["reqwest", "ClientBuilder", "new"],
];
/// Methods that std collections, `Option` and iterators also have: a crate method of the same
/// name says nothing about a call whose receiver is not known to be of a crate type.
const STD_METHOD_NAMES: [&str; 14] = [
    "get", "get_mut", "first", "last", "pop", "find", "next", "peek", "take", "remove", "position",
    "max", "min", "entry",
];
/// Channel operations: they fail only when the other end is gone, so a crate method of the same
/// name and arity says nothing about them.
const CHANNEL_CALLS: [&str; 6] = [
    "send",
    "try_send",
    "send_timeout",
    "recv",
    "try_recv",
    "recv_timeout",
];
/// The channel sends whose `Result` `let _ = tx.send(..)` drops by idiom, reported only on request.
const CHANNEL_SENDS: [&str; 2] = ["send", "try_send"];
/// Methods of std writers and files that return a `Result` wherever they come from.
const WRITERS: [&str; 8] = [
    "write",
    "write_all",
    "write_fmt",
    "write_str",
    "flush",
    "sync_all",
    "sync_data",
    "set_len",
];
/// Std trait methods whose value is never the `Result` of a fallible call, even when the crate
/// has a function of that name.
const NEVER_RESULT: [&str; 5] = ["clone", "from", "into", "as_ref", "to_owned"];
/// Logging macros: an error branch that calls one has noticed the failure.
const LOG_MACROS: [&str; 7] = [
    "error", "warn", "info", "debug", "trace", "eprintln", "eprint",
];

/// Whether channel sends are reported by `drop-call-result` (the `channel-sends` option).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ChannelSends {
    Reported,
    Ignored,
}

/// Names that return a `Result` wherever they come from, so a same-named method of this crate
/// with the same arity cannot excuse them. `RwLock::write()` takes no argument, so `write`
/// counts only with one.
fn is_fallible_name(name: &str, arity: usize) -> bool {
    let writer = WRITERS.contains(&name) && (name != "write" || arity > 0);
    writer || CHANNEL_CALLS.contains(&name)
}

/// A channel call whose `Result` only the crate can vouch for: an awaited `recv()` is usually
/// the `Option` of an async channel, and a send is dropped by idiom unless `channel-sends` is on.
/// It is fallible only on a crate receiver whose method returns a `Result`.
fn needs_crate_proof(
    call: &ast::MethodCallExpr,
    name: &str,
    sends: ChannelSends,
    uses: &Uses,
    facts: &CrateFacts,
) -> bool {
    let awaited_recv = name == "recv"
        && call
            .syntax()
            .parent()
            .is_some_and(|parent| ast::AwaitExpr::can_cast(parent.kind()));
    let quiet_send = sends == ChannelSends::Ignored && CHANNEL_SENDS.contains(&name);
    (awaited_recv || quiet_send)
        && !(super::naming::crate_receiver(call, uses, facts)
            && facts.every_method_returns_result(name, arg_count(call.arg_list())) == Some(true))
}

pub fn check(cx: &mut Findings<'_>, file: &SourceFile<'_>) {
    let (root, uses) = (file.tree(), file.uses());
    let sends = if file.options().report_channel_sends {
        ChannelSends::Reported
    } else {
        ChannelSends::Ignored
    };
    swallowed_errors(cx, root);
    let facts = file.file_facts().facts;
    log_without_cause(cx, root, uses, facts);
    if let Some(facts) = facts {
        dropped_results(cx, root, uses, facts, sends);
        if !is_bench_or_build_script(file.path()) {
            results_to_default(cx, root, uses, facts);
            matched_defaults(cx, root, uses, facts);
            error_to_none(cx, root, uses, facts);
        }
        if_let_ok_without_else(cx, root, uses, facts);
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

fn dropped_results(
    cx: &mut Findings<'_>,
    root: &SyntaxNode,
    uses: &Uses,
    facts: &CrateFacts,
    sends: ChannelSends,
) {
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
        let name = judged.and_then(|expr| fallible_name(&expr, sends, uses, facts));
        if let Some(name) = name {
            cx.at(
                start(call.syntax()),
                DROP_RULE,
                format!("`drop(..)` throws away the `Result` of `{name}`; propagate it with `?`, log it, or branch on `.is_err()`"),
            );
        }
    }
    dropped_ok_statements(cx, root, uses, facts, sends);
    dropped_underscore_lets(cx, root, uses, facts, sends);
}

/// `let _ = call` and `let _x = call`; an explicit type that is not a `Result` says the call is
/// not one (`let _: Router = one.merge(two)`).
fn dropped_underscore_lets(
    cx: &mut Findings<'_>,
    root: &SyntaxNode,
    uses: &Uses,
    facts: &CrateFacts,
    sends: ChannelSends,
) {
    for binding in root.descendants().filter_map(ast::LetStmt::cast) {
        let pat = binding.pat();
        let underscored = if let Some(ast::Pat::IdentPat(ident)) = &pat {
            ident
                .name()
                .is_some_and(|name| name.text().len() > 1 && name.text().starts_with('_'))
        } else {
            matches!(pat, Some(ast::Pat::WildcardPat(_)))
        };
        if !underscored || binding.ty().is_some_and(|ty| !is_result_type(&ty)) {
            continue;
        }
        let name = binding
            .initializer()
            .and_then(|init| fallible_name(&init, sends, uses, facts));
        if let Some(name) = name {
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
    sends: ChannelSends,
) {
    for stmt in root.descendants().filter_map(ast::ExprStmt::cast) {
        let Some(ast::Expr::MethodCallExpr(call)) = stmt.expr().map(peel) else {
            continue;
        };
        let handles_error = call
            .name_ref()
            .is_some_and(|name| name.text() == "unwrap_or_else")
            && (diverges(&call, uses, facts) || uses_error(&call));
        if !handles_error
            && call
                .name_ref()
                .is_some_and(|name| name.text() == "ok" || DEFAULTING.contains(&name.text()))
            && let Some(source) = call.receiver().and_then(|receiver| {
                fallible_source(&receiver, uses, facts, Parsing::Counts, sends)
            })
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

/// The name of the call in `expr` if it is known to return a `Result` that is being lost: a
/// library call of the std table, a name in [`is_fallible_name`], a `collect` into a `Result`, or
/// a crate function whose every definition of that name and arity declares one.
fn fallible_name(
    expr: &ast::Expr,
    sends: ChannelSends,
    uses: &Uses,
    facts: &CrateFacts,
) -> Option<String> {
    let expr = peel(expr.clone());
    if let ast::Expr::CallExpr(call) = &expr {
        return fallible_call(call, uses, facts);
    }
    let ast::Expr::MethodCallExpr(call) = &expr else {
        return None;
    };
    let name = call.name_ref()?.text().to_owned();
    if NEVER_RESULT.contains(&name.as_str()) {
        return None;
    }
    if name == "collect" {
        return collects_into_result(call).then_some(name);
    }
    let std_parse = name == "parse" && call.generic_arg_list().is_some();
    if starts_in_thread_builder(&expr, uses) || std_parse {
        return Some(name);
    }
    let arity = arg_count(call.arg_list());
    if needs_crate_proof(call, &name, sends, uses, facts) {
        return None;
    }
    let by_name = is_fallible_name(&name, arity);
    let by_crate = facts.every_method_returns_result(&name, arity) == Some(true)
        && !shadowed_by_std(call, &name, uses, facts);
    (by_name || by_crate).then_some(name)
}

/// A function call known to return a `Result`: a library one from [`library_failure`], or a
/// function of this crate whose every definition of that name and arity declares one.
fn fallible_call(call: &ast::CallExpr, uses: &Uses, facts: &CrateFacts) -> Option<String> {
    let ast::Expr::PathExpr(callee) = call.expr()? else {
        return None;
    };
    let path = callee.path()?;
    let name = segments(&path)?.pop()?;
    let arity = arg_count(call.arg_list());
    if library_failure(&path, arity, uses, facts).is_some() {
        return Some(name);
    }
    let crate_result = facts.owns(&path, uses, None)?
        && facts.every_function_returns_result(&name, arity) == Some(true);
    crate_result.then_some(name)
}

/// [`std_failure`] of a call's resolved path, unless the path is the crate's own `from_str`
/// that is known not to return a `Result` (an inherent `fn from_str(..) -> Option<Self>`).
fn library_failure(
    path: &ast::Path,
    arity: usize,
    uses: &Uses,
    facts: &CrateFacts,
) -> Option<Failure> {
    let full = uses.resolve(path)?;
    let own_infallible = full.last().is_some_and(|name| {
        FROM_STR.contains(&name.as_str())
            && facts.owns(path, uses, None) == Some(true)
            && facts.function_returns_result(name, arity) == Some(false)
    });
    if own_infallible {
        None
    } else {
        std_failure(&full_refs(&full))
    }
}

/// Whether a type is spelled as a `Result` (`Result<..>`, `io::Result<..>`, `fmt::Result`).
fn is_result_type(ty: &ast::Type) -> bool {
    matches!(ty, ast::Type::PathType(path)
        if path.path().and_then(|full| full.segment()?.name_ref()).is_some_and(|name| name.text() == "Result"))
}

/// Whether a `collect()` is spelled to build a `Result`, by turbofish or by the type of the
/// `let` it initializes; without either, nothing says it is one and `Vec<_>` is the usual target.
fn collects_into_result(call: &ast::MethodCallExpr) -> bool {
    let turbofish = call.generic_arg_list().is_some_and(|args| {
        args.generic_args()
            .filter_map(|arg| ast::TypeArg::cast(arg.syntax().clone()))
            .filter_map(|arg| arg.ty())
            .any(|ty| is_result_type(&ty))
    });
    let annotated = call
        .syntax()
        .parent()
        .and_then(ast::LetStmt::cast)
        .and_then(|binding| binding.ty())
        .is_some_and(|ty| is_result_type(&ty));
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
        let handled = method.text() == "unwrap_or_else" && diverges(&call, uses, facts);
        if handled || uses_error(&call) {
            continue;
        }
        let Some(source) = call.receiver().and_then(|receiver| {
            fallible_source(
                &receiver,
                uses,
                facts,
                Parsing::Counts,
                ChannelSends::Reported,
            )
        }) else {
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
        cx.at(
            start(method.syntax()),
            DEFAULT_RULE,
            format!("`{source}` fails into a default with no trace, so the cause is lost and the program carries on with wrong data; propagate with `?`, match the expected error (e.g. `NotFound`) and log or return the rest, or justify the fallback in a `lint-allow`"),
        );
    }
}

/// `match r { Ok(v) => v, Err(_) => 0 }`: `unwrap_or` spelled as a `match` on a call that
/// `.unwrap_or` would be reported on, or a `let` bound to one. An `Err` arm that
/// is a trivial body (`Default::default()`, `{}`) is `swallowed-error`'s; one that binds the
/// error, returns, panics or computes from arguments is a decision, not a made-up value.
fn matched_defaults(cx: &mut Findings<'_>, root: &SyntaxNode, uses: &Uses, facts: &CrateFacts) {
    for matched in root.descendants().filter_map(ast::MatchExpr::cast) {
        let arms: Vec<ast::MatchArm> = matched
            .match_arm_list()
            .into_iter()
            .flat_map(|list| list.arms())
            .collect();
        let [first, second] = arms.as_slice() else {
            continue;
        };
        let Some(fallback) = [first, second]
            .into_iter()
            .find(|arm| ignores_error(arm.pat().as_ref(), "Err"))
            .and_then(ast::MatchArm::expr)
        else {
            continue;
        };
        let has_ok = [first, second]
            .into_iter()
            .any(|arm| ignores_error(arm.pat().as_ref(), "Ok"));
        if !has_ok
            || !is_made_up(&fallback)
            || trivial(&fallback).is_some_and(|kind| ARM_BODIES.contains(&kind))
            || cx.in_test(matched.syntax())
        {
            continue;
        }
        let scrutinee = matched.expr().map(|value| {
            if let ast::Expr::PathExpr(path) = &value {
                flow::let_init(path).unwrap_or(value)
            } else {
                value
            }
        });
        let Some(source) = scrutinee.and_then(|value| {
            fallible_source(&value, uses, facts, Parsing::Counts, ChannelSends::Reported)
        }) else {
            continue;
        };
        cx.at(
            start(matched.syntax()),
            DEFAULT_RULE,
            format!("`{source}` is matched into a default with no trace, so the cause is lost and the program carries on with wrong data; propagate with `?`, match the expected error and log or return the rest, or justify the fallback in a `lint-allow`"),
        );
    }
}

/// What an argument-free constructor is called; any other such call may diverge
/// (`hint::unreachable_unchecked()`) instead of producing a value.
const CONSTRUCTORS: [&str; 3] = ["new", "default", "empty"];

/// A value invented on the spot: a literal (`-1` included), a constant or binding, an empty constructor
/// (`Vec::new()`) or `vec![]`, possibly in a (safe) block of its own.
fn is_made_up(expr: &ast::Expr) -> bool {
    /// A `[]` token tree holds nothing but its two delimiters.
    const DELIMITERS_ONLY: usize = 2;
    if matches!(expr, ast::Expr::Literal(_) | ast::Expr::PathExpr(_)) {
        return true;
    }
    if let ast::Expr::PrefixExpr(negated) = expr {
        return negated.op_kind() == Some(ast::UnaryOp::Neg)
            && matches!(negated.expr(), Some(ast::Expr::Literal(_)));
    }
    if let ast::Expr::CallExpr(call) = expr {
        return arg_count(call.arg_list()) == 0
            && call
                .expr()
                .and_then(|callee| {
                    let ast::Expr::PathExpr(path) = callee else {
                        return None;
                    };
                    segments(&path.path()?)?.pop()
                })
                .is_some_and(|name| CONSTRUCTORS.contains(&name.as_str()));
    }
    if let ast::Expr::MacroExpr(mac) = expr {
        return mac.macro_call().is_some_and(|call| {
            call.path()
                .and_then(|path| path.segment()?.name_ref())
                .is_some_and(|name| name.text() == "vec")
                && call.token_tree().is_some_and(|tree| {
                    tree.syntax().children_with_tokens().count() == DELIMITERS_ONLY
                })
        });
    }
    let ast::Expr::BlockExpr(block) = expr else {
        return false;
    };
    block.unsafe_token().is_none()
        && block.stmt_list().is_some_and(|list| {
            list.statements().next().is_none()
                && list.tail_expr().is_some_and(|tail| is_made_up(&tail))
        })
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
        let Some(source) = call.receiver().and_then(|receiver| {
            fallible_source(
                &receiver,
                uses,
                facts,
                Parsing::Idiomatic,
                ChannelSends::Reported,
            )
        }) else {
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

/// Whether the fallback of an `unwrap_or_else`/`map_or_else` receives the error and uses it: a
/// path to a function (`syn::Error::into_compile_error`) or a closure that reads its parameter
/// is a decision on the error, not a default. After `.ok()` there is no error to receive.
fn uses_error(call: &ast::MethodCallExpr) -> bool {
    if !call
        .name_ref()
        .is_some_and(|name| matches!(name.text(), "unwrap_or_else" | "map_or_else"))
        || after_ok(call)
    {
        return false;
    }
    let first = call.arg_list().and_then(|args| args.args().next());
    if let Some(ast::Expr::ClosureExpr(closure)) = &first {
        return closure_reads_param(closure);
    }
    matches!(first, Some(ast::Expr::PathExpr(_)))
}

/// Whether the receiver chain of `call` turns its `Result` into an `Option` with `.ok()`.
fn after_ok(call: &ast::MethodCallExpr) -> bool {
    let mut source = call.receiver();
    while let Some(ast::Expr::MethodCallExpr(inner)) = &source
        && let Some(name) = inner.name_ref()
        && PASSTHROUGH.contains(&name.text())
    {
        if name.text() == "ok" {
            return true;
        }
        source = inner.receiver();
    }
    false
}

/// Whether the body of a closure names its first parameter; a macro body is tokens, so it is
/// searched by word.
fn closure_reads_param(closure: &ast::ClosureExpr) -> bool {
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
    closure.body().is_some_and(|body| {
        body.syntax()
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

/// Whether calls that fail only on bad input (`parse`, `env::var`, `from_str`) count:
/// `.parse().ok()` is how an optional number is written, so keeping its `Option` loses nothing
/// anyone looks at, while turning it into a default still invents a value.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Parsing {
    Counts,
    Idiomatic,
}

/// Why a library call returns a `Result`: the outside world (files, sockets) or its input.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Failure {
    Io,
    Input,
}

/// The one table of library functions known to return a `Result`, by resolved path.
fn std_failure(refs: &[&str]) -> Option<Failure> {
    let name = refs.last()?;
    let io = IO_MODULES.iter().any(|module| {
        refs.len() == module.len() + 1 && refs.starts_with(module) && !IO_HANDLES.contains(name)
    }) || matches!(refs, [.., "File", "open" | "create" | "create_new"]);
    let parses = PARSERS.iter().any(|module| {
        refs.starts_with(module) && (refs.len() == module.len() || name.starts_with("from_"))
    });
    let from_str = refs.len() > 1 && FROM_STR.contains(name);
    if io {
        Some(Failure::Io)
    } else if parses || from_str {
        Some(Failure::Input)
    } else {
        None
    }
}

/// A crate method named like a std one (`get`), called on a receiver not known to be `self`
/// or of a crate type: it may well be `HashMap::get`, which returns an `Option`.
fn shadowed_by_std(
    call: &ast::MethodCallExpr,
    name: &str,
    uses: &Uses,
    facts: &CrateFacts,
) -> bool {
    if !STD_METHOD_NAMES.contains(&name) {
        return false;
    }
    let Some(receiver) = call.receiver() else {
        return true;
    };
    let on_self = matches!(&receiver, ast::Expr::PathExpr(path)
        if path.path().and_then(|full| full.as_single_name_ref()).is_some_and(|word| word.text() == "self"));
    let scope = Scope {
        uses,
        facts,
        anchor: None,
    };
    !on_self
        && scope
            .receiver_type(&receiver, call.syntax(), call.syntax())
            .is_none()
}

/// The name of the call that yields the `Result` a `.ok()`-like method is applied to.
fn fallible_source(
    receiver: &ast::Expr,
    uses: &Uses,
    facts: &CrateFacts,
    parsing: Parsing,
    sends: ChannelSends,
) -> Option<String> {
    let mut expr = peel(receiver.clone());
    let mut parsed = false;
    while let ast::Expr::MethodCallExpr(call) = &expr
        && PASSTHROUGH.contains(&call.name_ref()?.text())
    {
        parsed |= parses_in_arguments(call);
        expr = peel(call.receiver()?);
    }
    if !parsed && is_env_lookup(&expr) {
        return None;
    }
    if let ast::Expr::MethodCallExpr(call) = &expr {
        return source_method(call, uses, facts, parsing, sends);
    }
    let ast::Expr::CallExpr(call) = &expr else {
        return None;
    };
    source_function(call, uses, facts, parsing, parsed)
}

/// `var("NAME")` / `var_os("NAME")`, a function or a method of any type: an absent variable
/// is the expected case, so only a parse of its value can lose something.
fn is_env_lookup(expr: &ast::Expr) -> bool {
    const LOOKUPS: [&str; 2] = ["var", "var_os"];
    let (name, args) = if let ast::Expr::MethodCallExpr(call) = expr {
        (
            call.name_ref().map(|n| n.text().to_owned()),
            call.arg_list(),
        )
    } else if let ast::Expr::CallExpr(call) = expr {
        let callee = call.expr().and_then(|callee| {
            let ast::Expr::PathExpr(path) = callee else {
                return None;
            };
            segments(&path.path()?)?.pop()
        });
        (callee, call.arg_list())
    } else {
        return false;
    };
    arg_count(args) == 1 && name.is_some_and(|name| LOOKUPS.contains(&name.as_str()))
}

/// Whether a closure or path given to `map`/`and_then` parses the value, as in
/// `var("N").ok().and_then(|text| text.parse().ok())`.
fn parses_in_arguments(call: &ast::MethodCallExpr) -> bool {
    const PARSING: [&str; 3] = ["parse", "from_str", "from_str_radix"];
    call.arg_list().is_some_and(|args| {
        args.syntax().descendants().any(|node| {
            ast::MethodCallExpr::cast(node.clone())
                .and_then(|inner| inner.name_ref())
                .is_some_and(|name| name.text() == "parse")
                || ast::PathExpr::cast(node)
                    .and_then(|path| segments(&path.path()?)?.pop())
                    .is_some_and(|name| PARSING.contains(&name.as_str()))
        })
    })
}

fn source_method(
    call: &ast::MethodCallExpr,
    uses: &Uses,
    facts: &CrateFacts,
    parsing: Parsing,
    sends: ChannelSends,
) -> Option<String> {
    let name = call.name_ref()?.text().to_owned();
    if needs_crate_proof(call, &name, sends, uses, facts) {
        return None;
    }
    let arity = arg_count(call.arg_list());
    let returns = facts.method_returns.get(&(name.clone(), arity)).copied();
    if name == "parse" && arity == 0 {
        // trusted with a turbofish because only `str::parse` takes a `FromStr` target there
        let std_parse = call.generic_arg_list().is_some() || returns != Some(false);
        return (parsing == Parsing::Counts && std_parse).then_some(name);
    }
    let builder = chain_start(&ast::Expr::MethodCallExpr(call.clone()), uses)
        .is_some_and(|full| FALLIBLE_BUILDERS.contains(&full_refs(&full).as_slice()));
    let crate_result = returns == Some(true) && !shadowed_by_std(call, &name, uses, facts);
    (builder || is_fallible_name(&name, arity) || crate_result).then_some(name)
}

/// A function call that yields a `Result`. `std::env::var` counts only when the chain parses
/// its value: an absent variable is the expected case, a malformed number is the loss.
fn source_function(
    call: &ast::CallExpr,
    uses: &Uses,
    facts: &CrateFacts,
    parsing: Parsing,
    parsed: bool,
) -> Option<String> {
    let ast::Expr::PathExpr(callee) = call.expr()? else {
        return None;
    };
    let path = callee.path()?;
    let name = segments(&path)?.pop()?;
    let arity = arg_count(call.arg_list());
    match library_failure(&path, arity, uses, facts) {
        Some(Failure::Io) => return Some(name),
        Some(Failure::Input) => {
            let env_var = uses
                .resolve(&path)
                .is_some_and(|full| full_refs(&full) == ["std", "env", "var"]);
            return (parsing == Parsing::Counts && (parsed || !env_var)).then_some(name);
        }
        None => {}
    }
    let crate_result = facts.owns(&path, uses, None)?
        && facts.function_returns.get(&(name.clone(), arity)) == Some(&true);
    crate_result.then_some(name)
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

const SWALLOW_MSG: &str = "this discards the error, so the failure goes unnoticed and its diagnosis is lost; log it, propagate it with `?`, or say in a `lint-allow` why it cannot matter";

fn swallowed_errors(cx: &mut Findings<'_>, root: &SyntaxNode) {
    swallowed_arms(cx, root);
    swallowed_let_elses(cx, root);
    swallowed_if_lets(cx, root);
}

fn swallowed_arms(cx: &mut Findings<'_>, root: &SyntaxNode) {
    for arm in root.descendants().filter_map(ast::MatchArm::cast) {
        let body = arm.expr().and_then(|body| trivial(&body));
        if ignores_error(arm.pat().as_ref(), "Err")
            && body.is_some_and(|kind| ARM_BODIES.contains(&kind))
            && !cx.in_test(arm.syntax())
        {
            cx.at(start(arm.syntax()), SWALLOW_RULE, SWALLOW_MSG.into());
        }
    }
}

fn swallowed_let_elses(cx: &mut Findings<'_>, root: &SyntaxNode) {
    for binding in root.descendants().filter_map(ast::LetStmt::cast) {
        let body = binding
            .let_else()
            .and_then(|branch| branch.block_expr())
            .and_then(|block| trivial(&ast::Expr::BlockExpr(block)));
        if ignores_error(binding.pat().as_ref(), "Ok")
            && body.is_some_and(|kind| LET_ELSE_BODIES.contains(&kind))
            && !cx.in_test(binding.syntax())
        {
            cx.at(start(binding.syntax()), SWALLOW_RULE, SWALLOW_MSG.into());
        }
    }
}

fn swallowed_if_lets(cx: &mut Findings<'_>, root: &SyntaxNode) {
    for branch in root.descendants().filter_map(ast::IfExpr::cast) {
        let Some(ast::Expr::LetExpr(test)) = branch.condition() else {
            continue;
        };
        let body = branch
            .then_branch()
            .and_then(|block| trivial(&ast::Expr::BlockExpr(block)));
        if ignores_error(test.pat().as_ref(), "Err")
            && body.is_some_and(|kind| IF_LET_BODIES.contains(&kind))
            && !cx.in_test(branch.syntax())
        {
            cx.at(start(branch.syntax()), SWALLOW_RULE, SWALLOW_MSG.into());
        }
    }
}

const IF_LET_OK_RULE: &str = "if-let-ok-without-else";
const LOG_CAUSE_RULE: &str = "log-without-cause";

/// `if let Ok(..) = call { .. }` as a statement, with no `else`: when the call fails for an
/// outside reason (I/O, a crate function returning a `Result`) the `Err` vanishes unseen.
/// Channel polling (`recv`, `try_recv`) and parsing are normal and stay out.
fn if_let_ok_without_else(
    cx: &mut Findings<'_>,
    root: &SyntaxNode,
    uses: &Uses,
    facts: &CrateFacts,
) {
    for branch in root.descendants().filter_map(ast::IfExpr::cast) {
        let Some(ast::Expr::LetExpr(test)) = branch.condition() else {
            continue;
        };
        let is_ok = matches!(test.pat(), Some(ast::Pat::TupleStructPat(tuple))
            if tuple.path().and_then(|path| path.as_single_name_ref()).is_some_and(|name| name.text() == "Ok"));
        let statement = branch.syntax().parent().is_some_and(|parent| {
            matches!(
                parent.kind(),
                ra_ap_syntax::SyntaxKind::EXPR_STMT | ra_ap_syntax::SyntaxKind::STMT_LIST
            )
        });
        if !is_ok || branch.else_branch().is_some() || !statement || cx.in_test(branch.syntax()) {
            continue;
        }
        let source = test
            .expr()
            .and_then(|value| {
                fallible_source(
                    &value,
                    uses,
                    facts,
                    Parsing::Idiomatic,
                    ChannelSends::Reported,
                )
            })
            .filter(|name| !CHANNEL_CALLS.contains(&name.as_str()));
        if let Some(source) = source {
            cx.at(
                start(branch.syntax()),
                IF_LET_OK_RULE,
                format!("`if let Ok(..) = {source}(..)` has no `else`, so its `Err` vanishes without a trace when the pattern does not match; add an `else` that logs or returns the error, or match the expected error"),
            );
        }
    }
}

/// `Err(_req)`: the underscore name says what the `Err` carries, and it is not an error
/// (`try_send` hands the request back), so there is no cause to log.
fn names_payload(pat: Option<ast::Pat>) -> bool {
    const ERROR_NAMES: [&str; 3] = ["_e", "_err", "_error"];
    let Some(ast::Pat::TupleStructPat(tuple)) = pat else {
        return false;
    };
    matches!(tuple.fields().next(), Some(ast::Pat::IdentPat(ident))
        if ident.name().is_some_and(|name| name.text() != "_" && !ERROR_NAMES.contains(&name.text())))
}

/// The name bound by `Err(_name)`, `None` for `_` and `..`.
fn bound_name(pat: Option<ast::Pat>) -> Option<String> {
    let Some(ast::Pat::TupleStructPat(tuple)) = pat else {
        return None;
    };
    let Some(ast::Pat::IdentPat(ident)) = tuple.fields().next() else {
        return None;
    };
    Some(ident.name()?.text().to_owned())
}

/// Whether `body` reads `name`, as an argument or as an inline format capture (`{_err}`).
fn reads_name(body: &SyntaxNode, name: &str) -> bool {
    let (plain, spec) = (format!("{{{name}}}"), format!("{{{name}:"));
    body.descendants_with_tokens()
        .filter_map(ra_ap_syntax::NodeOrToken::into_token)
        .any(|tok| tok.text() == name || tok.text().contains(&plain) || tok.text().contains(&spec))
}

/// `Err(_)` of a call whose every definition in the crate returns `Result<_, E>` with `E` the
/// value it was given (`try_send(req) -> Result<Rx, Req>`): there is no error to log.
fn hands_value_back(scrutinee: Option<ast::Expr>, uses: &Uses, facts: Option<&CrateFacts>) -> bool {
    let (Some(scrutinee), Some(facts)) = (scrutinee, facts) else {
        return false;
    };
    let scrutinee = peel(scrutinee);
    if let ast::Expr::MethodCallExpr(call) = &scrutinee {
        return call.name_ref().is_some_and(|name| {
            super::naming::crate_receiver(call, uses, facts)
                && facts.method_hands_back_error(name.text(), arg_count(call.arg_list()))
        });
    }
    if let ast::Expr::CallExpr(call) = &scrutinee {
        return hands_back_call(call, uses, facts);
    }
    false
}

fn hands_back_call(call: &ast::CallExpr, uses: &Uses, facts: &CrateFacts) -> bool {
    let Some(ast::Expr::PathExpr(callee)) = call.expr() else {
        return false;
    };
    let Some(path) = callee.path() else {
        return false;
    };
    let Some(name) = segments(&path).and_then(|mut all| all.pop()) else {
        return false;
    };
    facts.owns(&path, uses, None) == Some(true)
        && facts.function_hands_back_error(&name, arg_count(call.arg_list()))
}

/// An error branch (`Err(_) => ..`, `if let Err(_) = ..`) that logs but whose pattern discards
/// the error, so the log cannot say why.
fn log_without_cause(
    cx: &mut Findings<'_>,
    root: &SyntaxNode,
    uses: &Uses,
    facts: Option<&CrateFacts>,
) {
    let arms = root
        .descendants()
        .filter_map(ast::MatchArm::cast)
        .filter(|arm| ignores_error(arm.pat().as_ref(), "Err") && !names_payload(arm.pat()))
        .filter_map(|arm| {
            let scrutinee = arm
                .syntax()
                .ancestors()
                .find_map(ast::MatchExpr::cast)
                .and_then(|whole| whole.expr());
            Some((
                arm.syntax().clone(),
                arm.expr()?.syntax().clone(),
                arm.pat(),
                scrutinee,
            ))
        });
    let if_lets = root
        .descendants()
        .filter_map(ast::IfExpr::cast)
        .filter_map(|branch| {
            let Some(ast::Expr::LetExpr(test)) = branch.condition() else {
                return None;
            };
            if !ignores_error(test.pat().as_ref(), "Err") || names_payload(test.pat()) {
                return None;
            }
            let body = branch.then_branch()?;
            Some((
                branch.syntax().clone(),
                body.syntax().clone(),
                test.pat(),
                test.expr(),
            ))
        });
    for (whole, body, pat, scrutinee) in arms.chain(if_lets) {
        let read_back = bound_name(pat).is_some_and(|name| name != "_" && reads_name(&body, &name));
        if calls_log_macro(&body)
            && !read_back
            && !hands_value_back(scrutinee, uses, facts)
            && !cx.in_test(&whole)
        {
            cx.at(
                start(&whole),
                LOG_CAUSE_RULE,
                "this logs a failure but its pattern discards the error, so the log cannot say why; bind the error (`Err(error)`) and log it".into(),
            );
        }
    }
}

fn calls_log_macro(body: &SyntaxNode) -> bool {
    body.descendants()
        .filter_map(ast::MacroCall::cast)
        .any(|mac| {
            mac.path()
                .and_then(|path| path.segment()?.name_ref())
                .is_some_and(|name| LOG_MACROS.contains(&name.text()))
        })
}

const GENERIC_RULE: &str = "generic-error-message";
/// Words that never say what failed, in English and Portuguese. A message made only of these
/// (and stopwords) is the same message for every failure: this is a floor, so "an error occurred
/// while processing the request" is caught and a generic sentence with one specific word passes.
/// `invalid`, `input`, `data` and `value` stay out until measuring shows they cause no false
/// findings; `algo` stays out because it is also short for algorithm, so only the phrase in
/// [`ALGO_PHRASE`] counts.
const GENERIC_WORDS: [&str; 35] = [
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
    "erro",
    "erros",
    "falha",
    "falhas",
    "desconhecido",
    "desconhecida",
    "ocorreu",
    "deu",
    "errado",
    "ruim",
];
/// `algo deu errado` is generic, but `unknown algo` names an algorithm, so the word is dropped
/// only inside this phrase.
const ALGO_PHRASE: &str = "algo deu errado";
const FILLER_WORDS: [&str; 28] = [
    "a", "an", "the", "while", "during", "to", "of", "in", "on", "at", "for", "with", "and", "or",
    "is", "was", "has", "have", "been", "be", "it", "this", "that", "s", "um", "uma", "o", "ao",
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
    let lower = text.to_lowercase().replace(ALGO_PHRASE, "deu errado");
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

/// Whether the string is formatted: any macro call formats its strings (a project macro like
/// `miette!` included), and so does an `#[error(..)]`. In `.context(..)`, `.expect(..)` and
/// `Err(..)` outside a macro, `{path}` is text.
fn is_formatted(tok: &ra_ap_syntax::SyntaxToken) -> bool {
    tok.parent_ancestors().any(|node| {
        node.kind() == ra_ap_syntax::SyntaxKind::MACRO_CALL
            || ast::Attr::cast(node).is_some_and(|attr| super::attrs::path_of(&attr) == ["error"])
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
