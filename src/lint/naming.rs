use ra_ap_syntax::ast::{self, AstNode as _, HasName as _};
use ra_ap_syntax::{SyntaxKind, SyntaxNode};

use super::Findings;
use super::paths::{Uses, segments};
use super::project::CrateFacts;
use super::types::Scope;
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
        let skip_tests = file.options().bool_literal_skip_tests;
        bool_literal_args(cx, root, file.uses(), facts, skip_tests);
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

fn bool_literal_args(
    cx: &mut Findings<'_>,
    root: &SyntaxNode,
    uses: &Uses,
    facts: &CrateFacts,
    skip_tests: bool,
) {
    for args in root.descendants().filter_map(ast::ArgList::cast) {
        if skip_tests && cx.in_test(args.syntax()) {
            continue;
        }
        let list: Vec<ast::Expr> = args.args().collect();
        if !list.iter().any(|arg| bool_literal(arg).is_some()) {
            continue;
        }
        let Some(callee) = crate_callee(&args, uses, facts) else {
            continue;
        };
        let flagged = flagged_args(&list, &callee, facts);
        let Some(first) = flagged.first().and_then(|&index| list.get(index)) else {
            continue;
        };
        let shown: Vec<&str> = list
            .iter()
            .map(|arg| bool_literal(arg).unwrap_or("_"))
            .collect();
        let names: Vec<String> = flagged
            .iter()
            .map(|&index| param_label(facts, &callee, list.len(), index))
            .collect();
        let labels = names.join(", ");
        let (noun, fix) = if names.len() == 1 {
            (
                format!("a bare bool ({labels}) that hides what it means"),
                "replace the bool parameter with an enum",
            )
        } else {
            (
                format!("bare bools ({labels}) that hide what they mean"),
                "replace the bool parameters with enums",
            )
        };
        cx.at(
            start(first.syntax()),
            "bool-literal-arg",
            format!(
                "`{}({})` passes {noun}; {fix} whose variants name the choices",
                callee.name,
                shown.join(", ")
            ),
        );
    }
}

fn bool_literal(arg: &ast::Expr) -> Option<&'static str> {
    let ast::Expr::Literal(literal) = arg else {
        return None;
    };
    match literal.syntax().text().to_string().as_str() {
        "true" => Some("true"),
        "false" => Some("false"),
        _ => None,
    }
}

/// `/* wanter = */ false`: the call site already names the argument.
fn has_name_comment(arg: &ast::Expr) -> bool {
    let mut prev = arg.syntax().prev_sibling_or_token();
    while let Some(element) = prev {
        if element.kind() == SyntaxKind::COMMENT {
            return element
                .as_token()
                .is_some_and(|token| token.text().starts_with("/*"));
        }
        if element.kind() != SyntaxKind::WHITESPACE {
            return false;
        }
        prev = element.prev_sibling_or_token();
    }
    false
}

/// Indexes of the bool literals that pass a crate bool parameter and carry no name comment.
fn flagged_args(list: &[ast::Expr], callee: &Callee, facts: &CrateFacts) -> Vec<usize> {
    let candidates = if callee.is_method {
        facts.bool_methods.get(&callee.name)
    } else {
        facts.bool_functions.get(&callee.name)
    };
    let mut flagged = Vec::new();
    for (index, arg) in list.iter().enumerate() {
        if bool_literal(arg).is_none() || has_name_comment(arg) {
            continue;
        }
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
            flagged.push(index);
        }
    }
    flagged
}

/// The parameter name the crate's signature gives, or the argument position when it is ambiguous.
fn param_label(facts: &CrateFacts, callee: &Callee, arity: usize, index: usize) -> String {
    facts
        .bool_param_names
        .get(&(callee.name.clone(), arity, index))
        .filter(|names| names.len() == 1)
        .and_then(|names| names.first())
        .map_or_else(
            || format!("argument {}", index + 1),
            |param| format!("`{param}`"),
        )
}

/// Method names that std collections, cells, atomics and channels also have: a call on a
/// receiver not known to be a crate type may be the std one.
const STD_SHARED_METHODS: [&str; 14] = [
    "insert",
    "push",
    "push_back",
    "push_front",
    "resize",
    "send",
    "try_send",
    "set",
    "store",
    "replace",
    "swap",
    "fill",
    "extend",
    "contains",
];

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
        let external = EXTERNAL_BOOL_METHODS.contains(&name.as_str())
            || (STD_SHARED_METHODS.contains(&name.as_str())
                && !crate_receiver(&method, uses, facts));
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

/// Whether the receiver is `self` or a value known to be of a crate type.
pub fn crate_receiver(call: &ast::MethodCallExpr, uses: &Uses, facts: &CrateFacts) -> bool {
    let Some(receiver) = call.receiver() else {
        return false;
    };
    let on_self = matches!(&receiver, ast::Expr::PathExpr(path)
        if path.path().and_then(|full| full.as_single_name_ref()).is_some_and(|word| word.text() == "self"));
    let scope = Scope {
        uses,
        facts,
        anchor: None,
    };
    on_self
        || scope
            .receiver_type(&receiver, call.syntax(), call.syntax())
            .is_some()
}
