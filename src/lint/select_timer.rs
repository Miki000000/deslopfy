//! `select!` in a loop re-creates every arm's future on each pass, so a timer made in an arm
//! never fires while other arms stay busy, and a read cancelled midway drops what it had read.

use ra_ap_syntax::ast::{self, AstNode as _, HasArgList as _};
use ra_ap_syntax::{SyntaxKind, SyntaxNode};

use super::Findings;
use super::flow;
use super::macros::{self, Body, Expansion};
use super::paths::Uses;
use super::project::CrateFacts;

const TIMER_RULE: &str = "select-timer-reset";
const CANCEL_RULE: &str = "select-cancel-unsafe";
const TIMERS: [&str; 4] = ["sleep", "sleep_until", "timeout", "timeout_at"];
/// Timers that wait for an absolute instant: made again with the same deadline they still fire
/// on time, so only a deadline computed afresh each pass (`Instant::now() + d`) resets them.
const DEADLINE_TIMERS: [&str; 2] = ["sleep_until", "timeout_at"];
/// Calls that wake a wait early rather than deliver a stream of items: restarting the timer
/// when one arrives is the wanted behavior.
const NOTIFICATIONS: [&str; 5] = [
    "notified",
    "changed",
    "cancelled",
    "interrupt",
    "backed_off",
];
const FALLBACKS: [&str; 3] = ["unwrap_or_else", "unwrap_or", "map_or"];
const REQUEST_SUFFIX: &str = "_requested";
const NOT_CANCEL_SAFE: [&str; 7] = [
    "read_exact",
    "read_to_end",
    "read_to_string",
    "read_line",
    "read_until",
    "write_all",
    "write_all_buf",
];

pub fn check(cx: &mut Findings<'_>, root: &SyntaxNode, uses: &Uses, facts: Option<&CrateFacts>) {
    for mac in root.descendants().filter_map(ast::MacroCall::cast) {
        let name = mac
            .path()
            .and_then(|path| path.segment())
            .and_then(|segment| segment.name_ref());
        let is_select = name.is_some_and(|name| matches!(name.text(), "select" | "select_biased"));
        if !is_select || !in_loop(mac.syntax()) {
            continue;
        }
        let Body::Parsed(expansion) = macros::expand(&mac, None) else {
            continue;
        };
        let handlers = arm_handlers(&expansion);
        let futures = arm_futures(&expansion);
        for (index, future) in futures.iter().enumerate() {
            let others = |quiet: fn(&ast::Expr, &ast::BlockExpr) -> bool| {
                handlers.len() > 1
                    && futures
                        .iter()
                        .zip(&handlers)
                        .enumerate()
                        .all(|(other, (fut, handler))| other == index || quiet(fut, handler))
            };
            let others_leave = others(|_, handler| leaves(handler));
            let others_notify = others(|fut, _| is_notification(fut));
            for node in future.syntax().descendants() {
                if let Some((offset, rule, msg)) = recreated(
                    &node,
                    uses,
                    facts,
                    &expansion,
                    (others_leave, others_notify),
                ) {
                    cx.at(expansion.map(offset), rule, msg);
                }
            }
        }
    }
}

/// Whether the macro runs once per pass of a loop of its own function: a closure or an async
/// block starts a new body, so a `select!` in a task spawned per pass is not repeated.
fn in_loop(mac: &SyntaxNode) -> bool {
    for ancestor in mac.ancestors().skip(1) {
        let kind = ancestor.kind();
        if matches!(
            kind,
            SyntaxKind::LOOP_EXPR | SyntaxKind::WHILE_EXPR | SyntaxKind::FOR_EXPR
        ) {
            return true;
        }
        if matches!(kind, SyntaxKind::FN | SyntaxKind::CLOSURE_EXPR) {
            return false;
        }
        if ast::BlockExpr::cast(ancestor).is_some_and(|block| block.async_token().is_some()) {
            return false;
        }
    }
    false
}

/// The futures of the arms: the `(fut).await;` statements `macros::expand` puts directly in the
/// body, not the handlers, which are blocks.
fn arm_futures(expansion: &Expansion) -> Vec<ast::Expr> {
    let Some(body) = expansion.root.descendants().find_map(ast::StmtList::cast) else {
        return Vec::new();
    };
    body.statements()
        .filter_map(|stmt| {
            let ast::Stmt::ExprStmt(stmt) = stmt else {
                return None;
            };
            let ast::Expr::AwaitExpr(awaited) = stmt.expr()? else {
                return None;
            };
            awaited.expr()
        })
        .collect()
}

/// Whether an arm's future is a call whose last name marks a notification or signal.
fn is_notification(future: &ast::Expr) -> bool {
    let Some(call) = future.syntax().descendants().find(|node| {
        matches!(
            node.kind(),
            SyntaxKind::METHOD_CALL_EXPR | SyntaxKind::CALL_EXPR
        )
    }) else {
        return false;
    };
    if let Some(method) = ast::MethodCallExpr::cast(call.clone()) {
        return method
            .name_ref()
            .is_some_and(|name| is_notification_name(name.text()));
    }
    ast::CallExpr::cast(call)
        .and_then(|call| call.expr())
        .and_then(|callee| ast::PathExpr::cast(callee.syntax().clone()))
        .and_then(|callee| callee.path()?.segment()?.name_ref())
        .is_some_and(|name| is_notification_name(name.text()))
}

fn is_notification_name(name: &str) -> bool {
    NOTIFICATIONS.contains(&name) || name.ends_with(REQUEST_SUFFIX)
}

/// Whether a deadline is taken from the clock on each pass: it calls `now()` or a crate
/// function that reads the clock, or is a name bound inside the loop around the `select!` to a
/// value that does.
fn deadline_moves(deadline: &ast::Expr, anchor: &SyntaxNode, facts: Option<&CrateFacts>) -> bool {
    let reads_clock = |node: &SyntaxNode| {
        node.descendants()
            .filter_map(ast::NameRef::cast)
            .filter(|name| {
                name.syntax()
                    .parent()
                    .is_some_and(|parent| parent.kind() != SyntaxKind::FIELD_EXPR)
                    && !in_fallback(name.syntax())
            })
            .any(|name| {
                name.text() == "now" || facts.is_some_and(|known| known.reads_clock(name.text()))
            })
    };
    if reads_clock(deadline.syntax()) {
        return true;
    }
    let ast::Expr::PathExpr(path) = deadline else {
        return false;
    };
    let Some(name) = path.path().and_then(|full| full.as_single_name_ref()) else {
        return false;
    };
    let Some(around) = anchor.ancestors().find(|node| {
        matches!(
            node.kind(),
            SyntaxKind::LOOP_EXPR | SyntaxKind::WHILE_EXPR | SyntaxKind::FOR_EXPR
        )
    }) else {
        return false;
    };
    flow::init_before(name.text(), anchor).is_some_and(|init| {
        around
            .text_range()
            .contains_range(init.syntax().text_range())
            && reads_clock(init.syntax())
    })
}

/// Whether a node sits in the default of `unwrap_or_else`, `unwrap_or` or `map_or`: a clock
/// read there only stands in for a missing stored deadline.
fn in_fallback(node: &SyntaxNode) -> bool {
    node.ancestors().any(|args| {
        let Some(list) = ast::ArgList::cast(args) else {
            return false;
        };
        let Some(call) = list.syntax().parent().and_then(ast::MethodCallExpr::cast) else {
            return false;
        };
        let default = list.args().next();
        call.name_ref()
            .is_some_and(|name| FALLBACKS.contains(&name.text()))
            && default
                .is_some_and(|arg| arg.syntax().text_range().contains_range(node.text_range()))
    })
}

/// Offset in the expansion, rule and message for a call that starts over on every pass. A read
/// or write is let through when every other arm leaves the loop, since the data lost to a
/// cancellation then dies with the loop anyway; a timer too, and also when every other arm is a
/// notification (`others_notify`), since waking early is the point.
fn recreated(
    node: &SyntaxNode,
    uses: &Uses,
    facts: Option<&CrateFacts>,
    expansion: &Expansion,
    (others_leave, others_notify): (bool, bool),
) -> Option<(usize, &'static str, String)> {
    if let Some(call) = ast::CallExpr::cast(node.clone())
        && let Some(ast::Expr::PathExpr(callee)) = call.expr()
        && let Some(path) = callee.path()
    {
        let full = uses.resolve_at(&path, Some(&expansion.anchor))?;
        let name = full.last()?;
        let tokio_timer =
            matches!(full.as_slice(), [first, second, _] if first == "tokio" && second == "time");
        let fixed_deadline = DEADLINE_TIMERS.contains(&name.as_str())
            && !call
                .arg_list()
                .and_then(|args| args.args().next())
                .is_some_and(|deadline| deadline_moves(&deadline, &expansion.anchor, facts));
        if TIMERS.contains(&name.as_str())
            && (tokio_timer || full.len() == 1)
            && !fixed_deadline
            && !others_leave
            && !others_notify
        {
            return Some((
                callee.syntax().text_range().start().into(),
                TIMER_RULE,
                format!(
                    "`{name}(..)` in a `select!` arm inside a loop restarts every pass, so it never fires while other arms stay busy; create it before the loop (`let timer = {name}(..); tokio::pin!(timer);`, select on `&mut timer`) or use `interval`"
                ),
            ));
        }
    }
    let call = ast::MethodCallExpr::cast(node.clone())?;
    let name = call.name_ref()?;
    (NOT_CANCEL_SAFE.contains(&name.text()) && !others_leave).then(|| {
        (
            name.syntax().text_range().start().into(),
            CANCEL_RULE,
            format!("`{name}` in a `select!` arm inside a loop loses the data it already transferred when another arm wins; move it to its own task or use a cancel-safe call (`read`, `next_line`, `recv`)"),
        )
    })
}

/// The arms' handlers: the blocks `macros::expand` puts directly in the body, in arm order.
fn arm_handlers(expansion: &Expansion) -> Vec<ast::BlockExpr> {
    let Some(body) = expansion.root.descendants().find_map(ast::StmtList::cast) else {
        return Vec::new();
    };
    body.statements()
        .filter_map(|stmt| {
            let ast::Stmt::ExprStmt(stmt) = stmt else {
                return None;
            };
            let ast::Expr::BlockExpr(block) = stmt.expr()? else {
                return None;
            };
            Some(block)
        })
        .collect()
}

/// Whether the handler ends by leaving the loop (`break`, `return`), looking through the extra
/// block the macro expansion wraps around a braced handler.
fn leaves(handler: &ast::BlockExpr) -> bool {
    let Some(body) = handler.stmt_list() else {
        return false;
    };
    let end = body
        .tail_expr()
        .or_else(|| match body.statements().last()? {
            ast::Stmt::ExprStmt(stmt) => stmt.expr(),
            ast::Stmt::LetStmt(_) | ast::Stmt::Item(_) => None,
        });
    if let Some(ast::Expr::BlockExpr(inner)) = &end {
        return leaves(inner);
    }
    matches!(
        end,
        Some(ast::Expr::BreakExpr(_) | ast::Expr::ReturnExpr(_))
    )
}
