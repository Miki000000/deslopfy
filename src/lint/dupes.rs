//! Functions copied and renamed: two bodies that are the same code once their locals and
//! parameters are renamed. A fix made in one copy is missed in the other.

use ra_ap_syntax::ast::{self, AstNode as _, HasName as _};
use ra_ap_syntax::{SyntaxKind, SyntaxNode};

use super::Findings;
use super::attrs;
use super::project::{CrateFacts, FileFacts};

const RULE: &str = "duplicate-fn-body";
/// Bodies shorter than this many tokens repeat by accident (getters, forwarding calls).
const MIN_TOKENS: usize = 40;
const GENERATED_HEADER_LINES: usize = 5;

/// Where a function with a given normalized body was seen, for the facts.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Site {
    pub path: String,
    pub line: usize,
    pub name: String,
    pub in_trait_impl: bool,
    /// The `#[cfg(..)]` of the function and of the items around it: two copies under different
    /// cfgs are one function written twice for two builds, not a duplicate.
    pub cfg: String,
}

/// The body of `function` with its parameters and locals renamed by order of appearance, or
/// `None` when it is a test or too short. Strings and numbers stay as written: two queries that
/// differ only in a table name are different code.
fn fingerprint(function: &ast::Fn) -> Option<String> {
    let body = function.body()?;
    if super::test_rules::is_test_fn(function) || attrs::in_test(function.syntax()) {
        return None;
    }
    let bound: Vec<String> = function
        .syntax()
        .descendants()
        .filter_map(ast::IdentPat::cast)
        .filter_map(|pat| Some(pat.name()?.text().to_owned()))
        .collect();
    let tokens: Vec<_> = body
        .syntax()
        .descendants_with_tokens()
        .filter_map(ra_ap_syntax::SyntaxElement::into_token)
        .filter(|tok| !matches!(tok.kind(), SyntaxKind::WHITESPACE | SyntaxKind::COMMENT))
        .collect();
    if tokens.len() < MIN_TOKENS {
        return None;
    }
    let mut seen: Vec<String> = Vec::new();
    let mut shown = Vec::with_capacity(tokens.len());
    for tok in &tokens {
        let named_elsewhere = tok.prev_token().is_some_and(|prev| prev.text() == ".")
            || tok.next_token().is_some_and(|next| next.text() == "::");
        let text = tok.text();
        if tok.kind() == SyntaxKind::IDENT && !named_elsewhere && bound.iter().any(|b| b == text) {
            let index = seen
                .iter()
                .position(|known| known == text)
                .unwrap_or_else(|| {
                    seen.push(text.to_owned());
                    seen.len() - 1
                });
            shown.push(format!("${index}"));
        } else {
            shown.push(text.to_owned());
        }
    }
    Some(shown.join(" "))
}

fn cfg_of(function: &ast::Fn) -> String {
    function
        .syntax()
        .ancestors()
        .flat_map(|node| attrs::attrs_of(&node).collect::<Vec<_>>())
        .map(|attr| attrs::tokens_of(&attr))
        .filter(|tokens| tokens.iter().any(|tok| tok == "cfg"))
        .map(|tokens| tokens.concat())
        .collect::<Vec<_>>()
        .join(";")
}

/// A committed output of a generator says so in its first lines; its copies are not the
/// author's to merge.
fn is_generated(root: &SyntaxNode) -> bool {
    let mut header = String::new();
    for token in root
        .descendants_with_tokens()
        .filter_map(ra_ap_syntax::SyntaxElement::into_token)
    {
        header.push_str(token.text());
        if header.matches('\n').count() >= GENERATED_HEADER_LINES {
            break;
        }
    }
    header.lines().take(GENERATED_HEADER_LINES).any(|line| {
        let lower = line.to_lowercase();
        lower.contains("@generated") || lower.contains("do not edit")
    })
}

fn in_trait_impl(function: &ast::Fn) -> bool {
    function
        .syntax()
        .ancestors()
        .skip(1)
        .find_map(ast::Impl::cast)
        .is_some_and(|block| block.trait_().is_some())
}

fn line_of(text: &str, offset: usize) -> usize {
    text.get(..offset)
        .map_or(1, |before| before.matches('\n').count() + 1)
}

/// Adds every function of the file to the crate's table of bodies.
pub fn record(facts: &mut CrateFacts, path: &str, text: &str, root: &SyntaxNode) {
    if is_generated(root) {
        return;
    }
    for function in root.descendants().filter_map(ast::Fn::cast) {
        let (Some(key), Some(name)) = (fingerprint(&function), function.name()) else {
            continue;
        };
        let offset: usize = name.syntax().text_range().start().into();
        facts.dup_sites.entry(key).or_default().push(Site {
            path: path.to_owned(),
            line: line_of(text, offset),
            name: name.text().to_owned(),
            in_trait_impl: in_trait_impl(&function),
            cfg: cfg_of(&function),
        });
    }
}

pub fn check(cx: &mut Findings<'_>, root: &SyntaxNode, path: &str, file: &FileFacts<'_>) {
    let Some(facts) = file
        .facts
        .filter(|_| !cx.is_test_file() && !is_generated(root))
    else {
        return;
    };
    for function in root.descendants().filter_map(ast::Fn::cast) {
        let Some(key) = fingerprint(&function) else {
            continue;
        };
        let Some(sites) = facts.dup_sites.get(&key) else {
            continue;
        };
        let Some(name) = function.name() else {
            continue;
        };
        let offset: usize = name.syntax().text_range().start().into();
        let here = cx.line_of(offset);
        let mut ordered: Vec<&Site> = sites.iter().collect();
        ordered.sort();
        let (Some(first), Some(this)) = (
            ordered.first(),
            ordered
                .iter()
                .find(|site| site.path == path && site.line == here),
        ) else {
            continue;
        };
        if std::ptr::eq(*first, *this) || first.cfg != this.cfg {
            continue;
        }
        let place = format!("{}:{}", first.path, first.line);
        let msg = if first.in_trait_impl && this.in_trait_impl {
            format!(
                "same body in two impls (`{}` at {place}); a generic or a macro would keep them in sync",
                first.name
            )
        } else {
            format!(
                "this body is `{}` at {place} with the locals renamed, so a fix made in one copy is missed in the other; extract the shared code into one function",
                first.name
            )
        };
        cx.at(offset, RULE, msg);
    }
}
