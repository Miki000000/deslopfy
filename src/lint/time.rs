//! Duration rules: a unit named by an identifier that disagrees with the unit the code reads it
//! in, which compiles and gives a result off by a factor of 1000.

use ra_ap_syntax::SyntaxNode;
use ra_ap_syntax::ast::{self, AstNode as _, HasArgList as _, HasName as _};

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
        } else if let Some(stmt) = ast::LetStmt::cast(node) {
            let_binding(cx, &stmt);
        }
    }
}

fn unit_of_name(name: &str) -> Option<Unit> {
    SUFFIXES
        .iter()
        .find(|(suffix, _)| name.ends_with(suffix))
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
fn read_unit(expr: &ast::Expr) -> Option<(String, Unit)> {
    let ast::Expr::MethodCallExpr(call) = expr else {
        return None;
    };
    if call.arg_list()?.args().next().is_some() {
        return None;
    }
    let unit = Unit::from_api(call.name_ref()?.text().strip_prefix("as_")?)?;
    Some((call.syntax().text().to_string(), unit))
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
    let Some((what, held)) = named_unit(&arg).or_else(|| read_unit(&arg)) else {
        return;
    };
    if held != unit {
        let (used, right) = (unit.api(), held.api());
        cx.report(
            call.syntax(),
            RULE,
            format!("`{what}` is in {right} but `Duration::from_{used}` reads {used}; swapped units are a 1000x error that compiles and passes tests; use `Duration::from_{right}({what})` or rename"),
        );
    }
}

fn let_binding(cx: &mut Findings<'_>, stmt: &ast::LetStmt) {
    let Some(ast::Pat::IdentPat(pat)) = stmt.pat() else {
        return;
    };
    let Some(name) = pat.name() else { return };
    let Some(named) = unit_of_name(name.text()) else {
        return;
    };
    let Some((what, read)) = stmt
        .initializer()
        .map(peel)
        .and_then(|init| read_unit(&init))
    else {
        return;
    };
    if named != read {
        let (right, wrong) = (named.api(), read.api());
        cx.report(
            stmt.syntax(),
            RULE,
            format!("`{name}` is named in {right} but `{what}` returns {wrong}; swapped units are a 1000x error that compiles and passes tests; use `as_{right}()` or rename"),
        );
    }
}
