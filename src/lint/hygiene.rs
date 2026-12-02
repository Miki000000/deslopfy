//! Rules about what code and comments say about themselves: leftovers, notes to the reviewer,
//! lint attributes that are too wide, tests that prove nothing.

use ra_ap_syntax::ast::{self, AstNode as _, HasGenericParams as _, HasName as _};
use ra_ap_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};

use super::Findings;
use super::attrs;
use super::comments::words;
use super::project::CrateFacts;
use crate::check::SourceFile;

/// Phrases that announce unfinished work in a `//` or `/* */` comment; matched as whole words.
const COMMENT_PHRASES: [&[&str]; 24] = [
    &["for", "now"],
    &["not", "yet", "implemented"],
    &["in", "a", "real", "implementation"],
    &["for", "simplicity"],
    &["for", "the", "time", "being"],
    &["as", "a", "stopgap"],
    &["quick", "fix"],
    &["quick", "hack"],
    &["i", "will", "clean", "up"],
    &["we", "will", "clean", "up"],
    &["will", "clean", "up", "later"],
    &["clean", "this", "up", "later"],
    &["clean", "it", "up", "later"],
    &["revisit", "later"],
    &["revisit", "this", "later"],
    &["por", "enquanto"],
    &["por", "ora"],
    &["depois", "a", "gente"],
    &["gambiarra"],
    &["só", "pra", "funcionar"],
    &["só", "para", "funcionar"],
    &["ainda", "não", "implementado"],
    &["ainda", "não", "implementada"],
    &["ainda", "não", "implementados"],
];
/// Portuguese work put off that reads as behaviour unless its neighbour is checked: the
/// adjectives mean deferred work only next to [`TEMPORARY_PT_NOUNS`] (`arquivo temporário`
/// is a temp file), `temporariamente` only next to [`DISABLED_PT`] (`bloqueia temporariamente`
/// is behaviour), and `depois` only when no [`AFTER_WORDS`] entry follows it (`depois do envio`).
const TEMPORARY_PT_ADJECTIVES: [&str; 8] = [
    "temporário",
    "temporária",
    "temporários",
    "temporárias",
    "provisório",
    "provisória",
    "provisórios",
    "provisórias",
];
const TEMPORARY_PT_NOUNS: [&str; 8] = [
    "solução",
    "soluções",
    "correção",
    "correções",
    "workaround",
    "hack",
    "fix",
    "remendo",
];
const DISABLED_PT: [&str; 4] = ["comentado", "comentada", "desabilitado", "desabilitada"];
const POSTPONED_VERBS: [&str; 3] = ["ajustar", "implementar", "resolver"];
const AFTER_WORDS: [&str; 7] = ["de", "do", "da", "dos", "das", "que", "disso"];
/// A Portuguese comment that opens with the quick fix itself (`Solução rápida: ..`).
const QUICK_FIX_PT: [&str; 2] = ["solução", "rápida"];
/// A Portuguese comment labelled as not final (`Temporário: ..`), which no temp file is.
const TEMPORARY_PT_LABELS: [&str; 2] = ["temporário:", "provisório:"];
/// Phrases that elide code on purpose; an example file is a demonstration, so they are fine there.
const ELISION_PHRASES: [&[&str]; 7] = [
    &["in", "production", "you", "would"],
    &["in", "a", "real", "application"],
    &["for", "demonstration", "purposes"],
    &["omitted", "for", "brevity"],
    &["rest", "of", "the", "code"],
    &["your", "code", "here"],
    &["implementation", "goes", "here"],
];
/// In docs only the phrases that are unambiguous: "for simplicity" explains a design there,
/// and "not yet implemented" may describe the domain (commands a server does not support), so
/// it counts only when it is said of the item itself ([`says_item_unimplemented`]).
const DOC_PHRASES: [&[&str]; 2] = [&["for", "now"], &["in", "a", "real", "implementation"]];
/// The openings of a doc sentence that say the item itself is unfinished, with or without
/// a `this is` or `it is currently` before the phrase.
const DOC_UNIMPLEMENTED: [&[&str]; 5] = [
    &["not", "yet", "implemented"],
    &["this", "is", "not", "yet", "implemented"],
    &["it", "is", "not", "yet", "implemented"],
    &["this", "is", "currently", "not", "yet", "implemented"],
    &["it", "is", "currently", "not", "yet", "implemented"],
];
/// In strings only these: the shorter hedges are ordinary user-interface text.
const STRING_PHRASES: [&[&str]; 2] = [
    &["not", "yet", "implemented"],
    &["in", "a", "real", "implementation"],
];
/// Single words that mean the same, but only in comments, since a string may name one legitimately.
const DEFERRAL_WORDS: [&str; 3] = ["stub", "placeholder", "dummy"];
/// Words before a [`DEFERRAL_WORDS`] entry that keep it the subject of the comment.
const OPENING_FILLER: [&str; 9] = ["this", "is", "it", "s", "a", "an", "the", "just", "only"];
/// Words after a [`DEFERRAL_WORDS`] entry that still say the code itself is unfinished.
const DEFERRAL_CONTINUATIONS: [&str; 8] = [
    "until",
    "for",
    "to",
    "data",
    "value",
    "values",
    "implementation",
    "code",
];
const TEMPORARY_NOUNS: [&str; 4] = ["fix", "workaround", "solution", "hack"];
/// The history of an edit, wherever it sits in a comment.
const NARRATIVE_ANYWHERE: [&[&str]; 3] = [
    &["to", "fix", "the", "bug"],
    &["mudei", "para"],
    &["antes", "era"],
];
/// Phrases that are history when a comment opens with them, and a description of the code
/// elsewhere (`the socket is no longer readable`, `o estado é alterado para Ativo`). The
/// `switched to` and `replaced with` forms name what came in (`a`, `an`, `use`); `Switched to
/// the branch ..` describes a scenario.
const NARRATIVE_OPENINGS: [&[&str]; 20] = [
    &["now", "uses"],
    &["this", "previously"],
    &["it", "previously"],
    &["we", "previously"],
    &["no", "longer"],
    &["changed", "to"],
    &["this", "was", "changed"],
    &["used", "to", "be"],
    &["this", "used", "to", "be"],
    &["was", "previously"],
    &["replaced", "with", "a"],
    &["replaced", "with", "an"],
    &["this", "was", "replaced", "with"],
    &["switched", "to", "a"],
    &["switched", "to", "an"],
    &["switched", "to", "use"],
    &["switched", "to", "using"],
    &["alterado", "para"],
    &["agora", "usa"],
    &["não", "usa", "mais"],
];
/// Labels that open a comment about an old and a new way of doing a thing; elsewhere `the old
/// version` is a domain word (an updater, a tutorial).
const NARRATIVE_LABELS: [&str; 5] = [
    "fixed:",
    "old version:",
    "new version:",
    "versão antiga:",
    "versão nova:",
];
/// The same history, told by a comment that opens with the edit: `Added this to fix ..`,
/// `Changed from i32 to i64`. Only at the start, where `added entries`, `updated to the cursor`
/// or `fixed size` describe the code instead.
const EDIT_LOG_OPENINGS: [&[&str]; 18] = [
    &["previously"],
    &["added", "this"],
    &["added", "it"],
    &["added", "to", "fix"],
    &["changed", "from"],
    &["changed", "this"],
    &["updated", "to", "use"],
    &["updated", "this"],
    &["fixed", "the", "bug"],
    &["fixed", "a", "bug"],
    &["refactored"],
    &["moved", "from"],
    &["moved", "here"],
    &["adicionado", "para", "corrigir"],
    &["corrigido", "o", "bug"],
    &["refatorado"],
    &["movido", "de"],
    &["substituído", "por"],
];
/// Docs say what an item is, so only phrases that cannot be anything else count there: a doc may
/// legitimately say a thing was `previously` something, or `no longer` does a thing.
const DOC_NARRATIVE_PHRASES: [&[&str]; 1] = [&["now", "uses"]];
const LINT_GROUPS: [&str; 18] = [
    "warnings",
    "unused",
    "clippy::all",
    "clippy::pedantic",
    "clippy::nursery",
    "clippy::restriction",
    "clippy::style",
    "clippy::complexity",
    "clippy::perf",
    "clippy::correctness",
    "clippy::suspicious",
    "clippy::cargo",
    "rust_2018_idioms",
    "rust_2021_compatibility",
    "rust_2024_compatibility",
    "future_incompatible",
    "nonstandard_style",
    "let_underscore",
];
const VERSION_WORDS: [&str; 7] = [
    "_old",
    "_fixed",
    "_improved",
    "_enhanced",
    "_backup",
    "_updated",
    "_refactored",
];
/// Attributes that change nothing about how a function is called.
const NEUTRAL_ATTRS: [&str; 7] = [
    "doc",
    "inline",
    "must_use",
    "expect",
    "deprecated",
    "cold",
    "track_caller",
];

pub fn check(cx: &mut Findings<'_>, file: &SourceFile<'_>) {
    let root = file.tree();
    token_rules(cx, root, in_examples(file.path()));
    if !is_example_or_bench(file.path()) {
        debug_prints(cx, root);
    }
    blanket_expect(cx, file);
    version_suffixes(cx, root);
    const_names(cx, root);
    if let Some(facts) = file.file_facts().facts {
        unused_underscore_params(cx, root, facts);
    }
}

fn start(node: &SyntaxNode) -> usize {
    node.text_range().start().into()
}

/// A doc line as sentences: a line that continues the previous doc line's sentence starts
/// with that sentence's tail, so `/// commands that are\n/// not yet implemented` does not
/// look like a sentence of its own.
fn sentences_of(tok: &SyntaxToken, raw: &str) -> String {
    let previous = std::iter::successors(tok.prev_token(), SyntaxToken::prev_token)
        .find(|before| before.kind() != SyntaxKind::WHITESPACE);
    let continues = previous.is_some_and(|before| {
        before.kind() == tok.kind()
            && !before
                .text()
                .trim_end()
                .ends_with(['.', '!', '?', ';', ':', '/', '*'])
    });
    if continues {
        format!("and {raw}")
    } else {
        raw.to_owned()
    }
}

/// Whether a sentence of the doc opens with one of [`DOC_UNIMPLEMENTED`].
fn says_item_unimplemented(doc: &str) -> bool {
    doc.split(['.', '!', '?', ';', ':'])
        .map(words)
        .any(|sentence| {
            DOC_UNIMPLEMENTED
                .iter()
                .any(|phrase| opens_with(&sentence, phrase))
        })
}

/// The comment text after its `//` or `/*`, where a label such as `fixed:` sits.
fn after_slashes(raw: &str) -> &str {
    raw.trim_start_matches(['/', '*']).trim_start()
}

fn opens_with(text: &[String], phrase: &[&str]) -> bool {
    text.len() >= phrase.len() && text.iter().zip(phrase).all(|(word, want)| word == want)
}

pub fn has_phrase(text: &[String], phrase: &[&str]) -> bool {
    text.windows(phrase.len())
        .any(|window| window.iter().zip(phrase).all(|(word, want)| word == want))
}

fn token_rules(cx: &mut Findings<'_>, root: &SyntaxNode, example: bool) {
    for tok in root
        .descendants_with_tokens()
        .filter_map(SyntaxElement::into_token)
    {
        let offset = tok.text_range().start().into();
        if tok.kind() == SyntaxKind::STRING {
            let text = words(tok.text());
            if STRING_PHRASES
                .iter()
                .any(|phrase| has_phrase(&text, phrase))
            {
                cx.at(offset, "deferral-phrase", DEFERRAL_MSG.into());
            }
        } else if is_comment(tok.kind()) {
            comment_rules(cx, &tok, offset, example);
        }
    }
}

const DEFERRAL_MSG: &str = "this announces unfinished work, which tends to stay forever; finish it now, or delete the code that needs the excuse";

const fn is_comment(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::COMMENT | SyntaxKind::OUTER_DOC_COMMENT | SyntaxKind::INNER_DOC_COMMENT
    )
}

fn comment_rules(cx: &mut Findings<'_>, tok: &SyntaxToken, offset: usize, example: bool) {
    let spoken = super::split_allow(tok.text()).map_or_else(|| tok.text(), |(_, reason)| reason);
    let raw = spoken.to_lowercase();
    let text = words(&raw);
    let is_doc = tok.kind() != SyntaxKind::COMMENT;
    if is_deferral(cx, tok, &text, &raw, example) {
        cx.at(offset, "deferral-phrase", DEFERRAL_MSG.into());
    }
    let in_test = tok.parent().is_some_and(|parent| cx.in_test(&parent));
    if is_narrative(&text, &raw, is_doc, in_test) {
        cx.at(
            offset,
            "narrative-comment",
            "comments say why the code is the way it is, not how it changed; delete the history (git has it)".into(),
        );
    }
}

/// The comment says the code itself is a stub or placeholder: the word opens it (after
/// `this is a`) and ends it or is followed by `until`, `for` and the like. A word that names an
/// object mid-sentence (`drop the dummy guard later`, `stub resolver`) is not a deferral.
fn says_itself_deferred(text: &[String]) -> bool {
    let mut rest = text
        .iter()
        .skip_while(|word| OPENING_FILLER.contains(&word.as_str()));
    rest.next()
        .is_some_and(|word| DEFERRAL_WORDS.contains(&word.as_str()))
        && rest
            .next()
            .is_none_or(|next| DEFERRAL_CONTINUATIONS.contains(&next.as_str()))
}

fn next_to(text: &[String], left: &[&str], right: &[&str]) -> bool {
    text.windows(2).any(|pair| match pair {
        [first, second] => {
            (left.contains(&first.as_str()) && right.contains(&second.as_str()))
                || (left.contains(&second.as_str()) && right.contains(&first.as_str()))
        }
        _ => false,
    })
}

/// Portuguese deferred work whose words also describe behaviour: see [`TEMPORARY_PT_ADJECTIVES`].
fn says_deferred_in_portuguese(text: &[String], raw: &str) -> bool {
    let start = after_slashes(raw);
    TEMPORARY_PT_LABELS
        .iter()
        .any(|label| start.starts_with(label))
        || next_to(text, &TEMPORARY_PT_ADJECTIVES, &TEMPORARY_PT_NOUNS)
        || next_to(text, &["temporariamente"], &DISABLED_PT)
        || opens_with(text, &QUICK_FIX_PT)
        || text.windows(2).enumerate().any(|(index, pair)| match pair {
            [verb, after] => {
                POSTPONED_VERBS.contains(&verb.as_str())
                    && after == "depois"
                    && text
                        .get(index + 2)
                        .is_none_or(|next| !AFTER_WORDS.contains(&next.as_str()))
            }
            _ => false,
        })
}

fn is_deferral(
    cx: &Findings<'_>,
    tok: &SyntaxToken,
    text: &[String],
    raw: &str,
    example: bool,
) -> bool {
    let is_doc = tok.kind() != SyntaxKind::COMMENT;
    let temporary = text.windows(2).any(|pair| match pair {
        [first, second] => first == "temporary" && TEMPORARY_NOUNS.contains(&second.as_str()),
        _ => false,
    });
    let elided = !is_doc
        && !example
        && ELISION_PHRASES
            .iter()
            .any(|phrase| has_phrase(text, phrase));
    let phrases: &[&[&str]] = if is_doc {
        &DOC_PHRASES
    } else {
        &COMMENT_PHRASES
    };
    let loose_word = !is_doc
        && (says_itself_deferred(text)
            || says_deferred_in_portuguese(text, raw)
            || (text.iter().any(|word| word == "mock")
                && !tok.parent().is_some_and(|parent| cx.in_test(&parent))));
    phrases.iter().any(|phrase| has_phrase(text, phrase))
        || elided
        || temporary
        || loose_word
        || (is_doc && says_item_unimplemented(&sentences_of(tok, raw)))
}

const EDIT_VERBS: [&str; 8] = [
    "added",
    "changed",
    "removed",
    "renamed",
    "updated",
    "moved",
    "fixed",
    "refactored",
];

/// A request told as history: the comment opens with it and does not name who asked, or it
/// also names an edit. A bare `as requested` mid-sentence only describes what the code does.
fn says_as_requested(text: &[String]) -> bool {
    text.windows(2).enumerate().any(|(index, pair)| {
        pair == ["as", "requested"]
            && ((index == 0 && text.get(2).is_none_or(|next| next != "by")) || has_edit_verb(text))
    })
}

fn has_edit_verb(text: &[String]) -> bool {
    text.iter().any(|word| EDIT_VERBS.contains(&word.as_str()))
}

/// `Previously ..` in a test explains the bug it guards, and `.. would ..` describes the old behaviour.
fn explains_old_bug(text: &[String], in_test: bool) -> bool {
    opens_with(text, &["previously"]) && (in_test || text.iter().any(|word| word == "would"))
}

/// Edit history. In a `//` comment the phrases that also describe behaviour (`no longer`,
/// `changed to`) count only at the start; `fixed:` and the other [`NARRATIVE_LABELS`] count only
/// as the label that opens it.
fn is_narrative(text: &[String], raw: &str, is_doc: bool, in_test: bool) -> bool {
    if says_as_requested(text) {
        return true;
    }
    if is_doc {
        return DOC_NARRATIVE_PHRASES
            .iter()
            .any(|phrase| has_phrase(text, phrase));
    }
    if explains_old_bug(text, in_test) {
        return false;
    }
    let start = after_slashes(raw);
    NARRATIVE_ANYWHERE
        .iter()
        .any(|phrase| has_phrase(text, phrase))
        || NARRATIVE_OPENINGS
            .iter()
            .chain(&EDIT_LOG_OPENINGS)
            .any(|opening| opens_with(text, opening))
        || NARRATIVE_LABELS
            .iter()
            .any(|label| start.starts_with(label))
}

/// The first Rust version with `#[expect]`, as a minor version of `1.x`.
const EXPECT_MIN_MINOR: u32 = 81;

/// Whether the package can use `#[expect]`: no declared MSRV means it can.
fn expect_available(version: Option<&str>) -> bool {
    version
        .and_then(|version| version.split('.').nth(1))
        .and_then(|minor| minor.parse::<u32>().ok())
        .is_none_or(|minor| minor >= EXPECT_MIN_MINOR)
}

fn in_examples(path: &str) -> bool {
    path.split('/').any(|part| part == "examples")
}

/// The directories under the last `tests/` of a path, without the file name.
fn dirs_under_tests(path: &str) -> Vec<&str> {
    let parts: Vec<&str> = path.split('/').collect();
    let Some(at) = parts.iter().rposition(|part| *part == "tests") else {
        return Vec::new();
    };
    let end = parts.len().saturating_sub(1);
    parts.get(at + 1..end).unwrap_or_default().to_vec()
}

const COMPILE_TEST_DIRS: [&str; 3] = ["fail", "pass", "ui"];

fn is_compile_test_input(path: &str) -> bool {
    dirs_under_tests(path)
        .iter()
        .any(|dir| COMPILE_TEST_DIRS.contains(dir))
}

/// A helper module shared by integration tests: each test crate uses only part of it.
fn is_shared_test_module(path: &str) -> bool {
    !dirs_under_tests(path).is_empty()
}

fn is_crate_root(path: &str) -> bool {
    std::path::Path::new(path)
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|name| matches!(name, "lib.rs" | "main.rs"))
}

/// A `//` comment on the line above the attribute, or after it on its line, explains it.
pub fn attr_explained(attr: &ast::Attr) -> bool {
    let syntax = attr.syntax();
    let above = syntax
        .first_token()
        .and_then(|first| first.prev_token())
        .and_then(|prev| {
            if prev.kind() != SyntaxKind::WHITESPACE {
                Some(prev)
            } else if prev.text().matches('\n').count() <= 1 {
                prev.prev_token()
            } else {
                None
            }
        });
    attr_trailing_comment(attr).is_some()
        || above
            .is_some_and(|tok| tok.kind() == SyntaxKind::COMMENT && !super::is_allow(tok.text()))
}

/// The `//` comment after the attribute on its line, unless it is a `lint-allow`.
pub fn attr_trailing_comment(attr: &ast::Attr) -> Option<SyntaxToken> {
    attr.syntax()
        .last_token()
        .and_then(|last| last.next_token())
        .and_then(|next| {
            if next.kind() != SyntaxKind::WHITESPACE {
                Some(next)
            } else if !next.text().contains('\n') {
                next.next_token()
            } else {
                None
            }
        })
        .filter(|tok| tok.kind() == SyntaxKind::COMMENT && !super::is_allow(tok.text()))
}

/// Lints in `#[allow(a, b::c, reason = "..")]`, each as written (`clippy::all`), with whether
/// a comment inside the parentheses explains it: on the line above it or after it on its line.
fn lints_with_notes(attr: &ast::Attr) -> Vec<(String, bool)> {
    let Some(tree) = attr.syntax().descendants().find_map(ast::TokenTree::cast) else {
        return Vec::new();
    };
    let mut chunks: Vec<(Vec<String>, bool)> = Vec::new();
    let (mut open, mut note_above, mut line_break) = (false, false, false);
    for tok in tree
        .syntax()
        .children_with_tokens()
        .filter_map(SyntaxElement::into_token)
    {
        let kind = tok.kind();
        if kind == SyntaxKind::WHITESPACE {
            line_break |= tok.text().contains('\n');
        } else if kind == SyntaxKind::COMMENT {
            match chunks.last_mut() {
                Some(last) if !line_break => last.1 = true,
                _ => note_above = true,
            }
        } else if tok.text() == "," {
            (open, line_break) = (false, false);
        } else if !matches!(tok.text(), "(" | ")") {
            if !open {
                chunks.push((Vec::new(), note_above));
                (open, note_above) = (true, false);
            }
            if let Some(last) = chunks.last_mut() {
                last.0.push(tok.text().to_owned());
            }
            line_break = false;
        }
    }
    chunks
        .into_iter()
        .filter(|(tokens, _)| !tokens.iter().any(|tok| tok == "="))
        .map(|(tokens, explained)| (tokens.concat(), explained))
        .collect()
}

/// What to write instead of a wide allow: `#[expect]` needs Rust 1.81.
const fn narrow_form(expect_ok: bool) -> &'static str {
    if expect_ok {
        "`#[expect(<lint>, reason = \"..\")]`"
    } else {
        "`#[allow(<lint>)]` with a comment giving the reason"
    }
}

fn named_lints(open: &[&str]) -> String {
    if open.is_empty() {
        "a lint".to_owned()
    } else {
        format!("`{}`", open.join("`, `"))
    }
}

fn report_inner(
    cx: &mut Findings<'_>,
    file: &SourceFile<'_>,
    attr: &ast::Attr,
    kind: &str,
    open: &[&str],
) {
    let at_root = is_crate_root(file.path())
        && attr.syntax().parent().map(|node| node.kind()) == Some(SyntaxKind::SOURCE_FILE);
    let fix = if at_root {
        "set it in the `[lints]` table of `Cargo.toml` with a comment giving the reason".to_owned()
    } else {
        format!(
            "put {} on the one item that needs it",
            narrow_form(expect_available(file.rust_version()))
        )
    };
    cx.at(
        start(attr.syntax()),
        "blanket-expect",
        format!(
            "`#![{kind}(..)]` silences {} for a whole module; {fix}",
            named_lints(open)
        ),
    );
}

fn blanket_expect(cx: &mut Findings<'_>, file: &SourceFile<'_>) {
    if is_compile_test_input(file.path()) {
        return;
    }
    let shared = is_shared_test_module(file.path());
    let skip_tests = file.options().blanket_expect_skip_tests;
    let narrow = narrow_form(expect_available(file.rust_version()));
    for attr in file.tree().descendants().filter_map(ast::Attr::cast) {
        let path = attrs::path_of(&attr);
        let Some(kind) = path
            .first()
            .filter(|name| matches!(name.as_str(), "allow" | "expect"))
        else {
            continue;
        };
        if attr_explained(&attr) {
            continue;
        }
        if skip_tests && cx.in_test(attr.syntax()) {
            continue;
        }
        let spare_dead_code = shared && attr.excl_token().is_some();
        let lints = lints_with_notes(&attr);
        let open: Vec<&str> = lints
            .iter()
            .filter(|(lint, explained)| !(*explained || (spare_dead_code && lint == "dead_code")))
            .map(|(lint, _)| lint.as_str())
            .collect();
        if !lints.is_empty() && open.is_empty() {
            continue;
        }
        if attr.excl_token().is_some() {
            report_inner(cx, file, &attr, kind, &open);
            continue;
        }
        if let Some(group) = open.iter().find(|lint| LINT_GROUPS.contains(lint)) {
            cx.at(
                start(attr.syntax()),
                "blanket-expect",
                format!("`{group}` is a lint group and hides unrelated findings; name the one lint in {narrow}"),
            );
        }
    }
}

/// `_v4` and `_v6` name address families, not versions of one thing.
const ADDRESS_FAMILY_SUFFIXES: [&str; 2] = ["_v4", "_v6"];

/// The name without its version suffix, `None` when it has none.
fn version_stem(name: &str) -> Option<&str> {
    let lower = name.to_ascii_lowercase();
    if ADDRESS_FAMILY_SUFFIXES
        .iter()
        .any(|suffix| lower.ends_with(suffix))
    {
        return None;
    }
    let numbered = lower.rsplit_once("_v").filter(|(stem, digits)| {
        !stem.is_empty() && !digits.is_empty() && digits.chars().all(|ch| ch.is_ascii_digit())
    });
    let cut = match numbered {
        Some((stem, _)) => stem.len(),
        None => VERSION_WORDS
            .iter()
            .find(|suffix| lower.len() > suffix.len() && lower.ends_with(*suffix))
            .map(|suffix| lower.len() - suffix.len())?,
    };
    name.get(..cut)
}

/// Where a definition lives: the kind of item and the scope its siblings share.
type DefScope = (&'static str, String);

fn start_of(node: &SyntaxNode) -> String {
    start(node).to_string()
}

/// The scope that holds `node`; every `impl` of one type is one scope, since methods meet there.
fn container(node: &SyntaxNode) -> String {
    let holder = node.ancestors().skip(1).find(|ancestor| {
        matches!(
            ancestor.kind(),
            SyntaxKind::SOURCE_FILE
                | SyntaxKind::MODULE
                | SyntaxKind::FN
                | SyntaxKind::TRAIT
                | SyntaxKind::IMPL
        )
    });
    holder.map_or_else(String::new, |found| {
        ast::Impl::cast(found.clone())
            .and_then(|item| item.self_ty())
            .map_or_else(
                || start_of(&found),
                |ty| format!("impl {}", ty.syntax().text()),
            )
    })
}

/// `None` for names this rule does not look at, such as a method of a trait impl.
fn def_scope(name: &ast::Name) -> Option<DefScope> {
    let parent = name.syntax().parent()?;
    let in_trait_impl = parent
        .ancestors()
        .skip(1)
        .find_map(ast::Impl::cast)
        .is_some_and(|item| item.trait_().is_some());
    match Some(parent.kind()) {
        Some(SyntaxKind::FN) if !in_trait_impl => Some(("fn", container(&parent))),
        Some(SyntaxKind::STRUCT) => Some(("struct", container(&parent))),
        Some(SyntaxKind::ENUM) => Some(("enum", container(&parent))),
        Some(SyntaxKind::CONST) => Some(("const", container(&parent))),
        Some(SyntaxKind::STATIC) => Some(("static", container(&parent))),
        Some(SyntaxKind::VARIANT) => parent
            .ancestors()
            .find(|node| node.kind() == SyntaxKind::ENUM)
            .map(|owner| ("variant", start_of(&owner))),
        Some(SyntaxKind::RECORD_FIELD) => parent
            .ancestors()
            .find(|node| matches!(node.kind(), SyntaxKind::STRUCT | SyntaxKind::VARIANT))
            .map(|owner| ("field", start_of(&owner))),
        Some(SyntaxKind::IDENT_PAT)
            if name
                .syntax()
                .ancestors()
                .any(|ancestor| ancestor.kind() == SyntaxKind::LET_STMT) =>
        {
            let owner = parent
                .ancestors()
                .find(|node| node.kind() == SyntaxKind::FN);
            Some(("let", owner.as_ref().map(start_of).unwrap_or_default()))
        }
        _ => None,
    }
}

const FORMAT_WORDS: [&str; 4] = ["legacy", "format", "protocol", "api"];

/// A doc that names the same version (`v1`) or calls the item a format, protocol or API says the
/// suffix is the version of that format, not an old copy.
fn doc_names_format(name: &ast::Name, suffix: Option<&str>) -> bool {
    let Some(item) = name.syntax().parent() else {
        return false;
    };
    let version = suffix
        .unwrap_or_default()
        .trim_start_matches('_')
        .to_ascii_lowercase();
    item.children_with_tokens()
        .filter(|child| child.kind() == SyntaxKind::DOC_COMMENT)
        .map(|child| child.to_string().to_ascii_lowercase())
        .any(|doc| {
            words(&doc)
                .iter()
                .any(|word| *word == version || FORMAT_WORDS.contains(&word.as_str()))
        })
}

fn version_suffixes(cx: &mut Findings<'_>, root: &SyntaxNode) {
    let defined: Vec<(DefScope, ast::Name)> = root
        .descendants()
        .filter_map(ast::Name::cast)
        .filter_map(|name| Some((def_scope(&name)?, name)))
        .collect();
    let known: std::collections::HashSet<(&DefScope, String)> = defined
        .iter()
        .map(|(scope, name)| (scope, name.text().to_owned()))
        .collect();
    for (scope, name) in &defined {
        let text = name.text();
        let Some(stem) = version_stem(text) else {
            continue;
        };
        if known.contains(&(scope, stem.to_owned()))
            && !doc_names_format(name, text.get(stem.len()..))
        {
            cx.at(
                start(name.syntax()),
                "version-suffix-ident",
                format!(
                    "`{text}` lives next to `{stem}`, so two versions of one thing exist; replace `{stem}` and drop the suffix"
                ),
            );
        }
    }
}

const SMALL_NUMBERS: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 8] = [
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];
/// `SMALL_NUMBERS` has a word of its own for every number below this; `TENS` covers the rest of
/// the tens.
const FIRST_TENS_WORD: u128 = 20;
const DECADE: u128 = 10;
const HUNDRED: u128 = 100;
const THOUSAND: u128 = 1000;

/// English words of `value`, as they would be written in a constant's name.
fn spelled(value: u128) -> Vec<&'static str> {
    let word = |table: &[&'static str], at: u128| {
        usize::try_from(at)
            .ok()
            .and_then(|index| table.get(index).copied())
            .unwrap_or_default()
    };
    let (head, rest) = match value {
        0..FIRST_TENS_WORD => return vec![word(&SMALL_NUMBERS, value)],
        FIRST_TENS_WORD..HUNDRED => (vec![word(&TENS, value / DECADE - 2)], value % DECADE),
        HUNDRED..THOUSAND => (
            vec![word(&SMALL_NUMBERS, value / HUNDRED), "hundred"],
            value % HUNDRED,
        ),
        _ => (
            [spelled(value / THOUSAND), vec!["thousand"]].concat(),
            value % THOUSAND,
        ),
    };
    if rest == 0 {
        head
    } else {
        [head, spelled(rest)].concat()
    }
}

fn const_names(cx: &mut Findings<'_>, root: &SyntaxNode) {
    let items = root
        .descendants()
        .filter_map(ast::Const::cast)
        .map(|item| (item.name(), item.body()))
        .chain(
            root.descendants()
                .filter_map(ast::Static::cast)
                .map(|item| (item.name(), item.body())),
        );
    for (name, body) in items {
        let (Some(name), Some(ast::Expr::Literal(literal))) = (name, body) else {
            continue;
        };
        let ast::LiteralKind::IntNumber(number) = literal.kind() else {
            continue;
        };
        let Some(value) = number.value().ok() else {
            continue;
        };
        let parts: Vec<String> = name
            .text()
            .split('_')
            .map(str::to_ascii_lowercase)
            .collect();
        let digits = value.to_string();
        let said = spelled(value);
        if parts.contains(&digits) || has_phrase(&parts, &said) {
            cx.at(
                start(name.syntax()),
                "const-named-after-value",
                format!(
                    "`{}` just spells its value `{value}`, so it lies when the value changes; name what the number means",
                    name.text()
                ),
            );
        }
    }
}

/// Whether the function's signature is dictated from outside, so a parameter it ignores is
/// not its own choice: a trait method, a foreign function, or one a framework attribute wires up.
fn signature_is_imposed(function: &ast::Fn) -> bool {
    let owner = function.syntax().ancestors().skip(1).find(|node| {
        matches!(
            node.kind(),
            SyntaxKind::IMPL | SyntaxKind::TRAIT | SyntaxKind::FN | SyntaxKind::MODULE
        )
    });
    let in_trait = owner.as_ref().is_some_and(|node| {
        node.kind() == SyntaxKind::TRAIT
            || ast::Impl::cast(node.clone()).is_some_and(|item| item.trait_().is_some())
    });
    let foreign = function.abi().is_some()
        || function.syntax().ancestors().any(|node| {
            matches!(
                node.kind(),
                SyntaxKind::EXTERN_BLOCK | SyntaxKind::EXTERN_ITEM_LIST
            )
        });
    let framework = attrs::attrs_of(function.syntax()).any(|attr| {
        !attrs::path_of(&attr)
            .first()
            .is_some_and(|name| NEUTRAL_ATTRS.contains(&name.as_str()))
    });
    let cfg_gated_body = function.body().is_some_and(|body| {
        body.syntax()
            .descendants()
            .filter_map(ast::Attr::cast)
            .any(|attr| {
                attrs::tokens_of(&attr)
                    .iter()
                    .find(|tok| !matches!(tok.as_str(), "#" | "!" | "["))
                    .is_some_and(|head| head == "cfg")
            })
    });
    in_trait || foreign || framework || cfg_gated_body
}

/// A parameter typed by a generic of its own function (`_f: F`, `_f: &F`) is there for the bound it checks.
fn is_generic_typed(function: &ast::Fn, param: &ast::Param) -> bool {
    let mut ty = param.ty();
    while let Some(ast::Type::RefType(reference)) = ty {
        ty = reference.ty();
    }
    let Some(ast::Type::PathType(path)) = ty else {
        return false;
    };
    let Some(ident) = path.path().and_then(|path| path.as_single_name_ref()) else {
        return false;
    };
    function.generic_param_list().is_some_and(|list| {
        list.generic_params().any(|generic| {
            matches!(&generic, ast::GenericParam::TypeParam(found)
                if found.name().is_some_and(|name| name.text() == ident.text()))
        })
    })
}

fn unused_underscore_params(cx: &mut Findings<'_>, root: &SyntaxNode, facts: &CrateFacts) {
    for function in root.descendants().filter_map(ast::Fn::cast) {
        let Some(fn_name) = function.name().map(|name| name.text().to_owned()) else {
            continue;
        };
        let ambiguous = facts.fn_names.get(&fn_name).is_some_and(|count| *count > 1);
        if ambiguous || facts.value_names.contains(&fn_name) || signature_is_imposed(&function) {
            continue;
        }
        for param in function
            .param_list()
            .into_iter()
            .flat_map(|list| list.params())
        {
            let Some(ast::Pat::IdentPat(pat)) = param.pat() else {
                continue;
            };
            let Some(name) = pat.name().filter(|name| name.text().starts_with('_')) else {
                continue;
            };
            if is_generic_typed(&function, &param) {
                continue;
            }
            cx.at(
                start(name.syntax()),
                "unused-underscore-param",
                format!("`{}` is a parameter of `{fn_name}` that nothing reads, and nothing outside it requires; remove it from the signature and its callers", name.text()),
            );
        }
    }
}

const DEBUG_PRINT_RULE: &str = "debug-print-leftover";
const PRINT_MACROS: [&str; 4] = ["print", "println", "eprint", "eprintln"];
const HERE_MARKERS: [&str; 3] = ["here", "here!", "got here"];
const DEBUG_PREFIXES: [&str; 2] = ["debug", "xxx"];
const DEBUG_WORD: &str = "debug";

fn is_example_or_bench(path: &str) -> bool {
    ["examples/", "benches/"]
        .iter()
        .any(|dir| path.starts_with(dir) || path.contains(&format!("/{dir}")))
}

/// A format string that is only one Debug placeholder: `{:?}`, `{x:?}`, `{:#?}`, `{x:#?}`.
fn is_bare_debug_dump(format: &str) -> bool {
    let trimmed = format.trim();
    let Some(inside) = trimmed
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
    else {
        return false;
    };
    let Some((name, spec)) = inside.split_once(':') else {
        return false;
    };
    !inside.contains(['{', '}'])
        && name.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
        && matches!(spec, "?" | "#?")
}

/// `debug: ..`, a second marker word of the same kind, or `[debug] ..`: a label a person puts to find a line.
fn has_debug_label(format: &str) -> bool {
    let text = format.trim_start();
    let opens_with_word = text
        .to_lowercase()
        .strip_prefix(DEBUG_WORD)
        .is_some_and(|rest| !rest.starts_with(|ch: char| ch.is_alphanumeric()));
    opens_with_word
        || DEBUG_PREFIXES.iter().any(|label| {
            let lower = text.to_lowercase();
            let wanted = *label;
            lower
                .strip_prefix(wanted)
                .is_some_and(|rest| rest.starts_with(':'))
                || lower
                    .strip_prefix('[')
                    .and_then(|rest| rest.strip_prefix(wanted))
                    .is_some_and(|rest| rest.starts_with(']'))
        })
}

/// Inside an `if`, a `match` arm or a `let .. else`: the code chose to print, as for a
/// `--print-config` flag or a failure report, so a bare Debug dump there is output on purpose.
fn in_branch(node: &SyntaxNode) -> bool {
    node.ancestors()
        .take_while(|ancestor| ancestor.kind() != SyntaxKind::FN)
        .any(|ancestor| {
            matches!(
                ancestor.kind(),
                SyntaxKind::IF_EXPR | SyntaxKind::MATCH_ARM | SyntaxKind::LET_ELSE
            )
        })
}

/// A `debug*` function exists to print: its dumps are its purpose, not leftovers.
fn in_debug_fn(node: &SyntaxNode) -> bool {
    node.ancestors()
        .find_map(ast::Fn::cast)
        .and_then(|function| function.name())
        .is_some_and(|name| name.text().starts_with("debug"))
}

/// A print that is a marker (`here`), a labelled debug line, or only a Debug dump: output only
/// its author wanted while working on the code, left in production.
fn debug_prints(cx: &mut Findings<'_>, root: &SyntaxNode) {
    for mac in root
        .descendants()
        .filter_map(ast::MacroCall::cast)
        .filter(|mac| !in_debug_fn(mac.syntax()))
    {
        let is_dbg = mac
            .path()
            .and_then(|path| path.segment()?.name_ref())
            .is_some_and(|name| name.text() == "dbg");
        if is_dbg && !cx.in_test(mac.syntax()) {
            cx.at(
                start(mac.syntax()),
                DEBUG_PRINT_RULE,
                "`dbg!` is a debugging aid that prints on every run; remove it".into(),
            );
            continue;
        }
        let named = mac
            .path()
            .and_then(|path| path.segment()?.name_ref())
            .is_some_and(|name| PRINT_MACROS.contains(&name.text()));
        let format = mac.token_tree().and_then(|tree| {
            tree.syntax()
                .descendants_with_tokens()
                .filter_map(SyntaxElement::into_token)
                .find(|tok| tok.kind() == SyntaxKind::STRING)
        });
        let (true, Some(format)) = (named, format) else {
            continue;
        };
        let open = format.text().find('"').map_or(0, |at| at + 1);
        let close = format
            .text()
            .rfind('"')
            .unwrap_or_else(|| format.text().len());
        let text = format.text().get(open..close.max(open)).unwrap_or_default();
        let marker = HERE_MARKERS.contains(&text.trim().to_lowercase().as_str());
        let dump = is_bare_debug_dump(text) && !in_branch(mac.syntax());
        if (marker || has_debug_label(text) || dump) && !cx.in_test(mac.syntax()) {
            cx.at(
                start(mac.syntax()),
                DEBUG_PRINT_RULE,
                format!("`{}` looks like debugging left in the code, and prints on every run; remove it, or log a message that says what it shows", text.trim()),
            );
        }
    }
}
