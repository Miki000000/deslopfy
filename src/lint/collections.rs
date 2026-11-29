//! Collection rules: calls that look right on sorted, searched or iterated data but fail on
//! the values real data contains.

use ra_ap_syntax::ast::{self, AstNode as _, HasArgList as _};
use ra_ap_syntax::{SyntaxKind, SyntaxNode};

use super::Findings;

const COMPARATOR_METHODS: [&str; 6] = [
    "sort_by",
    "sort_unstable_by",
    "select_nth_unstable_by",
    "binary_search_by",
    "max_by",
    "min_by",
];

pub fn check(cx: &mut Findings<'_>, root: &SyntaxNode) {
    partial_cmp_unwrap(cx, root);
}

fn method_name(call: &ast::MethodCallExpr) -> Option<String> {
    call.name_ref().map(|name| name.text().to_owned())
}

const FIX: &str =
    "use `total_cmp` for floats (NaN goes to the ends, -0.0 < 0.0) or `cmp` for an `Ord` type";

fn partial_cmp_unwrap(cx: &mut Findings<'_>, root: &SyntaxNode) {
    for call in root.descendants().filter_map(ast::MethodCallExpr::cast) {
        let Some(name) = method_name(&call) else {
            continue;
        };
        let Some(ast::Expr::MethodCallExpr(inner)) = call.receiver() else {
            continue;
        };
        if method_name(&inner).as_deref() != Some("partial_cmp") {
            continue;
        }
        let panics = matches!(name.as_str(), "unwrap" | "expect");
        if !panics && !constant_fallback(&call, &name) {
            continue;
        }
        let Some(comparator) = comparator_of(&call) else {
            continue;
        };
        let what = if panics {
            "this comparator panics on NaN".to_owned()
        } else {
            let effect = match comparator.as_str() {
                "sort_by" | "sort_unstable_by" => {
                    "so the call may panic or leave the order garbage"
                }
                "select_nth_unstable_by" => "so the call may panic",
                _ => "so the result is arbitrary when a NaN is present",
            };
            format!("a constant NaN fallback breaks the total order, {effect}")
        };
        cx.report(
            call.syntax(),
            "partial-cmp-unwrap",
            format!("{what}; {FIX}"),
        );
    }
}

/// Whether `call` answers `None` with one fixed ordering, whatever the operands are.
fn constant_fallback(call: &ast::MethodCallExpr, name: &str) -> bool {
    let first = call.arg_list().and_then(|args| args.args().next());
    let Some(first) = first else {
        return false;
    };
    match name {
        "unwrap_or" | "map_or" => is_constant(&first),
        "unwrap_or_else" | "map_or_else" => constant_closure(&first),
        _ => false,
    }
}

/// `Ordering::Less`, a bare `Less`/`Equal`/`Greater`, or a `SCREAMING_CASE` const path.
fn is_constant(expr: &ast::Expr) -> bool {
    let ast::Expr::PathExpr(path) = expr else {
        return false;
    };
    let Some(last) = path
        .path()
        .and_then(|path| path.segment())
        .and_then(|segment| segment.name_ref())
    else {
        return false;
    };
    let text = last.text();
    let screaming = text.chars().any(char::is_alphabetic)
        && text
            .chars()
            .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_');
    screaming || matches!(text, "Less" | "Equal" | "Greater")
}

/// A closure with no parameters whose body is only a constant, braced or not.
fn constant_closure(expr: &ast::Expr) -> bool {
    let ast::Expr::ClosureExpr(closure) = expr else {
        return false;
    };
    if closure
        .param_list()
        .is_some_and(|params| params.params().next().is_some())
    {
        return false;
    }
    match closure.body() {
        Some(ast::Expr::BlockExpr(block)) => block.stmt_list().is_some_and(|list| {
            list.statements().next().is_none()
                && list.tail_expr().is_some_and(|tail| is_constant(&tail))
        }),
        Some(body) => is_constant(&body),
        None => false,
    }
}

/// The comparator method whose closure argument contains `node`, nearest first.
fn comparator_of(node: &ast::MethodCallExpr) -> Option<String> {
    node.syntax()
        .ancestors()
        .filter(|ancestor| ancestor.kind() == SyntaxKind::CLOSURE_EXPR)
        .filter_map(|closure| closure.parent())
        .filter_map(ast::ArgList::cast)
        .filter_map(|args| args.syntax().parent().and_then(ast::MethodCallExpr::cast))
        .filter_map(|call| method_name(&call))
        .find(|name| COMPARATOR_METHODS.contains(&name.as_str()))
}
