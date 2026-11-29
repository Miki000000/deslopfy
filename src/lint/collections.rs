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

fn partial_cmp_unwrap(cx: &mut Findings<'_>, root: &SyntaxNode) {
    for call in root.descendants().filter_map(ast::MethodCallExpr::cast) {
        let Some(name) = method_name(&call) else {
            continue;
        };
        let unwraps = match name.as_str() {
            "unwrap" | "expect" => true,
            "unwrap_or" => call.arg_list().is_some_and(|args| is_equal(&args)),
            _ => false,
        };
        let Some(ast::Expr::MethodCallExpr(inner)) = call.receiver() else {
            continue;
        };
        if unwraps && method_name(&inner).as_deref() == Some("partial_cmp") && in_comparator(&call)
        {
            cx.report(
                call.syntax(),
                "partial-cmp-unwrap",
                "this comparator panics on NaN, and since Rust 1.81 a non-total order can make the sort panic; use `total_cmp` for floats (NaN goes to the ends, -0.0 < 0.0) or `cmp` for an `Ord` type",
            );
        }
    }
}

/// Whether the only argument is `Equal` or `Ordering::Equal`, the answer that hides NaN as a tie.
fn is_equal(args: &ast::ArgList) -> bool {
    let mut list = args.args();
    let (Some(ast::Expr::PathExpr(path)), None) = (list.next(), list.next()) else {
        return false;
    };
    path.path()
        .and_then(|path| path.segment())
        .and_then(|segment| segment.name_ref())
        .is_some_and(|name| name.text() == "Equal")
}

/// Whether `node` sits in a closure passed straight to one of the comparator methods.
fn in_comparator(node: &ast::MethodCallExpr) -> bool {
    node.syntax()
        .ancestors()
        .filter(|ancestor| ancestor.kind() == SyntaxKind::CLOSURE_EXPR)
        .filter_map(|closure| closure.parent())
        .filter_map(ast::ArgList::cast)
        .filter_map(|args| args.syntax().parent().and_then(ast::MethodCallExpr::cast))
        .filter_map(|call| method_name(&call))
        .any(|name| COMPARATOR_METHODS.contains(&name.as_str()))
}
