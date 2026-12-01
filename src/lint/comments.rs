use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};

use ra_ap_syntax::{
    Edition, NodeOrToken, SourceFile, SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken, WalkEvent,
};

use super::Findings;
use super::hygiene::has_phrase;
use crate::config::Options;

/// Issue references that record a marker's work as tracked: `#123`, or a number after these paths.
const ISSUE_PATHS: [&str; 2] = ["/issues/", "/pull/"];
/// Notes that start a comment which is prose or notation, not code, though it parses as Rust.
const NOTATION_LEADS: [&str; 2] = ["e.g.", "i.e."];

const STOPWORDS: &[&str] = &[
    "the", "a", "an", "of", "for", "to", "this", "that", "returns", "return", "get", "gets", "set",
    "sets", "is", "are", "new", "create", "creates", "and", "or", "in", "on", "with", "by", "from",
    "as", "it", "its", "be", "one",
];
const GENERIC: &[&str] = &[
    "mode", "kind", "type", "state", "info", "data", "value", "struct", "enum", "field", "variant",
    "function", "method", "trait", "module", "item", "default", "instance", "helper",
];
const MARKERS: [&str; 4] = ["TODO", "FIXME", "XXX", "HACK"];
/// Portuguese labels that are ordinary words in prose (`o status PENDENTE aguarda`), so they mark
/// deferred work only as a label directly followed by a colon, with or without a name in
/// parentheses.
const LABELED_MARKERS: [&str; 2] = ["FAZER", "PENDENTE"];
/// Portuguese words no English comment or identifier uses; one of them marks a comment as
/// Portuguese, which is what lets [`PT_SHARED_WORDS`] count as stopwords there.
const PT_SIGNAL_WORDS: [&str; 7] = ["um", "uma", "ao", "pelo", "pela", "para", "que"];
/// Portuguese function words that are also English words or tokens (`no`, `do`, `os`, `I/O`,
/// `de-`), so they are stopwords only in a comment marked Portuguese, otherwise `// no timeout`
/// above `let timeout = None;` would turn into a finding.
const PT_SHARED_WORDS: [&str; 13] = [
    "o", "os", "as", "da", "das", "de", "do", "dos", "em", "na", "no", "com", "e",
];
/// The commonest verbs of Portuguese code comments, read as the English word identifiers use.
/// A key without accent that is an English word (`le` is little-endian) stays out of the table.
const PT_VERBS: [(&str, &str); 13] = [
    ("lê", "read"),
    ("ler", "read"),
    ("escreve", "write"),
    ("grava", "write"),
    ("abre", "open"),
    ("fecha", "close"),
    ("cria", "create"),
    ("envia", "send"),
    ("retorna", "return"),
    ("carrega", "load"),
    ("salva", "save"),
    ("apaga", "delete"),
    ("deleta", "delete"),
];
/// Compound operators come before their single-character parts, which they contain.
const OPERATOR_WORDS: [(&str, &str); 12] = [
    ("+=", " increment add "),
    ("-=", " decrement subtract "),
    ("==", " equal equals compare "),
    ("!=", " not equal "),
    ("&&", " and "),
    ("||", " or "),
    ("!", " not "),
    ("*", " multiply multiplied times product "),
    ("+", " add added plus sum "),
    ("-", " subtract subtracted minus "),
    ("/", " divide divided over quotient "),
    ("%", " modulo mod remainder "),
];
/// English, plus the unambiguous reason and constraint words of Portuguese (`porque`, `pois`,
/// `senão`, `garante`, `precisa`, `evita`), French (`parce`, `puisque`, `sinon`) and German
/// (`weil`, `sonst`), the languages teams most often comment in; `extra-why-words` adds the rest.
const WHY_WORDS: [&str; 36] = [
    "must",
    "need",
    "needs",
    "needed",
    "required",
    "requires",
    "guarantee",
    "guarantees",
    "invariant",
    "ensure",
    "ensures",
    "avoid",
    "avoids",
    "prevent",
    "prevents",
    "because",
    "since",
    "so",
    "otherwise",
    "unless",
    "porque",
    "pois",
    "senão",
    "garante",
    "garantem",
    "precisa",
    "precisam",
    "obrigatório",
    "obrigatória",
    "evita",
    "invariante",
    "parce",
    "puisque",
    "sinon",
    "weil",
    "sonst",
];
/// The constraint words of `WHY_WORDS`, which stop being reasons when they only head a label.
const CONSTRAINT_WORDS: [&str; 11] = [
    "must",
    "need",
    "needs",
    "needed",
    "required",
    "requires",
    "guarantee",
    "guarantees",
    "invariant",
    "ensure",
    "ensures",
];
/// A comment that opens with one of these states its reason by convention (a safety argument,
/// a known limit, a measured cost, an invariant), so it needs no `because`.
const REASON_TAGS: [&str; 4] = ["SAFETY:", "shortcut:", "PERF:", "INVARIANT:"];
/// `NOTE:` and `NOTE(who):` open a comment in any case; the note is the reason.
const NOTE_TAG: &str = "note";
/// Phrases of constraint or intent whose words alone are not reasons.
const WHY_PHRASES: [&str; 5] = ["in case", "make sure", "to avoid", "in order to", "so that"];
/// The Portuguese phrases, matched on whole words so `compara que` is not `para que` and
/// `para quem` is not either.
const PT_WHY_PHRASES: [&[&str]; 5] = [
    &["para", "que"],
    &["pra", "que"],
    &["por", "causa"],
    &["caso", "contrário"],
    &["não", "pode"],
];

const WHY_MSG: &str = "comment says what the code does, not why, so it rots when the code changes; delete it, or keep only a reason, constraint or workaround the code cannot show";
const REDUNDANT_COMMENT_MSG: &str = "comment restates the code next to it and will drift from it; delete it, or rename or extract a function so the code explains itself";
const REDUNDANT_DOC_MSG: &str = "doc restates the item's name or signature, so it adds nothing the compiler does not show; delete it, or say what the signature cannot: a reason, constraint or unit";

type DocKey = (usize, bool);
type DocBlock = (SyntaxNode, Vec<(usize, String)>);

struct PlainComment {
    line: usize,
    /// The last line of a `/* */` comment; the same as `line` for `//`.
    end: usize,
    trailing: bool,
    /// Only own-line `//` comments join a group; a `/* */` comment is a group by itself.
    joins: bool,
    /// The kind of the first token before the comment that is not whitespace.
    prev: Option<SyntaxKind>,
    /// The kind of the first token after the comment that is not whitespace.
    next: Option<SyntaxKind>,
    text: String,
    in_test: bool,
}

fn neighbour(
    tok: &SyntaxToken,
    step: fn(&SyntaxToken) -> Option<SyntaxToken>,
) -> Option<SyntaxToken> {
    std::iter::successors(step(tok), step).find(|other| other.kind() != SyntaxKind::WHITESPACE)
}

fn has_issue_number(text: &str) -> bool {
    let digit_after = |needle: &str| {
        text.match_indices(needle).any(|(at, _)| {
            text.get(at + needle.len()..)
                .and_then(|rest| rest.chars().next())
                .is_some_and(|ch| ch.is_ascii_digit())
        })
    };
    digit_after("#") || ISSUE_PATHS.iter().any(|path| digit_after(path))
}

/// The `//` comment on the very next line, which a marker's link may sit on.
fn comment_below(tok: &SyntaxToken) -> Option<SyntaxToken> {
    let gap = tok
        .next_token()
        .filter(|ws| ws.kind() == SyntaxKind::WHITESPACE && ws.text().matches('\n').count() == 1)?;
    gap.next_token()
        .filter(|next| next.kind() == SyntaxKind::COMMENT && next.text().starts_with("//"))
}

fn tracked_marker(tok: &SyntaxToken) -> bool {
    has_issue_number(tok.text())
        || (tok.text().starts_with("//")
            && comment_below(tok).is_some_and(|next| has_issue_number(next.text())))
}

/// The marker word of a comment, whether a bare English one or a Portuguese label.
fn deferred_marker(raw: &str) -> Option<&str> {
    raw.split(|ch: char| !ch.is_alphanumeric())
        .find(|word| MARKERS.contains(word))
        .or_else(|| {
            LABELED_MARKERS
                .into_iter()
                .find(|label| is_label(raw, label))
        })
}

fn is_label(raw: &str, label: &str) -> bool {
    raw.match_indices(label).any(|(at, _)| {
        let starts_word = raw
            .get(..at)
            .and_then(|before| before.chars().next_back())
            .is_none_or(|ch| !ch.is_alphanumeric());
        let after = raw.get(at + label.len()..).unwrap_or_default();
        let named = after
            .strip_prefix('(')
            .and_then(|rest| rest.split_once(')'))
            .is_some_and(|(_, tail)| tail.starts_with(':'));
        starts_word && (after.starts_with(':') || named)
    })
}

pub fn check(cx: &mut Findings<'_>, root: &SyntaxNode, file_stem: &str, options: &Options) {
    step_comments(cx, root);
    hedge_comments(cx, root);
    let mut docs: BTreeMap<DocKey, DocBlock> = BTreeMap::new();
    let mut plain = Vec::new();
    for tok in root
        .descendants_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .filter(is_comment)
    {
        let raw = tok.text();
        let offset: usize = tok.text_range().start().into();
        let line = cx.line_of(offset);
        let in_test = tok.parent().is_some_and(|parent| cx.in_test(&parent));
        if let Some(marker) = deferred_marker(raw).filter(|_| !tracked_marker(&tok)) {
            cx.diag(line, "todo-marker", format!("`{marker}` marks deferred work in a comment, which gets forgotten; finish it now or delete the comment"));
        }
        if is_doc(raw) {
            collect_doc(&mut docs, &tok, line);
        } else if raw.starts_with("//") {
            let trailing = cx
                .source_before(offset)
                .rsplit('\n')
                .next()
                .is_some_and(|before| !before.trim().is_empty());
            if super::is_allow(raw) {
                continue;
            }
            let text = raw.trim_start_matches('/').trim().to_owned();
            plain.push(PlainComment {
                line,
                end: line,
                trailing,
                joins: true,
                prev: neighbour(&tok, SyntaxToken::prev_token).map(|other| other.kind()),
                next: neighbour(&tok, SyntaxToken::next_token).map(|other| other.kind()),
                text,
                in_test,
            });
        } else if raw.starts_with("/*") {
            let trailing = cx
                .source_before(offset)
                .rsplit('\n')
                .next()
                .is_some_and(|before| !before.trim().is_empty());
            plain.push(PlainComment {
                line,
                end: line + raw.matches('\n').count(),
                trailing,
                joins: false,
                prev: neighbour(&tok, SyntaxToken::prev_token).map(|other| other.kind()),
                next: neighbour(&tok, SyntaxToken::next_token).map(|other| other.kind()),
                text: block_text(raw),
                in_test,
            });
        }
    }
    for ((_, inner), (parent, lines)) in docs {
        check_doc(cx, inner, &parent, &lines, file_stem);
    }
    plain_groups(cx, plain, options);
}

/// The prose of a `/* */` comment: delimiters and the leading `*` of each line removed.
fn block_text(raw: &str) -> String {
    let inner = raw
        .strip_prefix("/*")
        .and_then(|rest| rest.strip_suffix("*/"))
        .unwrap_or(raw);
    inner
        .lines()
        .map(|line| line.trim().trim_start_matches('*').trim())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_comment(tok: &SyntaxToken) -> bool {
    matches!(
        tok.kind(),
        SyntaxKind::COMMENT | SyntaxKind::OUTER_DOC_COMMENT | SyntaxKind::INNER_DOC_COMMENT
    )
}

fn is_doc(raw: &str) -> bool {
    raw.starts_with("///") && !raw.starts_with("////")
        || raw.starts_with("//!")
        || raw.starts_with("/**") && !raw.starts_with("/***") && raw != "/**/"
        || raw.starts_with("/*!")
}

fn collect_doc(docs: &mut BTreeMap<DocKey, DocBlock>, tok: &SyntaxToken, line: usize) {
    let Some(parent) = tok.parent().and_then(|doc| doc.parent()) else {
        return;
    };
    let raw = tok.text();
    let inner = raw.starts_with("//!") || raw.starts_with("/*!");
    let content = raw
        .trim_start_matches(['/', '*', '!'])
        .trim_end_matches(['*', '/']);
    let key = (parent.text_range().start().into(), inner);
    docs.entry(key)
        .or_insert_with(|| (parent, Vec::new()))
        .1
        .push((line, content.into()));
}

fn check_doc(
    cx: &mut Findings<'_>,
    inner: bool,
    parent: &SyntaxNode,
    lines: &[(usize, String)],
    file_stem: &str,
) {
    let target = if inner && parent.kind() != SyntaxKind::SOURCE_FILE {
        parent.parent().unwrap_or_else(|| parent.clone())
    } else {
        parent.clone()
    };
    let known = if target.kind() == SyntaxKind::SOURCE_FILE {
        stems(file_stem).into_iter().collect()
    } else {
        header_idents(&target)
    };
    let prose = lines
        .iter()
        .map(|(_, text)| text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    if all_covered(&prose, &known) {
        cx.diag(
            lines.first().map_or(1, |first| first.0),
            "redundant-doc",
            format!("{REDUNDANT_DOC_MSG} (`{}`)", prose.trim()),
        );
    }
}

pub fn words(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut current = String::new();
    for (index, &ch) in chars.iter().enumerate() {
        if !ch.is_alphanumeric() {
            out.push(std::mem::take(&mut current));
            continue;
        }
        let prev = index
            .checked_sub(1)
            .and_then(|before| chars.get(before))
            .copied();
        let next = chars.get(index + 1).copied();
        let camel_edge = ch.is_uppercase()
            && prev.is_some_and(|before| {
                before.is_lowercase()
                    || before.is_ascii_digit()
                    || (before.is_uppercase() && next.is_some_and(char::is_lowercase))
            });
        if camel_edge {
            out.push(std::mem::take(&mut current));
        }
        current.extend(ch.to_lowercase());
    }
    out.push(current);
    out.retain(|word| !word.is_empty());
    out
}

/// A stem shorter than this is another word, not the same one without a suffix: `is` is not
/// `i` plus `s`.
const MIN_STEM_LEN: usize = 3;

fn stem(word: &str) -> &str {
    let base = ["ing", "ed", "es", "s"]
        .iter()
        .find_map(|suffix| {
            word.strip_suffix(suffix)
                .filter(|rest| rest.len() >= MIN_STEM_LEN)
        })
        .unwrap_or(word);
    base.strip_suffix('e')
        .filter(|rest| rest.len() >= MIN_STEM_LEN)
        .unwrap_or(base)
}

fn stems(text: &str) -> Vec<String> {
    words(text)
        .iter()
        .map(|word| stem(&fold(word)).to_owned())
        .collect()
}

/// Portuguese accents folded away, so `usuário` in a comment meets `usuario` in code.
const fn fold_char(ch: char) -> char {
    match ch {
        'á' | 'à' | 'â' | 'ã' => 'a',
        'é' | 'ê' => 'e',
        'í' => 'i',
        'ó' | 'ô' | 'õ' => 'o',
        'ú' | 'ü' => 'u',
        'ç' => 'c',
        other => other,
    }
}

/// Borrowed when there is nothing to fold, which is every word of an English comment.
fn fold(word: &str) -> Cow<'_, str> {
    if word.is_ascii() {
        Cow::Borrowed(word)
    } else {
        Cow::Owned(word.chars().map(fold_char).collect())
    }
}

fn is_portuguese(tokens: &[String]) -> bool {
    tokens.iter().any(|word| {
        PT_SIGNAL_WORDS.contains(&word.as_str())
            || PT_VERBS.iter().any(|(verb, _)| *verb == word.as_str())
    })
}

fn english_verb(word: String, portuguese: bool) -> String {
    if !portuguese {
        return word;
    }
    PT_VERBS
        .iter()
        .find(|(verb, _)| *verb == word)
        .map_or(word, |(_, english)| (*english).to_owned())
}

fn is_stopword(word: &str, portuguese: bool) -> bool {
    STOPWORDS.contains(&word)
        || GENERIC.contains(&word)
        || (portuguese && (PT_SIGNAL_WORDS.contains(&word) || PT_SHARED_WORDS.contains(&word)))
}

fn prose_words(text: &str) -> Vec<String> {
    let tokens = words(text);
    let portuguese = is_portuguese(&tokens);
    tokens
        .into_iter()
        .map(|word| english_verb(word, portuguese))
        .filter(|word| !is_stopword(word, portuguese))
        .map(|word| stem(&fold(&word)).to_owned())
        .collect()
}

fn all_covered(prose: &str, known: &HashSet<String>) -> bool {
    prose.chars().any(char::is_alphanumeric)
        && prose_words(prose).iter().all(|word| known.contains(word))
}

/// `/* wanter = */ false` and `/*name:*/ true` name an argument, which is what `bool-literal-arg`
/// asks for.
fn is_argument_name(comment: &PlainComment) -> bool {
    let name = comment.text.trim();
    let Some(name) = name.strip_suffix('=').or_else(|| name.strip_suffix(':')) else {
        return false;
    };
    let name = name.trim();
    !comment.joins && !name.is_empty() && name.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
}

/// Whether a comment's text gives a reason; shared with the rules that accept a comment as the
/// reason for something, so "a reason" means one thing.
pub fn states_why(prose: &str, extra_why: &[String]) -> bool {
    let tokens = words(prose);
    let label = usize::from(opens_with_label(prose, &tokens));
    let word_why = tokens.iter().skip(label).any(|word| {
        WHY_WORDS.contains(&word.as_str()) || extra_why.iter().any(|extra| extra == word)
    });
    let phrase_why = PT_WHY_PHRASES
        .iter()
        .any(|phrase| has_phrase(&tokens, phrase));
    if word_why || phrase_why {
        return true;
    }
    let spaced = tokens.join(" ");
    WHY_PHRASES.iter().any(|phrase| spaced.contains(phrase))
        || REASON_TAGS.iter().any(|tag| prose.starts_with(tag))
        || is_note(prose)
}

/// `Required, with equals` and a lone `Required.` name a case; the word is no reason there.
fn opens_with_label(prose: &str, words: &[String]) -> bool {
    let Some(first) = words.first() else {
        return false;
    };
    if !CONSTRAINT_WORDS.contains(&first.as_str()) {
        return false;
    }
    let rest = prose
        .trim_start()
        .get(first.len()..)
        .unwrap_or("")
        .trim_end();
    rest.is_empty() || rest == "." || rest.starts_with(',')
}

fn is_note(prose: &str) -> bool {
    let (Some(head), Some(rest)) = (prose.get(..NOTE_TAG.len()), prose.get(NOTE_TAG.len()..))
    else {
        return false;
    };
    head.eq_ignore_ascii_case(NOTE_TAG) && rest.starts_with([':', '('])
}

fn header_idents(node: &SyntaxNode) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut walk = node.preorder_with_tokens();
    while let Some(event) = walk.next() {
        let WalkEvent::Enter(element) = event else {
            continue;
        };
        match element {
            NodeOrToken::Node(child) if child != *node && skipped_in_header(child.kind()) => {
                walk.skip_subtree();
            }
            NodeOrToken::Token(tok) if tok.kind() == SyntaxKind::IDENT => {
                out.extend(stems(tok.text()));
            }
            NodeOrToken::Node(_) | NodeOrToken::Token(_) => {}
        }
    }
    out
}

const fn skipped_in_header(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::BLOCK_EXPR
            | SyntaxKind::ASSOC_ITEM_LIST
            | SyntaxKind::ITEM_LIST
            | SyntaxKind::ATTR
    )
}

fn plain_groups(cx: &mut Findings<'_>, plain: Vec<PlainComment>, options: &Options) {
    let mut groups: Vec<Vec<PlainComment>> = Vec::new();
    for comment in plain {
        match groups.last_mut() {
            Some(group)
                if comment.joins
                    && !comment.trailing
                    && group.last().is_some_and(|prev| {
                        prev.joins && !prev.trailing && prev.end + 1 == comment.line
                    }) =>
            {
                group.push(comment);
            }
            _ => groups.push(vec![comment]),
        }
    }
    for group in groups {
        check_group(cx, &group, options);
    }
}

fn code_beside(cx: &Findings<'_>, head: &PlainComment, tail: &PlainComment) -> String {
    if head.trailing {
        let line = cx.line_text(head.line);
        line.split_once("//")
            .map_or(line, |(code, _)| code)
            .to_owned()
    } else {
        cx.line_text(tail.end + 1).to_owned()
    }
}

fn check_group(cx: &mut Findings<'_>, group: &[PlainComment], options: &Options) {
    let (Some(head), Some(tail)) = (group.first(), group.last()) else {
        return;
    };
    let body = group
        .iter()
        .map(|comment| comment.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    if looks_like_code(&body) {
        cx.diag(
            head.line,
            "commented-out-code",
            "commented-out code rots and git already keeps it; delete it".into(),
        );
        return;
    }
    if is_argument_name(head)
        || (head.prev == Some(SyntaxKind::L_CURLY) && tail.next == Some(SyntaxKind::R_CURLY))
    {
        return;
    }
    let code = code_beside(cx, head, tail);
    let has_code = !code.trim().is_empty() && !code.trim_start().starts_with("//");
    let known: HashSet<String> = stems(
        &OPERATOR_WORDS
            .iter()
            .fold(code, |text, (op, spelled)| text.replace(op, spelled)),
    )
    .into_iter()
    .collect();
    if has_code && !prose_words(&body).is_empty() && all_covered(&body, &known) {
        let skipped = head.in_test && options.redundant_comment_skip_tests;
        if !skipped && is_restatement(&body) {
            cx.diag(
                head.line,
                "redundant-comment",
                format!("{REDUNDANT_COMMENT_MSG} (`{body}`)"),
            );
        }
    } else if !is_section_title(&body) && !states_why(&body, &options.extra_why_words) {
        cx.diag(head.line, "comment-without-why", WHY_MSG.into());
    }
}

/// `// ===== Benchmarks =====`: a heading that divides the file, not a claim about code.
fn is_section_title(body: &str) -> bool {
    const DECORATION: &str = "=-*#~";
    const MIN_RUN: usize = 3;
    let body = body.trim();
    let run = |chars: &mut dyn Iterator<Item = char>| {
        let first = chars.next().filter(|ch| DECORATION.contains(*ch));
        first.map_or(0, |first| 1 + chars.take_while(|ch| *ch == first).count())
    };
    run(&mut body.chars()) >= MIN_RUN && run(&mut body.chars().rev()) >= MIN_RUN
}

/// `// done;` parses as a statement, so bare words alone do not count as code.
fn looks_like_code(body: &str) -> bool {
    let body = body.trim();
    if NOTATION_LEADS.iter().any(|lead| body.starts_with(lead)) || is_complexity(body) {
        return false;
    }
    let parses = |src: &str| {
        let file = SourceFile::parse(src, Edition::Edition2024);
        file.errors().is_empty().then(|| file.syntax_node())
    };
    let terminated = body.ends_with(';') || body.ends_with('}');
    if terminated && let Some(root) = parses(body) {
        return root.children().next().is_some();
    }
    // `.map(..)` alone does not parse, so a continued chain gets a receiver first.
    let accepted = if terminated {
        is_code_only
    } else {
        is_expression_code
    };
    parses_as_statements(body, accepted)
}

/// A number alone is a label, and notation is not a sentence, so neither restates the code.
fn is_restatement(body: &str) -> bool {
    body.chars().any(char::is_alphabetic) && !is_notation(body)
}

/// Pseudo-code that [`looks_like_code`] spares because it could be prose (`r[p2] = p1`), yet
/// is not a sentence either, so it restates nothing.
fn is_notation(body: &str) -> bool {
    let body = body.trim();
    !looks_like_code(body) && parses_as_statements(body, is_code_only)
}

fn parses_as_statements(body: &str, accepted: fn(SyntaxKind) -> bool) -> bool {
    let lead = if body.starts_with('.') { "_x\n" } else { "" };
    let file = SourceFile::parse(
        &format!("fn _w() {{\n{lead}{body}\n}}"),
        Edition::Edition2024,
    );
    file.errors().is_empty()
        && file
            .syntax_node()
            .descendants()
            .find(|node| node.kind() == SyntaxKind::STMT_LIST)
            .is_some_and(|stmts| stmts.descendants().any(|node| accepted(node.kind())))
}

/// `O(1)` and `O(n^2)` parse as a call to `O`.
fn is_complexity(body: &str) -> bool {
    body.starts_with("O(") && body.ends_with(')')
}

/// Without a final `;` or `}` only nodes that cannot be prose count, since `read/write` is a
/// valid division but `foo(bar)` is not something anyone writes in a sentence; an index is
/// pseudo-code (`r[p3] = r[p1] + r[p2]`) as often as code.
const fn is_expression_code(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::CALL_EXPR
            | SyntaxKind::METHOD_CALL_EXPR
            | SyntaxKind::MACRO_CALL
            | SyntaxKind::TRY_EXPR
            | SyntaxKind::AWAIT_EXPR
            | SyntaxKind::CLOSURE_EXPR
    )
}

const fn is_code_only(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::CALL_EXPR
            | SyntaxKind::METHOD_CALL_EXPR
            | SyntaxKind::MACRO_CALL
            | SyntaxKind::LET_STMT
            | SyntaxKind::BIN_EXPR
            | SyntaxKind::FIELD_EXPR
            | SyntaxKind::INDEX_EXPR
            | SyntaxKind::REF_EXPR
            | SyntaxKind::TRY_EXPR
            | SyntaxKind::AWAIT_EXPR
            | SyntaxKind::RETURN_EXPR
            | SyntaxKind::IF_EXPR
            | SyntaxKind::MATCH_EXPR
            | SyntaxKind::FOR_EXPR
            | SyntaxKind::WHILE_EXPR
            | SyntaxKind::LOOP_EXPR
            | SyntaxKind::CLOSURE_EXPR
            | SyntaxKind::FN
            | SyntaxKind::STRUCT
            | SyntaxKind::ENUM
            | SyntaxKind::IMPL
            | SyntaxKind::USE
    )
}

const STEP_MSG: &str = "this function narrates its steps in numbered comments, which go stale on the first edit; extract each step into a function with a name that says it";

/// Words that label a step in the languages comments are written in. "Pass" is not here: `Pass 1`
/// and `Pass 2` of an algorithm in two phases is not narration, and `Migration 1` is a list of
/// versions, so a label must be one of these, not any word.
const STEP_LABELS: [&str; 9] = [
    "step", "passo", "etapa", "paso", "fase", "phase", "stage", "schritt", "étape",
];

/// The label and number of a `// 1.`, `// 2)`, `// 3:` or `// Passo 4:` comment (a label from [`STEP_LABELS`]), unless it points
/// at a spec or an algorithm (`RFC`, `§`, `step 3 of ..`), where the numbering is not the
/// author's. The label must match along a sequence.
fn step_number(comment: &str) -> Option<(Option<String>, u32)> {
    let text = comment.trim_start_matches('/').trim().to_lowercase();
    if text.contains("rfc") || text.contains('§') {
        return None;
    }
    let (label, numbered) = match text.split_once(char::is_whitespace) {
        Some((word, rest)) if STEP_LABELS.contains(&word) => {
            (Some(word.to_owned()), rest.trim_start())
        }
        _ => (None, text.as_str()),
    };
    let digits: String = numbered.chars().take_while(char::is_ascii_digit).collect();
    let rest = numbered.get(digits.len()..)?;
    let mut after = rest.chars();
    let counts = after
        .next()
        .is_some_and(|mark| matches!(mark, '.' | ')' | ':'))
        && after.next().is_none_or(char::is_whitespace);
    let of_algorithm = rest
        .get(1..)
        .is_some_and(|tail| tail.trim_start().starts_with("of "));
    (counts && !of_algorithm).then(|| digits.parse().ok().map(|number| (label, number)))?
}

/// Whether anything but whitespace and comments sits between the two comments: a plan written
/// as a block of comments is an explanation, steps spread between code narrate it.
fn code_between(first: &SyntaxToken, second: &SyntaxToken) -> bool {
    let mut next = first.next_token();
    while let Some(token) = next {
        if token.text_range().start() >= second.text_range().start() {
            return false;
        }
        if !matches!(token.kind(), SyntaxKind::WHITESPACE | SyntaxKind::COMMENT) {
            return true;
        }
        next = token.next_token();
    }
    false
}

/// A comment token with the label and number it counts as.
type StepComment = (SyntaxToken, Option<String>, u32);

/// Two `//` comments of one function that count on from each other (`1.` then `2.`, or
/// `Passo 1:` then `Passo 2:`) with code between them.
fn step_comments(cx: &mut Findings<'_>, root: &SyntaxNode) {
    let mut by_fn: BTreeMap<usize, Vec<StepComment>> = BTreeMap::new();
    for tok in root
        .descendants_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .filter(|tok| tok.kind() == SyntaxKind::COMMENT && tok.text().starts_with("//"))
    {
        let owner = tok
            .parent_ancestors()
            .find(|node| node.kind() == SyntaxKind::FN)
            .map(|function| usize::from(function.text_range().start()));
        if let (Some(owner), Some((label, number))) = (owner, step_number(tok.text())) {
            by_fn.entry(owner).or_default().push((tok, label, number));
        }
    }
    for steps in by_fn.values() {
        let first = steps.windows(2).find(|pair| {
            matches!(pair, [(one, label, count), (two, other, next)]
                if label == other && *next == count + 1 && code_between(one, two))
        });
        if let Some([(token, _, _), _]) = first {
            cx.at(
                token.text_range().start().into(),
                "step-comment",
                STEP_MSG.into(),
            );
        }
    }
}

/// Whole phrases of an author doubting their own code, in English and Portuguese. A single hedge
/// word in a sentence is prose; these say the code was not checked. `might not` and `in theory`
/// are not here alone: they mostly state a fact about the world, so only `might not work`,
/// `works in theory` and the Portuguese forms that name the code are phrases.
const HEDGE_PHRASES: [&[&str]; 20] = [
    &["hopefully"],
    &["i", "think"],
    &["i", "believe"],
    &["not", "sure"],
    &["seems", "to", "work"],
    &["probably", "works"],
    &["might", "not", "work"],
    &["works", "in", "theory"],
    &["fingers", "crossed"],
    &["should", "work"],
    &["acho", "que"],
    &["não", "sei", "se"],
    &["deve", "funcionar"],
    &["parece", "funcionar"],
    &["talvez", "funcione"],
    &["talvez", "não", "funcione"],
    &["talvez", "dê", "certo"],
    &["espero", "que"],
    &["funciona", "teoricamente"],
    &["teoricamente", "funciona"],
];

/// A phrase that doubts the code only as the end of a comment: `se der certo, grava o cache` is
/// a condition of the logic, `isso resolve, se der certo` is a hope.
const HEDGE_ENDING: [&str; 3] = ["se", "der", "certo"];

/// What can follow `should work` when it states a requirement (`should work with raw bytes`,
/// `should work offline`) and not a hope that the code runs.
const REQUIREMENT_WORDS: [&str; 6] = ["with", "around", "on", "in", "as", "offline"];

/// The same for `deve funcionar` (`deve funcionar com bytes brutos`).
const PT_REQUIREMENT_WORDS: [&str; 7] = ["com", "em", "sem", "como", "no", "na", "offline"];

/// `should work` or `deve funcionar` followed by one of its requirement words is a requirement
/// on the code, not a doubt about it.
fn is_requirement(phrase: &[&str], next: Option<&&str>) -> bool {
    let allowed: &[&str] = match phrase {
        ["should", "work"] => &REQUIREMENT_WORDS,
        ["deve", "funcionar"] => &PT_REQUIREMENT_WORDS,
        _ => return false,
    };
    next.is_some_and(|word| allowed.contains(word))
}

const HEDGE_MSG: &str = "this comment doubts its own code, so it ships unchecked; verify it, then say what is known (or delete the hedge)";

/// `//` comments with a hedge, outside tests: a test comment saying what "should work" states an
/// expectation, not a doubt.
fn hedge_comments(cx: &mut Findings<'_>, root: &SyntaxNode) {
    for tok in root
        .descendants_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .filter(|tok| tok.kind() == SyntaxKind::COMMENT && tok.text().starts_with("//"))
    {
        let in_test = cx.is_test_file() || tok.parent().is_some_and(|parent| cx.in_test(&parent));
        if in_test || super::is_allow(tok.text()) || is_doc(tok.text()) {
            continue;
        }
        let lower = tok.text().to_lowercase().replace('\u{2019}', "'");
        let words: Vec<&str> = lower
            .split(|ch: char| !ch.is_alphanumeric() && ch != '\'')
            .filter(|word| !word.is_empty())
            .collect();
        let hedged = HEDGE_PHRASES.iter().any(|phrase| {
            (0..words.len()).any(|at| {
                words.get(at..at + phrase.len()) == Some(*phrase)
                    && !is_requirement(phrase, words.get(at + phrase.len()))
            })
        }) || words.ends_with(&HEDGE_ENDING);
        if hedged {
            cx.at(
                tok.text_range().start().into(),
                "hedge-comment",
                HEDGE_MSG.into(),
            );
        }
    }
}
