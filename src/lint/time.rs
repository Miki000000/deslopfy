//! Duration rules: a unit named by an identifier that disagrees with the unit the code reads it
//! in, which compiles and gives a result off by a factor of 1000.

use ra_ap_syntax::SyntaxNode;
use ra_ap_syntax::ast::{self, AstNode as _, BinaryOp, HasArgList as _, HasName as _};

use super::Findings;
use super::paths::segments;

const RULE: &str = "duration-unit-mismatch";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Secs,
    Millis,
    Micros,
    Nanos,
}

impl Unit {
    /// The word `Duration` uses in `from_<word>` and `as_<word>`.
    const fn api(self) -> &'static str {
        match self {
            Self::Secs => "secs",
            Self::Millis => "millis",
            Self::Micros => "micros",
            Self::Nanos => "nanos",
        }
    }

    fn from_api(word: &str) -> Option<Self> {
        [Self::Secs, Self::Millis, Self::Micros, Self::Nanos]
            .into_iter()
            .find(|unit| unit.api() == word)
    }
}

/// `_s` is left out on purpose: it also ends names of speeds, plurals and sizes.
const SUFFIXES: [(&str, Unit); 10] = [
    ("_ms", Unit::Millis),
    ("_millis", Unit::Millis),
    ("_msec", Unit::Millis),
    ("_us", Unit::Micros),
    ("_micros", Unit::Micros),
    ("_ns", Unit::Nanos),
    ("_nanos", Unit::Nanos),
    ("_sec", Unit::Secs),
    ("_secs", Unit::Secs),
    ("_seconds", Unit::Secs),
];

pub fn check(cx: &mut Findings<'_>, root: &SyntaxNode) {
    for node in root.descendants() {
        if let Some(call) = ast::CallExpr::cast(node.clone()) {
            constructor_arg(cx, &call);
        } else if let Some(stmt) = ast::LetStmt::cast(node.clone()) {
            let_binding(cx, &stmt);
        } else if let Some(field) = ast::RecordExprField::cast(node.clone()) {
            if let (Some(name), Some(value)) = (field.name_ref(), field.expr()) {
                sink(cx, field.syntax(), name.text(), &value);
            }
        } else if let Some(assign) = ast::BinExpr::cast(node)
            && assign.op_kind() == Some(BinaryOp::Assignment { op: None })
            && let (Some(target), Some(value)) = (assign.lhs(), assign.rhs())
            && let Some((name, _)) = named_unit(&target)
        {
            sink(cx, assign.syntax(), &name, &value);
        }
    }
}

fn unit_of_name(name: &str) -> Option<Unit> {
    let lowered = name.to_ascii_lowercase();
    SUFFIXES
        .iter()
        .find(|(suffix, _)| lowered.ends_with(suffix))
        .map(|&(_, unit)| unit)
}

/// The expression without the parens and `as` casts that change its type but not its unit.
fn peel(expr: ast::Expr) -> ast::Expr {
    let inner = if let ast::Expr::ParenExpr(paren) = &expr {
        paren.expr()
    } else if let ast::Expr::CastExpr(cast) = &expr {
        cast.expr()
    } else {
        None
    };
    inner.map_or(expr, peel)
}

/// Whether `expr` is a name or a chain of fields of one, with no arithmetic or call in it.
fn is_plain_place(expr: &ast::Expr) -> bool {
    if let ast::Expr::FieldExpr(field) = expr {
        return field.expr().is_some_and(|base| is_plain_place(&base));
    }
    matches!(expr, ast::Expr::PathExpr(_))
}

/// The unit a plain name or field says it holds, with the name to show.
fn named_unit(expr: &ast::Expr) -> Option<(String, Unit)> {
    let name = if let ast::Expr::PathExpr(path) = expr {
        let segments = segments(&path.path()?)?;
        let [only] = segments.as_slice() else {
            return None;
        };
        only.clone()
    } else if let ast::Expr::FieldExpr(field) = expr
        && is_plain_place(expr)
    {
        field.name_ref()?.text().to_owned()
    } else {
        return None;
    };
    let unit = unit_of_name(&name)?;
    Some((name, unit))
}

/// The unit of a `d.as_secs()`-style call, with the call as written.
fn read_unit(expr: &ast::Expr) -> Option<(String, Unit, String)> {
    let ast::Expr::MethodCallExpr(call) = expr else {
        return None;
    };
    if call.arg_list()?.args().next().is_some() {
        return None;
    }
    let unit = Unit::from_api(call.name_ref()?.text().strip_prefix("as_")?)?;
    let receiver = call.receiver()?.syntax().text().to_string();
    Some((call.syntax().text().to_string(), unit, receiver))
}

fn constructor_unit(call: &ast::CallExpr) -> Option<Unit> {
    let ast::Expr::PathExpr(callee) = call.expr()? else {
        return None;
    };
    let path = segments(&callee.path()?)?;
    let mut reversed = path.iter().rev();
    let function = reversed.next()?;
    (reversed.next()? == "Duration")
        .then(|| Unit::from_api(function.strip_prefix("from_")?))
        .flatten()
}

fn constructor_arg(cx: &mut Findings<'_>, call: &ast::CallExpr) {
    let Some(unit) = constructor_unit(call) else {
        return;
    };
    let mut args = call.arg_list().into_iter().flat_map(|list| list.args());
    let (Some(arg), None) = (args.next(), args.next()) else {
        return;
    };
    let arg = peel(arg);
    let (what, held, fix) = if let Some((name, held)) = named_unit(&arg) {
        let right = held.api();
        (
            name.clone(),
            held,
            format!("use `Duration::from_{right}({name})` or rename"),
        )
    } else if let Some((call_text, held, receiver)) = read_unit(&arg) {
        (
            call_text,
            held,
            format!("use the `Duration` itself (`{receiver}`) or rename"),
        )
    } else {
        return;
    };
    if held != unit {
        let (used, right) = (unit.api(), held.api());
        cx.report(
            call.syntax(),
            RULE,
            format!("`{what}` is in {right} but `Duration::from_{used}` reads {used}; swapped units are an error of a factor of 1000 or more that compiles and passes tests; {fix}"),
        );
    }
}

fn let_binding(cx: &mut Findings<'_>, stmt: &ast::LetStmt) {
    let Some(ast::Pat::IdentPat(pat)) = stmt.pat() else {
        return;
    };
    let (Some(name), Some(init)) = (pat.name(), stmt.initializer()) else {
        return;
    };
    sink(cx, stmt.syntax(), name.text(), &init);
}

/// A place named in some unit receiving a `d.as_<unit>()` of another: a `let`, a struct literal
/// field or an assignment.
fn sink(cx: &mut Findings<'_>, at: &SyntaxNode, name: &str, value: &ast::Expr) {
    let Some(named) = unit_of_name(name) else {
        return;
    };
    let Some((what, read, _)) = read_unit(&peel(value.clone())) else {
        return;
    };
    if named != read {
        let (right, wrong) = (named.api(), read.api());
        cx.report(
            at,
            RULE,
            format!("`{name}` is named in {right} but `{what}` returns {wrong}; swapped units are an error of a factor of 1000 or more that compiles and passes tests; use `as_{right}()` or rename"),
        );
    }
}
