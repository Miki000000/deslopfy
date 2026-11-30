//! Rules that hold for any Rust project: error types and glob imports.

use ra_ap_syntax::SyntaxNode;
use ra_ap_syntax::ast::{
    self, AstNode as _, HasArgList as _, HasGenericArgs as _, HasName as _, HasVisibility as _,
};

use super::Findings;
use super::attrs;
use super::hygiene::has_phrase;
use super::paths::Uses;

const FLATTENED: &str = "flattened-error";
const OPAQUE: &str = "opaque-error-type";
/// Macros that report a value and hand it on: a closure that only logs the error flattens nothing.
const LOGGING: [&str; 9] = [
    "error", "warn", "info", "debug", "trace", "eprintln", "eprint", "println", "print",
];
/// `{e:#}` prints the whole chain of causes, so the text keeps what `map_err` would drop.
const ALTERNATE_SPEC: &str = ":#}";
const FIX: &str = "a typed error or your crate's error-report type";

pub fn check(cx: &mut Findings<'_>, root: &SyntaxNode, uses: &Uses) {
    error_types(cx, root, uses);
    flattening_map_err(cx, root, uses);
    unresolved_globs(cx, uses);
}

fn start(node: &SyntaxNode) -> usize {
    node.text_range().start().into()
}

pub fn joined(full: &[String]) -> Vec<&str> {
    full.iter().map(String::as_str).collect()
}

fn unresolved_globs(cx: &mut Findings<'_>, uses: &Uses) {
    for (offset, module) in uses.opaque_globs() {
        cx.at(
            offset.into(),
            "unresolved-glob",
            format!("cannot resolve glob import `{module}::*`, and it hides blocking std calls from this linter; import the names you use"),
        );
    }
}

fn error_types(cx: &mut Findings<'_>, root: &SyntaxNode, uses: &Uses) {
    for func in root.descendants().filter_map(ast::Fn::cast) {
        let is_plain_pub = func
            .visibility()
            .is_some_and(|vis| vis.syntax().text() == "pub");
        let Some(returned) = func
            .ret_type()
            .and_then(|ret_type| ret_type.ty())
            .filter(|_| is_plain_pub)
        else {
            continue;
        };
        for ty in returned
            .syntax()
            .descendants()
            .filter_map(ast::PathType::cast)
        {
            let Some(path) = ty.path() else { continue };
            let full = uses.resolve(&path).unwrap_or_default();
            let is_result = matches!(
                joined(&full).as_slice(),
                ["Result"] | ["std" | "core", "result", "Result"]
            );
            if let Some(error) = type_args(&path).into_iter().nth(1).filter(|_| is_result) {
                report_error_type(cx, &error, uses);
            }
        }
    }
}

fn report_error_type(cx: &mut Findings<'_>, error: &ast::Type, uses: &Uses) {
    if is_boxed_std_error(error, uses) {
        cx.at(
            start(error.syntax()),
            OPAQUE,
            format!("`Box<dyn Error>` loses the error's type and context; use {FIX}"),
        );
    } else if is_text_error(error, uses) {
        cx.at(
            start(error.syntax()),
            OPAQUE,
            format!(
                "`Result<_, {}>` carries only a message, so callers cannot match on it or see its source; use {FIX}",
                error.syntax().text()
            ),
        );
    }
}

fn is_boxed_std_error(ty: &ast::Type, uses: &Uses) -> bool {
    let Some(path) = ast::PathType::cast(ty.syntax().clone()).and_then(|path_ty| path_ty.path())
    else {
        return false;
    };
    let full = uses.resolve(&path).unwrap_or_default();
    matches!(
        joined(&full).as_slice(),
        ["Box"] | ["std" | "alloc", "boxed", "Box"]
    ) && boxes_std_error(&path, uses)
}

fn flattening_map_err(cx: &mut Findings<'_>, root: &SyntaxNode, uses: &Uses) {
    for call in root.descendants().filter_map(ast::MethodCallExpr::cast) {
        let Some(name) = call.name_ref().filter(|name| name.text() == "map_err") else {
            continue;
        };
        let closure = call.arg_list().and_then(|args| args.args().next());
        if let Some(ast::Expr::ClosureExpr(closure)) = closure
            && stringifies_param(&closure)
            && !builds_syn_error(&closure, uses)
        {
            cx.at(
                start(name.syntax()),
                FLATTENED,
                format!("`map_err` flattens the error into a string, dropping its source chain; keep the error and add context to it with {FIX}"),
            );
        }
    }
}

/// A proc-macro must turn the error into a compiler diagnostic, so a `syn::Error` is no flattening.
fn builds_syn_error(closure: &ast::ClosureExpr, uses: &Uses) -> bool {
    closure
        .syntax()
        .descendants()
        .filter_map(ast::PathExpr::cast)
        .any(|expr| {
            let full = expr
                .path()
                .and_then(|path| uses.resolve(&path))
                .unwrap_or_default();
            matches!(
                joined(&full).as_slice(),
                ["syn", "Error", "new" | "new_spanned"] | ["Error", "new_spanned"]
            )
        })
}

fn type_args(path: &ast::Path) -> Vec<ast::Type> {
    path.segment()
        .and_then(|segment| segment.generic_arg_list())
        .into_iter()
        .flat_map(|list| list.generic_args())
        .filter_map(|arg| match arg {
            ast::GenericArg::TypeArg(type_arg) => type_arg.ty(),
            ast::GenericArg::AssocTypeArg(_)
            | ast::GenericArg::ConstArg(_)
            | ast::GenericArg::LifetimeArg(_) => None,
        })
        .collect()
}

fn is_str(ty: &ast::Type) -> bool {
    matches!(ty, ast::Type::PathType(path) if path.syntax().text() == "str")
}

/// `String`, `&str`, `Box<str>`, `Arc<str>`, `Cow<str>`: errors that are only a message.
fn is_text_error(ty: &ast::Type, uses: &Uses) -> bool {
    if let ast::Type::RefType(reference) = ty {
        return reference.ty().is_some_and(|inner| is_str(&inner));
    }
    let Some(path) = ast::PathType::cast(ty.syntax().clone()).and_then(|path_ty| path_ty.path())
    else {
        return false;
    };
    let full = uses.resolve(&path).unwrap_or_default();
    match joined(&full).as_slice() {
        ["String"] | ["std" | "alloc", "string", "String"] => true,
        ["Box" | "Arc" | "Cow"]
        | [
            "std" | "alloc",
            "boxed" | "sync" | "borrow",
            "Box" | "Arc" | "Cow",
        ] => type_args(&path).iter().any(is_str),
        _ => false,
    }
}

/// `|e| e.to_string()`, or any macro in the body that formats `e` into its literal:
/// `format!("{e}")`, `eyre!("{}", e)`, `anyhow!("x {cause}", cause = e)`.
fn stringifies_param(closure: &ast::ClosureExpr) -> bool {
    let param = closure
        .param_list()
        .and_then(|params| params.params().next())
        .and_then(|param| param.pat());
    let (Some(ast::Pat::IdentPat(param)), Some(body)) = (param, closure.body()) else {
        return false;
    };
    let Some(name) = param.name().map(|name| name.text().to_owned()) else {
        return false;
    };
    has_phrase(
        &attrs::tokens(body.syntax()),
        &[&name, ".", "to_string", "(", ")"],
    ) || body
        .syntax()
        .descendants()
        .filter_map(ast::MacroCall::cast)
        .any(|mac| !is_logging(&mac) && formats_param(&mac, &name))
}

fn is_logging(mac: &ast::MacroCall) -> bool {
    mac.path()
        .and_then(|path| path.segment())
        .and_then(|segment| segment.name_ref())
        .is_some_and(|name| LOGGING.iter().any(|known| name.text() == *known))
}

/// A format literal that names `name` inline, or a `{..}` literal with `name` as a bare argument.
fn formats_param(mac: &ast::MacroCall, name: &str) -> bool {
    let Some(tree) = mac.token_tree() else {
        return false;
    };
    let tokens = attrs::tokens(tree.syntax());
    let literals = || tokens.iter().filter(|tok| tok.contains('"'));
    if literals().any(|lit| lit.contains(ALTERNATE_SPEC)) {
        return false;
    }
    let (inline, with_spec) = (format!("{{{name}}}"), format!("{{{name}:"));
    let captured = literals().any(|lit| lit.contains(&inline) || lit.contains(&with_spec));
    let bare_arg = tokens.iter().enumerate().any(|(index, tok)| {
        let before = index.checked_sub(1).and_then(|prev| tokens.get(prev));
        let after = tokens.get(index + 1);
        tok == name
            && before.is_some_and(|prev| prev == "," || prev == "=")
            && after.is_some_and(|next| matches!(next.as_str(), "," | ")" | "]" | "}"))
    });
    captured || (bare_arg && literals().any(|lit| lit.contains('{')))
}

fn boxes_std_error(path: &ast::Path, uses: &Uses) -> bool {
    let bounds = path
        .segment()
        .and_then(|segment| segment.generic_arg_list())
        .and_then(|list| list.generic_args().next())
        .and_then(|arg| match arg {
            ast::GenericArg::TypeArg(type_arg) => type_arg.ty(),
            ast::GenericArg::AssocTypeArg(_)
            | ast::GenericArg::ConstArg(_)
            | ast::GenericArg::LifetimeArg(_) => None,
        })
        .and_then(|ty| {
            let ast::Type::DynTraitType(dyn_trait) = ty else {
                return None;
            };
            dyn_trait.type_bound_list()
        });
    bounds
        .into_iter()
        .flat_map(|list| list.bounds())
        .any(|bound| {
            let Some(ast::Type::PathType(bound_ty)) = bound.ty() else {
                return false;
            };
            bound_ty
                .path()
                .and_then(|bound_path| uses.resolve(&bound_path))
                .is_some_and(|full| {
                    matches!(joined(&full).as_slice(), ["std" | "core", "error", "Error"])
                })
        })
}
