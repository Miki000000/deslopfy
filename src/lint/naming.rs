use ra_ap_syntax::ast::{self, AstNode as _, HasName as _};
use ra_ap_syntax::{SyntaxKind, SyntaxNode};

use super::Findings;
use super::paths::{Uses, segments};
use super::project::CrateFacts;
use crate::check::SourceFile;

/// Conventional names for loop indices and coordinates, where one letter is the clearer name.
const SHORT_OK: [&str; 4] = ["i", "j", "x", "y"];
/// Std/tokio builder and socket methods that take a `bool`; a crate method of the same name
/// could be confused with them, so those calls are never flagged.
const EXTERNAL_BOOL_METHODS: [&str; 14] = [
    "read",
    "write",
    "append",
    "truncate",
    "create",
    "create_new",
    "recursive",
    "set_nonblocking",
    "set_nodelay",
    "set_read_only",
    "set_readonly",
    "kill_on_drop",
    "set_broadcast",
    "set_only_v6",
];

pub fn check(cx: &mut Findings<'_>, file: &SourceFile<'_>) {
    let root = file.tree();
    short_idents(cx, root);
    if let Some(facts) = file.file_facts().facts {
        bool_literal_args(cx, root, file.uses(), facts);
    }
}

fn start(node: &SyntaxNode) -> usize {
    node.text_range().start().into()
}

fn short_idents(cx: &mut Findings<'_>, root: &SyntaxNode) {
    for pat in root.descendants().filter_map(ast::IdentPat::cast) {
        let Some(name) = pat.name() else { continue };
        let text = name.text();
        if text.chars().count() != 1
            || SHORT_OK.contains(&text)
            || in_tiny_closure(&pat)
            || in_trait_impl_param(&pat)
        {
            continue;
        }
        cx.at(
            start(name.syntax()),
            "short-ident",
            format!("`{text}` is a one-letter name, so readers must trace its definition to learn what it holds; rename it after what the value is"),
        );
    }
}

/// A parameter of a method in `impl Trait for T`: the trait fixed the signature, and its docs
/// name the parameter the way everyone writes it (`f` in `fmt`).
fn in_trait_impl_param(pat: &ast::IdentPat) -> bool {
    let mut ancestors = pat.syntax().ancestors();
    let in_param = ancestors.any(|node| node.kind() == SyntaxKind::PARAM);
    in_param
        && ancestors
            .find_map(ast::Impl::cast)
            .is_some_and(|item| item.trait_().is_some())
}

/// A parameter of a closure whose body is one expression, where the use sits next to the name.
fn in_tiny_closure(pat: &ast::IdentPat) -> bool {
    let Some(closure) = pat
        .syntax()
        .ancestors()
        .find(|node| node.kind() == SyntaxKind::PARAM_LIST)
        .and_then(|params| params.parent())
        .and_then(ast::ClosureExpr::cast)
    else {
        return false;
    };
    match closure.body() {
        Some(ast::Expr::BlockExpr(block)) => block
            .stmt_list()
            .is_some_and(|list| list.statements().next().is_none() && list.tail_expr().is_some()),
        Some(_) => true,
        None => false,
    }
}

fn bool_literal_args(cx: &mut Findings<'_>, root: &SyntaxNode, uses: &Uses, facts: &CrateFacts) {
    for args in root.descendants().filter_map(ast::ArgList::cast) {
        let list: Vec<ast::Expr> = args.args().collect();
        for (index, arg) in list.iter().enumerate() {
            let ast::Expr::Literal(literal) = arg else {
                continue;
            };
            let text = literal.syntax().text().to_string();
            if text != "true" && text != "false" {
                continue;
            }
            let Some(callee) = crate_callee(&args, uses, facts) else {
                continue;
            };
            let candidates = if callee.is_method {
                facts.bool_methods.get(&callee.name)
            } else {
                facts.bool_functions.get(&callee.name)
            };
            let params = facts
                .bool_param_names
                .get(&(callee.name.clone(), list.len(), index));
            let setter = callee.is_method
                && list.len() == 1
                && params.is_some_and(|names| {
                    !names.is_empty()
                        && names
                            .iter()
                            .all(|param| is_flag_setter(&callee.name, param))
                });
            if candidates.is_some_and(|set| set.contains(&(list.len(), index))) && !setter {
                let param = params
                    .filter(|names| names.len() == 1)
                    .and_then(|names| names.first());
                let fix = param.map_or_else(
                    || "replace the bool parameter with an enum whose two variants name the choices".to_owned(),
                    |param| format!("replace the bool parameter `{param}` with an enum whose two variants name what `true` and `false` choose"),
                );
                cx.at(
                    start(literal.syntax()),
                    "bool-literal-arg",
                    format!("`{}({text})` hides what `{text}` means; {fix}", callee.name),
                );
            }
        }
    }
}

/// Parameter names that say only "the flag this setter is named for".
const FLAG_PARAMS: [&str; 7] = ["yes", "enabled", "enable", "on", "value", "flag", "set"];
/// Prefixes that make a method a switch for the property it names.
const SETTER_PREFIXES: [&str; 6] = ["set_", "with_", "enable_", "disable_", "show_", "hide_"];

/// `.line_number(true)` on `fn line_number(&mut self, yes: bool)`: a one-bool setter whose name
/// is the property, so the call already says what the bool turns on.
fn is_flag_setter(method: &str, param: &str) -> bool {
    FLAG_PARAMS.contains(&param)
        || method == param
        || method.ends_with(&format!("_{param}"))
        || SETTER_PREFIXES
            .iter()
            .any(|prefix| method.starts_with(prefix))
}

struct Callee {
    name: String,
    is_method: bool,
}

/// The called crate function, or `None` when the callee may be an external API.
fn crate_callee(args: &ast::ArgList, uses: &Uses, facts: &CrateFacts) -> Option<Callee> {
    let parent = args.syntax().parent()?;
    if let Some(method) = ast::MethodCallExpr::cast(parent.clone()) {
        let name = method.name_ref()?.text().to_owned();
        let external = EXTERNAL_BOOL_METHODS.contains(&name.as_str());
        return (!external).then_some(Callee {
            name,
            is_method: true,
        });
    }
    let ast::Expr::PathExpr(callee) = ast::CallExpr::cast(parent)?.expr()? else {
        return None;
    };
    let path = callee.path()?;
    let written = segments(&path)?;
    let resolved = uses.resolve(&path)?;
    let first = resolved.first()?.as_str();
    let local = written.len() == 1
        || matches!(first, "crate" | "self" | "super" | "Self")
        || facts.modules.contains(first)
        || facts.types.contains(first);
    let name = written.last()?.clone();
    local.then_some(Callee {
        name,
        is_method: false,
    })
}
