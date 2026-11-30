//! Dead code the compiler would report, silenced instead of removed: an `allow`/`expect` of
//! `dead_code` or an `unused_*` lint, a `cfg_attr` that does the same in one build, and an item
//! named with a leading `_` so rustc stops looking at it.

use ra_ap_syntax::ast::{self, AstNode as _, HasName as _};
use ra_ap_syntax::{SyntaxKind, SyntaxNode};

use super::Findings;
use super::attrs;
use super::comments;
use super::hygiene;
use super::project::{CrateFacts, FileFacts};

const RULE: &str = "silenced-dead-code";
const DEAD_CODE: &str = "dead_code";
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
/// Attributes that put an item where something outside Rust code looks it up.
const HIDDEN_ITEM_ATTRS: [&str; 3] = ["used", "link_section", "link_name"];

fn has_attr(node: &SyntaxNode, names: &[&str]) -> bool {
    attrs::attrs_of(node).any(|attr| {
        attrs::path_of(&attr)
            .last()
            .is_some_and(|last| names.contains(&last.as_str()))
    })
}

/// `#[doc(hidden)]`: public only so a macro can reach it.
fn has_doc_hidden(node: &SyntaxNode) -> bool {
    attrs::attrs_of(node).any(|attr| {
        let tokens = attrs::tokens_of(&attr);
        tokens.iter().any(|tok| tok == "doc") && tokens.iter().any(|tok| tok == "hidden")
    })
}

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

/// `mod x { include!(..) }`: bindings or protocol code a tool wrote, whose unused parts are not
/// the author's to delete.
fn includes_generated_code(node: &SyntaxNode) -> bool {
    node.kind() == SyntaxKind::MODULE
        && node
            .descendants()
            .filter_map(ast::MacroCall::cast)
            .any(|mac| {
                mac.path()
                    .and_then(|path| path.as_single_name_ref())
                    .is_some_and(|name| name.text() == "include")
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

/// The lints that say code is unused. Not every `unused_*` does: `unused_must_use` and
/// `unused_parens` are about how code is written, not whether it is called.
const UNUSED_LINTS: [&str; 8] = [
    "unused_imports",
    "unused_variables",
    "unused_mut",
    "unused_assignments",
    "unused_macros",
    "unused_macro_rules",
    "unused_labels",
    "unused_extern_crates",
];

/// The first lint of `names` that this rule watches.
fn watched(names: &[String]) -> Option<&String> {
    names
        .iter()
        .find(|name| name.as_str() == DEAD_CODE || UNUSED_LINTS.contains(&name.as_str()))
}

fn silenced_by_attr(cx: &mut Findings<'_>, attr: &ast::Attr, file: &FileFacts<'_>) {
    if attr.excl_token().is_some() {
        return;
    }
    let Some(target) = attr.syntax().parent() else {
        return;
    };
    let name = name_of(&target);
    if cx.in_test(&target)
        || is_placeholder(&target, name.as_deref())
        || exported(&target)
        || field_is_layout(&target)
        || includes_generated_code(&target)
    {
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
    if stated_or_conditional(attr, &tokens, &target, name.as_deref()) {
        return;
    }
    let Some((verdict, msg)) = verdict_of(condition, &target, name.as_deref(), lint, file) else {
        return;
    };
    if excused_above(attr, &verdict) {
        return;
    }
    cx.at(attr.syntax().text_range().start().into(), RULE, msg);
}

/// What this allow hides and the message for it, or nothing when it hides no dead code.
fn verdict_of(
    condition: Option<Vec<String>>,
    target: &SyntaxNode,
    name: Option<&str>,
    lint: &str,
    file: &FileFacts<'_>,
) -> Option<(Verdict, String)> {
    let referenced = name.is_some_and(|known| {
        file.facts
            .is_some_and(|facts| facts.prod_refs.contains(known) || facts.test_refs.contains(known))
    });
    match condition {
        Some(condition) if !is_platform_condition(&condition) && !is_always(&condition) => {
            let holds = condition.concat();
            Some(Verdict::Dead.say(format!(
                "this item is dead whenever `{holds}` holds and the allow hides it there; put `#[cfg({})]` on it",
                negated(&condition)
            )))
        }
        Some(_) if referenced => None,
        None if hides_members(target, name, file) => None,
        _ => Some(classify(target, name, lint, file)),
    }
}

/// `const _`, or an item named `_`: kept for its side effects, never dead.
fn is_placeholder(target: &SyntaxNode, name: Option<&str>) -> bool {
    name == Some("_") || (target.kind() == SyntaxKind::CONST && name.is_none())
}

/// An allow with a stated reason, or on or about code that exists only in some builds: what it
/// silences cannot be told from here.
fn stated_or_conditional(
    attr: &ast::Attr,
    tokens: &[String],
    target: &SyntaxNode,
    name: Option<&str>,
) -> bool {
    tokens.iter().any(|tok| tok == "reason")
        || hygiene::attr_trailing_note(attr)
        || under_other_cfg(target, Some(attr))
        || name.is_some_and(|known| used_under_cfg(target, known))
}

/// What is true of the silenced thing, which decides what a comment above the attribute can excuse.
enum Verdict {
    /// Used in production code: there is no warning for a reason to justify silencing.
    Nothing,
    /// Reached only by tests.
    TestsOnly,
    /// Never used, read or built.
    Dead,
    /// A use by name that types could not confirm: not proven to suppress nothing.
    Unsure,
}

impl Verdict {
    const fn say(self, msg: String) -> (Self, String) {
        (self, msg)
    }
}

const DEFERRAL_WORDS: [&str; 5] = ["later", "eventually", "someday", "soon", "todo"];
const DEFERRAL_PHRASES: [&str; 2] = ["for now", "por enquanto"];
const PURPOSE_PHRASES: [&str; 5] = ["used to", "used for", "used by", "kept for", "needed for"];
/// Words that say why dead code is kept, beyond the reason words of comments in general.
const KEEP_WORDS: [&str; 2] = ["workaround", "necessary"];
const TEST_WORDS: [&str; 3] = ["test", "tests", "testing"];

/// The `//` comment lines directly above the attribute, joined.
fn comment_above(attr: &ast::Attr) -> String {
    let mut lines = Vec::new();
    let mut tok = attr
        .syntax()
        .first_token()
        .and_then(|first| first.prev_token());
    while let Some(current) = tok {
        let single_break =
            current.kind() == SyntaxKind::WHITESPACE && current.text().matches('\n').count() <= 1;
        let note = current.kind() == SyntaxKind::COMMENT && !super::is_allow(current.text());
        if note {
            let text = current.text().trim_start_matches(['/', '!', '*']);
            lines.push(text.trim().to_owned());
        }
        tok = (single_break || note)
            .then(|| current.prev_token())
            .flatten();
    }
    lines.reverse();
    lines.join(" ")
}

/// Whether the comment above the attribute is a reason that fits what is true of the thing.
fn excused_above(attr: &ast::Attr, verdict: &Verdict) -> bool {
    let text = comment_above(attr);
    let words = comments::words(&text.to_lowercase());
    let spaced = words.join(" ");
    match verdict {
        Verdict::Nothing => false,
        Verdict::TestsOnly => words.iter().any(|word| TEST_WORDS.contains(&word.as_str())),
        Verdict::Dead | Verdict::Unsure => {
            let defers = words
                .iter()
                .any(|word| DEFERRAL_WORDS.contains(&word.as_str()))
                || DEFERRAL_PHRASES
                    .iter()
                    .any(|phrase| spaced.contains(phrase));
            let states = comments::states_why(&text, &[])
                || PURPOSE_PHRASES.iter().any(|phrase| spaced.contains(phrase))
                || words.iter().any(|word| KEEP_WORDS.contains(&word.as_str()));
            states && !defers
        }
    }
}

/// Whether the item, or an enclosing one, is built only in some configurations. `cfg(test)` is
/// left out: the rule already tells apart what only tests use.
fn under_other_cfg(node: &SyntaxNode, own: Option<&ast::Attr>) -> bool {
    node.ancestors().any(|ancestor| {
        attrs::attrs_of(&ancestor).any(|attr| {
            let tokens = attrs::tokens_of(&attr);
            own.is_none_or(|skip| skip.syntax() != attr.syntax())
                && tokens
                    .iter()
                    .find(|tok| !matches!(tok.as_str(), "#" | "!" | "["))
                    .is_some_and(|head| {
                        head == "cfg"
                            || (head == "cfg_attr"
                                && tokens
                                    .iter()
                                    .any(|tok| matches!(tok.as_str(), "allow" | "expect")))
                    })
                && !tokens.iter().any(|tok| tok == "test")
        })
    })
}

/// A mention of `name` in this file that sits under a `cfg`: other files' are not seen.
fn used_under_cfg(target: &SyntaxNode, name: &str) -> bool {
    let Some(root) = target.ancestors().last() else {
        return false;
    };
    root.descendants()
        .filter_map(ast::NameRef::cast)
        .any(|mention| mention.text() == name && under_other_cfg(mention.syntax(), None))
}

/// An allow on a type that looks unneeded, while a variant or field may be what it silences:
/// one never built or read, or facts too thin to tell.
fn hides_members(target: &SyntaxNode, name: Option<&str>, file: &FileFacts<'_>) -> bool {
    let Some(known) = name else { return false };
    let facts = file.facts;
    let looks_used = facts.is_some_and(|found| found.prod_refs.contains(known))
        || reachable_from_outside(target, file);
    looks_used && !compiled_twice(file) && members_unproven(target, facts)
}

fn members_unproven(target: &SyntaxNode, facts: Option<&CrateFacts>) -> bool {
    if !matches!(
        target.kind(),
        SyntaxKind::ENUM | SyntaxKind::STRUCT | SyntaxKind::UNION
    ) {
        return false;
    }
    let Some(facts) = facts else { return true };
    target
        .descendants()
        .any(|member| member_unproven(&member, facts))
}

/// Whether `variant` is built as `Enum::Variant` or, after a `use`, as the bare name.
fn variant_built(variant: &SyntaxNode, name: &str, facts: &CrateFacts) -> bool {
    let owner = variant
        .ancestors()
        .find_map(ast::Enum::cast)
        .and_then(|item| item.name());
    facts.constructed.contains(name)
        || owner.is_some_and(|owner| {
            facts
                .constructed
                .contains(&format!("{}::{name}", owner.text()))
        })
}

/// A variant never built, or a field never read.
fn member_unproven(member: &SyntaxNode, facts: &CrateFacts) -> bool {
    let kind = member.kind();
    if kind == SyntaxKind::VARIANT {
        ast::Variant::cast(member.clone())
            .and_then(|variant| variant.name())
            .is_none_or(|name| !variant_built(member, name.text(), facts))
    } else if kind == SyntaxKind::RECORD_FIELD {
        ast::RecordField::cast(member.clone())
            .and_then(|field| field.name())
            .is_none_or(|name| !facts.field_reads.contains(name.text()))
    } else if kind == SyntaxKind::TUPLE_FIELD {
        member
            .parent()
            .and_then(|list| list.children().position(|other| other == *member))
            .is_none_or(|index| !facts.field_reads.contains(&index.to_string()))
    } else {
        false
    }
}

/// `all()` is always true, so an allow under it hides the item in every build.
fn is_always(condition: &[String]) -> bool {
    condition == ["all", "(", ")"]
}

/// `not(condition)`, with `not(not(x))` simplified to `x`.
fn negated(condition: &[String]) -> String {
    let inner = condition
        .strip_prefix(&["not".to_owned(), "(".to_owned()])
        .and_then(|rest| rest.strip_suffix(&[")".to_owned()]))
        .filter(|rest| balanced(rest));
    inner.map_or_else(
        || format!("not({})", condition.concat()),
        <[String]>::concat,
    )
}

/// Whether the parentheses of `tokens` never close more than they open.
fn balanced(tokens: &[String]) -> bool {
    let mut depth = 0_usize;
    for tok in tokens {
        match tok.as_str() {
            "(" => depth += 1,
            ")" => match depth.checked_sub(1) {
                Some(rest) => depth = rest,
                None => return false,
            },
            _ => {}
        }
    }
    depth == 0
}

/// The message for a variant or a field, whose use is not a mention of its name: a variant is
/// used when built, a field when read.
fn member_message(
    target: &SyntaxNode,
    known: &str,
    lint: &str,
    facts: Option<&CrateFacts>,
) -> Option<(Verdict, String)> {
    if target.kind() == SyntaxKind::VARIANT
        && !facts.is_some_and(|known_facts| variant_built(target, known, known_facts))
    {
        return Some(Verdict::Dead.say(format!(
            "variant `{known}` is never constructed and the allow hides that; construct it or delete it"
        )));
    }
    (target.kind() == SyntaxKind::RECORD_FIELD).then(|| field_message(known, lint, facts))
}

/// The message for an `allow` that stays on a dead or unused thing, by what is true of it: what
/// the crate does with the item decides, not only whether it is `pub`.
fn classify(
    target: &SyntaxNode,
    name: Option<&str>,
    lint: &str,
    file: &FileFacts<'_>,
) -> (Verdict, String) {
    if target.kind() == SyntaxKind::EXTERN_CRATE && macros_used_bare(target, file.facts) {
        return Verdict::Nothing.say(format!(
            "the allow of `{lint}` suppresses nothing, because the macros of this `#[macro_use]` crate are called without a path; remove it"
        ));
    }
    let Some(known) = name.filter(|_| lint == DEAD_CODE) else {
        return Verdict::Dead.say(format!(
            "this allow hides something unused, so it stays in the code unseen; remove the unused code instead of silencing `{lint}`"
        ));
    };
    if compiled_twice(file) {
        return Verdict::Dead.say(format!(
            "dead item in the binary: this module is compiled twice (lib and bin), and the bin never uses `{known}`, so rustc warns there; make the bin use the lib's item instead of redeclaring the module"
        ));
    }
    let facts = file.facts;
    if let Some(found) = member_message(target, known, lint, facts) {
        return found;
    }
    classify_used(target, known, lint, file)
}

/// The verdict on an item that is a plain item, a variant or a field of a crate with facts.
fn classify_used(
    target: &SyntaxNode,
    known: &str,
    lint: &str,
    file: &FileFacts<'_>,
) -> (Verdict, String) {
    let facts = file.facts;
    let is_method = target
        .ancestors()
        .skip(1)
        .any(|ancestor| matches!(ancestor.kind(), SyntaxKind::IMPL | SyntaxKind::TRAIT));
    let named_in_production =
        facts.is_some_and(|known_facts| known_facts.prod_refs.contains(known));
    let shares_name = target.kind() == SyntaxKind::FN
        && facts
            .is_some_and(|known_facts| known_facts.fn_names.get(known).copied().unwrap_or(0) > 1);
    if named_in_production && (is_method || shares_name) {
        // Without types the use found by name may belong to std's `push` or to a same-named twin, so say neither.
        return Verdict::Unsure.say(format!(
            "remove the `#[allow({lint})]`: if `{known}` is used it suppresses nothing, and if it is dead rustc will say so; then delete it or wire it up"
        ));
    }
    if named_in_production {
        return Verdict::Nothing.say(format!(
            "the allow of `{lint}` suppresses nothing, because `{known}` is used in production code; remove it"
        ));
    }
    if reachable_from_outside(target, file) {
        return Verdict::Nothing.say(format!(
            "the allow of `{lint}` suppresses nothing, because `{known}` is `pub` and reachable from the crate root; remove it"
        ));
    }
    if used_only_by_tests(known, facts) {
        return Verdict::TestsOnly.say(format!(
            "`{known}` is used only by tests; put `#[cfg(test)]` on the item instead of silencing `{lint}`"
        ));
    }
    Verdict::Dead.say(format!(
        "dead item: wire `{known}` up or delete it instead of silencing `{lint}`"
    ))
}

/// For a field, what counts as use is a read: a struct literal that fills it and an assignment
/// to it do not make rustc stop saying it is never read.
fn field_message(name: &str, lint: &str, facts: Option<&CrateFacts>) -> (Verdict, String) {
    if facts.is_some_and(|known| known.field_reads.contains(name)) {
        return Verdict::Unsure.say(format!(
            "remove the `#[allow({lint})]`: if field `{name}` is read it suppresses nothing, and if it is dead rustc will say so; then delete it or wire it up"
        ));
    }
    Verdict::Dead.say(format!(
        "field `{name}` is never read and the allow hides that; read it or delete it"
    ))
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
    let foreign_or_hidden = item
        .ancestors()
        .any(|ancestor| ancestor.kind() == SyntaxKind::EXTERN_ITEM_LIST)
        || has_attr(item, &HIDDEN_ITEM_ATTRS)
        || has_doc_hidden(item);
    if in_trait
        || foreign_or_hidden
        || exported(item)
        || reachable_from_outside(item, file)
        || cx.in_test(item)
    {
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
    let at = item.children().find_map(ast::Name::cast).map_or_else(
        || item.text_range().start(),
        |ident| ident.syntax().text_range().start(),
    );
    cx.at(at.into(), RULE, msg);
}
