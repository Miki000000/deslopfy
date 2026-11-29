//! Dead code the compiler would report, silenced instead of removed: an `allow`/`expect` of
//! `dead_code` or an `unused_*` lint, a `cfg_attr` that does the same in one build, and an item
//! named with a leading `_` so rustc stops looking at it.

use ra_ap_syntax::ast::{self, AstNode as _};
use ra_ap_syntax::{SyntaxKind, SyntaxNode};

use super::Findings;
use super::attrs;
use super::project::{CrateFacts, FileFacts};

const RULE: &str = "silenced-dead-code";
const DEAD_CODE: &str = "dead_code";
const UNUSED_PREFIX: &str = "unused_";
/// Items whose name rustc does not check for use when it starts with `_`.
const ITEM_KINDS: [SyntaxKind; 6] = [
    SyntaxKind::FN,
    SyntaxKind::STRUCT,
    SyntaxKind::ENUM,
    SyntaxKind::CONST,
    SyntaxKind::STATIC,
    SyntaxKind::TYPE_ALIAS,
];
/// Items the linker or another language reaches by name, so no Rust code needs to mention them.
const EXPORTED_ATTRS: [&str; 2] = ["no_mangle", "export_name"];
/// The cfg predicates under which an item really is used in some other build.
const PLATFORM_LEAVES: [&str; 2] = ["unix", "windows"];
const PLATFORM_KEYS: [&str; 2] = ["feature", "panic"];
/// `key`, `=` and the string: the tokens of a `key = "value"` test.
const KEY_VALUE_TOKENS: usize = 3;
const COMBINATORS: [&str; 3] = ["all", "any", "not"];

pub fn check(cx: &mut Findings<'_>, root: &SyntaxNode, file: &FileFacts<'_>) {
    for attr in root.descendants().filter_map(ast::Attr::cast) {
        silenced_by_attr(cx, &attr, file);
    }
    for item in root
        .descendants()
        .filter(|node| ITEM_KINDS.contains(&node.kind()))
    {
        underscored_item(cx, &item, file);
    }
}

fn name_of(node: &SyntaxNode) -> Option<String> {
    node.children()
        .find_map(ast::Name::cast)
        .map(|name| name.text().to_owned())
}

fn exported(node: &SyntaxNode) -> bool {
    attrs::attrs_of(node).any(|attr| {
        attrs::path_of(&attr)
            .last()
            .is_some_and(|last| EXPORTED_ATTRS.contains(&last.as_str()))
    })
}

/// A field whose layout or deserialization is fixed by an attribute of its struct, so being
/// unread is how it is meant to be.
fn field_is_layout(node: &SyntaxNode) -> bool {
    if !matches!(
        node.kind(),
        SyntaxKind::RECORD_FIELD | SyntaxKind::TUPLE_FIELD
    ) {
        return false;
    }
    let Some(owner) = node
        .ancestors()
        .find(|ancestor| ancestor.kind() == SyntaxKind::STRUCT)
    else {
        return false;
    };
    let tokens: Vec<Vec<String>> = attrs::attrs_of(&owner)
        .map(|attr| attrs::tokens_of(&attr))
        .collect();
    let has = |attr: &str, word: &str| {
        tokens
            .iter()
            .any(|list| list.iter().any(|tok| tok == attr) && list.iter().any(|tok| tok == word))
    };
    has("repr", "C")
        || has("repr", "transparent")
        || has("derive", "Deserialize") && has("serde", "deny_unknown_fields")
}

/// The first lint of `names` that this rule watches.
fn watched(names: &[String]) -> Option<&String> {
    names
        .iter()
        .find(|name| name.as_str() == DEAD_CODE || name.starts_with(UNUSED_PREFIX))
}

fn silenced_by_attr(cx: &mut Findings<'_>, attr: &ast::Attr, file: &FileFacts<'_>) {
    if attr.excl_token().is_some() {
        return;
    }
    let Some(target) = attr.syntax().parent() else {
        return;
    };
    if cx.in_test(&target) || exported(&target) || field_is_layout(&target) {
        return;
    }
    let name = name_of(&target);
    let anonymous_const = target.kind() == SyntaxKind::CONST && name.is_none();
    if name.as_deref() == Some("_") || anonymous_const {
        return;
    }
    let tokens = attrs::tokens_of(attr);
    let head = tokens
        .iter()
        .find(|tok| !matches!(tok.as_str(), "#" | "!" | "["));
    let (condition, lints) = match head.map(String::as_str) {
        Some("allow" | "expect") => (None, lint_list(&tokens)),
        Some("cfg_attr") => {
            let Some((condition, lints)) = cfg_attr_parts(&tokens) else {
                return;
            };
            (Some(condition), lints)
        }
        _ => return,
    };
    let Some(lint) = watched(&lints) else { return };
    let referenced = name.as_deref().is_some_and(|known| {
        file.facts
            .is_some_and(|facts| facts.prod_refs.contains(known) || facts.test_refs.contains(known))
    });
    let msg = match condition {
        Some(condition) if !is_platform_condition(&condition) => format!(
            "`cfg_attr({}, ..)` silences `{lint}` in one build only, so the item is dead in the others; put `#[cfg({})]` on the item itself",
            condition.join(" "),
            condition.join(" ")
        ),
        Some(_) if referenced => return,
        _ => classify(&target, name.as_deref(), lint, file),
    };
    cx.at(attr.syntax().text_range().start().into(), RULE, msg);
}

/// The message for an `allow` that stays on a dead or unused thing, by what is true of it: what
/// the crate does with the item decides, not only whether it is `pub`.
fn classify(target: &SyntaxNode, name: Option<&str>, lint: &str, file: &FileFacts<'_>) -> String {
    if target.kind() == SyntaxKind::EXTERN_CRATE && macros_used_bare(target, file.facts) {
        return format!(
            "the allow of `{lint}` suppresses nothing, because the macros of this `#[macro_use]` crate are called without a path; remove it"
        );
    }
    let Some(known) = name.filter(|_| lint == DEAD_CODE) else {
        return format!(
            "this allow hides something unused, so it stays in the code unseen; remove the unused code instead of silencing `{lint}`"
        );
    };
    if compiled_twice(file) {
        return format!(
            "dead item in the binary: this module is compiled twice (lib and bin), and the bin never uses `{known}`, so rustc warns there; make the bin use the lib's item instead of redeclaring the module"
        );
    }
    let facts = file.facts;
    let is_method = target
        .ancestors()
        .skip(1)
        .any(|ancestor| matches!(ancestor.kind(), SyntaxKind::IMPL | SyntaxKind::TRAIT));
    let named_in_production =
        facts.is_some_and(|known_facts| known_facts.prod_refs.contains(known));
    if named_in_production && is_method {
        // `x.name()` says nothing of the receiver type, so a method named `push` may be std's.
        return format!(
            "remove the `#[allow({lint})]`: if `{known}` is used it suppresses nothing, and if it is dead rustc will say so; then delete it or wire it up"
        );
    }
    if named_in_production {
        return format!(
            "the allow of `{lint}` suppresses nothing, because `{known}` is used in production code; remove it"
        );
    }
    if reachable_from_outside(target, file) {
        return format!(
            "the allow of `{lint}` suppresses nothing, because `{known}` is `pub` and reachable from the crate root; remove it"
        );
    }
    if used_only_by_tests(known, facts) {
        return format!(
            "`{known}` is used only by tests; put `#[cfg(test)]` on the item instead of silencing `{lint}`"
        );
    }
    format!("dead item: wire `{known}` up or delete it instead of silencing `{lint}`")
}

/// A `#[macro_use] extern crate` while some macro is called without a path and is neither
/// std's nor defined here: that is what the attribute brings in.
fn macros_used_bare(target: &SyntaxNode, facts: Option<&CrateFacts>) -> bool {
    let macro_use = attrs::attrs_of(target)
        .any(|attr| attrs::tokens_of(&attr).iter().any(|tok| tok == "macro_use"));
    macro_use
        && facts.is_some_and(|known| {
            known
                .bare_macros
                .iter()
                .any(|name| !known.local_macros.contains(name))
        })
}

/// The file's top-level module is declared by both `src/lib.rs` and `src/main.rs`.
fn compiled_twice(file: &FileFacts<'_>) -> bool {
    let Some(facts) = file.facts else {
        return false;
    };
    file.origin
        .module()
        .get(1)
        .is_some_and(|top| facts.lib_modules.contains(top) && facts.bin_modules.contains(top))
}

fn used_only_by_tests(name: &str, facts: Option<&CrateFacts>) -> bool {
    facts.is_some_and(|facts| facts.test_refs.contains(name) && !facts.prod_refs.contains(name))
}

/// A plain `pub` item of a library, in modules that are all `pub` from the root. Conservative:
/// an item in an `impl` or a trait is never counted, since its reach is its type's.
fn reachable_from_outside(target: &SyntaxNode, file: &FileFacts<'_>) -> bool {
    let Some(facts) = file.facts.filter(|facts| facts.has_lib) else {
        return false;
    };
    let public = |node: &SyntaxNode| {
        node.children()
            .find_map(ast::Visibility::cast)
            .is_some_and(|vis| vis.syntax().text() == "pub")
    };
    if !public(target) {
        return false;
    }
    let inline_modules_public = target.ancestors().skip(1).all(|ancestor| {
        let kind = ancestor.kind();
        if kind == SyntaxKind::MODULE {
            return public(&ancestor);
        }
        ![SyntaxKind::IMPL, SyntaxKind::TRAIT, SyntaxKind::FN].contains(&kind)
    });
    let file_modules_public = file
        .origin
        .module()
        .iter()
        .skip(1)
        .all(|module| facts.pub_modules.contains(module));
    inline_modules_public && file_modules_public
}

/// `(condition, lints)` of `#[cfg_attr(condition, allow(lints))]`, as token lists.
fn cfg_attr_parts(tokens: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    let open = tokens.iter().position(|tok| tok == "(")?;
    let mut depth = 0_usize;
    let mut comma = None;
    for (at, tok) in tokens.iter().enumerate().skip(open) {
        match tok.as_str() {
            "(" => depth += 1,
            ")" => depth = depth.saturating_sub(1),
            "," if depth == 1 => {
                comma = Some(at);
                break;
            }
            _ => {}
        }
    }
    let comma = comma?;
    let condition = tokens.get(open + 1..comma)?.to_vec();
    let rest = tokens.get(comma + 1..)?;
    let silencer = rest
        .iter()
        .position(|tok| tok == "allow" || tok == "expect")?;
    Some((condition, lint_list(rest.get(silencer..)?)))
}

/// Lint names in `allow(a, b::c, reason = "..")`, the first parenthesised list of `tokens`.
fn lint_list(tokens: &[String]) -> Vec<String> {
    let Some(open) = tokens.iter().position(|tok| tok == "(") else {
        return Vec::new();
    };
    let mut depth = 0_usize;
    let mut names = vec![String::new()];
    for tok in tokens.iter().skip(open) {
        match tok.as_str() {
            "(" => depth += 1,
            ")" => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    break;
                }
            }
            "," if depth == 1 => names.push(String::new()),
            // `reason = ".."` is last because rustc requires it, and its key is no lint.
            "=" if depth == 1 => {
                names.truncate(names.len().saturating_sub(1));
                break;
            }
            other if depth >= 1 => {
                if let Some(last) = names.last_mut() {
                    last.push_str(other);
                }
            }
            _ => {}
        }
    }
    names.retain(|name| !name.is_empty());
    names
}

/// Whether the condition is built only of platform and feature tests, with something in it.
fn is_platform_condition(tokens: &[String]) -> bool {
    let mut leaves = 0_usize;
    let mut at = 0_usize;
    while let Some(tok) = tokens.get(at) {
        let next = tokens.get(at + 1).map(String::as_str);
        let (is_leaf, step) = match (tok.as_str(), next) {
            (key, Some("=")) if PLATFORM_KEYS.contains(&key) || key.starts_with("target_") => {
                (true, KEY_VALUE_TOKENS)
            }
            (leaf, _) if PLATFORM_LEAVES.contains(&leaf) => (true, 1),
            (combinator, Some("(")) if COMBINATORS.contains(&combinator) => (false, 2),
            (")" | ",", _) => (false, 1),
            _ => return false,
        };
        leaves += usize::from(is_leaf);
        at += step;
    }
    leaves > 0
}

fn underscored_item(cx: &mut Findings<'_>, item: &SyntaxNode, file: &FileFacts<'_>) {
    let Some(name) = name_of(item).filter(|name| name.len() > 1 && name.starts_with('_')) else {
        return;
    };
    let in_trait = item
        .ancestors()
        .skip(1)
        .find(|ancestor| matches!(ancestor.kind(), SyntaxKind::IMPL | SyntaxKind::TRAIT))
        .is_some_and(|owner| {
            owner.kind() == SyntaxKind::TRAIT
                || ast::Impl::cast(owner).is_some_and(|block| block.trait_().is_some())
        });
    if in_trait || exported(item) || cx.in_test(item) {
        return;
    }
    let bare = name.trim_start_matches('_');
    let msg = if used_only_by_tests(bare, file.facts) || used_only_by_tests(&name, file.facts) {
        format!(
            "`{name}` carries a `_` prefix only to silence the dead-code warning, and only tests use it; put `#[cfg(test)]` on the item"
        )
    } else {
        format!(
            "`{name}` carries a `_` prefix only to silence the dead-code warning, so the item rots unseen; wire it up or delete it"
        )
    };
    cx.at(item.text_range().start().into(), RULE, msg);
}
