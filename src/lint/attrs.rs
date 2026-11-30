//! Attribute facts shared by rules that treat test code, framework hooks or lint attributes
//! specially.

use ra_ap_syntax::ast::{self, AstNode as _};
use ra_ap_syntax::{SyntaxKind, SyntaxNode};

use super::paths::segments;

/// The outer attributes written directly on `node`.
pub fn attrs_of(node: &SyntaxNode) -> impl Iterator<Item = ast::Attr> {
    node.children().filter_map(ast::Attr::cast)
}

/// The segments of the attribute's path: `["tokio", "test"]` for `#[tokio::test]`.
#[must_use]
pub fn path_of(attr: &ast::Attr) -> Vec<String> {
    attr.path()
        .and_then(|path| segments(&path))
        .unwrap_or_default()
}

/// Every token under the node, without trivia (`cfg` predicates are not token trees to the
/// parser, so there is no argument list to ask for).
#[must_use]
pub fn tokens(node: &SyntaxNode) -> Vec<String> {
    node.descendants_with_tokens()
        .filter_map(ra_ap_syntax::SyntaxElement::into_token)
        .filter(|tok| !matches!(tok.kind(), SyntaxKind::WHITESPACE | SyntaxKind::COMMENT))
        .map(|tok| tok.text().to_owned())
        .collect()
}

/// [`tokens`] of an attribute, e.g. `["#", "[", "derive", "(", "Debug", ")", "]"]`.
#[must_use]
pub fn tokens_of(attr: &ast::Attr) -> Vec<String> {
    tokens(attr.syntax())
}

/// `#[name]`, or `#[cfg_attr(pred, name(..))]`, which applies it in the builds that matter
/// to it (`should_panic` under `debug_assertions`).
#[must_use]
pub fn is_named(attr: &ast::Attr, name: &str) -> bool {
    if path_of(attr) == [name] {
        return true;
    }
    let tokens = tokens_of(attr);
    let head = tokens
        .iter()
        .find(|tok| !matches!(tok.as_str(), "#" | "!" | "["));
    head.is_some_and(|head| head == "cfg_attr") && tokens.iter().any(|tok| tok == name)
}

/// Attribute names (last path segment) that mark a function as a test.
const TEST_ATTRS: [&str; 6] = [
    "test",
    "rstest",
    "test_case",
    "wasm_bindgen_test",
    "quickcheck",
    "proptest",
];

/// Whether the attribute's last path segment is one of the test attributes.
#[must_use]
pub fn is_test_marker(attr: &ast::Attr) -> bool {
    path_of(attr)
        .last()
        .is_some_and(|last| TEST_ATTRS.contains(&last.as_str()))
}

/// `#[test]`, `#[tokio::test]`, `#[rstest]`, `#[test_case(..)]`, `#[wasm_bindgen_test]`,
/// `#[quickcheck]`, `#[proptest]` (by the last path segment), or a `cfg` that mentions `test`
/// outside a `not(..)`.
#[must_use]
pub fn is_test_attr(attr: &ast::Attr) -> bool {
    if is_test_marker(attr) {
        return true;
    }
    let tokens = tokens_of(attr);
    let head = tokens
        .iter()
        .find(|tok| !matches!(tok.as_str(), "#" | "!" | "["));
    head.is_some_and(|head| head == "cfg") && mentions_test(&tokens)
}

/// Whether a `test` predicate sits outside every `not(..)`, however deep (`all(unix, test)`
/// does, `not(any(test, unix))` does not).
fn mentions_test(tokens: &[String]) -> bool {
    let mut negated: Vec<bool> = Vec::new();
    for (index, tok) in tokens.iter().enumerate() {
        let outer = negated.last().copied().unwrap_or(false);
        if tok == "(" {
            let after_not = index
                .checked_sub(1)
                .and_then(|prev| tokens.get(prev))
                .is_some_and(|prev| prev == "not");
            negated.push(outer ^ after_not);
        } else if tok == ")" {
            negated.truncate(negated.len().saturating_sub(1));
        } else if tok == "test" && !outer {
            return true;
        }
    }
    false
}

/// Whether the node is, or sits inside, an item marked as test code.
#[must_use]
pub fn in_test(node: &SyntaxNode) -> bool {
    node.ancestors()
        .any(|ancestor| attrs_of(&ancestor).any(|attr| is_test_attr(&attr)))
}
