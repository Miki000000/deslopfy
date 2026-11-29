//! Rules about values that leak where they should not: secrets printed by a derived `Debug`, and
//! values spliced into SQL text.

use ra_ap_syntax::ast::{self, AstNode as _, HasName as _};
use ra_ap_syntax::{SyntaxKind, SyntaxNode};

use super::Findings;
use super::attrs;
use super::macros::{self, Body};

const SECRET_RULE: &str = "secret-in-debug";
const SQL_RULE: &str = "sql-format";

/// `snake_case` segments of a field name that say it holds a secret. `key` alone is not one, since
/// map keys and sort keys are everywhere.
const SECRET_SEGMENTS: [&str; 9] = [
    "password",
    "passwd",
    "token",
    "secret",
    "cookie",
    "cookies",
    "apikey",
    "credential",
    "credentials",
];
/// Two-segment names: `api_key`, `private_key`.
const SECRET_PAIRS: [[&str; 2]; 2] = [["api", "key"], ["private", "key"]];
/// A field of these types masks itself in `Debug`.
const MASKING_TYPES: [&str; 3] = ["SecretString", "SecretBox", "Secret"];

const FORMAT_MACROS: [&str; 4] = ["format", "format_args", "write", "writeln"];

pub fn check(cx: &mut Findings<'_>, root: &SyntaxNode, extra_words: &[String], path: &str) {
    secrets_in_debug(cx, root, extra_words);
    sql_in_format(cx, root);
    if !is_example(path) {
        placeholder_literals(cx, root);
    }
}

fn is_example(path: &str) -> bool {
    path.starts_with("examples/") || path.contains("/examples/")
}

fn start(node: &SyntaxNode) -> usize {
    node.text_range().start().into()
}

fn secrets_in_debug(cx: &mut Findings<'_>, root: &SyntaxNode, extra_words: &[String]) {
    let derived = root
        .descendants()
        .filter(|node| matches!(node.kind(), SyntaxKind::STRUCT | SyntaxKind::ENUM))
        .filter(derives_debug);
    for item in derived {
        for field in item.descendants().filter_map(ast::RecordField::cast) {
            let Some(name) = field.name() else { continue };
            let masked = field.ty().is_some_and(|ty| {
                attrs::tokens(ty.syntax())
                    .iter()
                    .any(|tok| MASKING_TYPES.contains(&tok.as_str()))
            });
            if names_secret(name.text(), extra_words) && !masked {
                cx.at(
                    start(name.syntax()),
                    SECRET_RULE,
                    format!(
                        "derived `Debug` prints `{name}` into logs and error reports; implement `Debug` by hand masking it, or hold it in `secrecy::SecretString`"
                    ),
                );
            }
        }
    }
}

fn derives_debug(item: &SyntaxNode) -> bool {
    attrs::attrs_of(item).any(|attr| {
        attrs::path_of(&attr)
            .last()
            .is_some_and(|last| last == "derive")
            && attrs::tokens_of(&attr).iter().any(|tok| tok == "Debug")
    })
}

fn names_secret(field: &str, extra_words: &[String]) -> bool {
    let parts: Vec<&str> = field.split('_').collect();
    parts
        .iter()
        .any(|part| SECRET_SEGMENTS.contains(part) || extra_words.iter().any(|word| word == part))
        || parts
            .windows(2)
            .any(|pair| SECRET_PAIRS.iter().any(|want| pair == want))
}

fn sql_in_format(cx: &mut Findings<'_>, root: &SyntaxNode) {
    for mac in root.descendants().filter_map(ast::MacroCall::cast) {
        let name = mac
            .path()
            .and_then(|path| path.segment())
            .and_then(|segment| segment.name_ref());
        if !name.is_some_and(|name| FORMAT_MACROS.contains(&name.text())) {
            continue;
        }
        let Body::Parsed(expansion) = macros::expand(&mac, None) else {
            continue;
        };
        let Some(items) = expansion
            .root
            .descendants()
            .find_map(ast::ArrayExpr::cast)
            .map(|array| array.exprs().collect::<Vec<_>>())
        else {
            continue;
        };
        let Some((literal, args)) = split_at_format_string(&items) else {
            continue;
        };
        if is_sql(&literal) && interpolates_value(&literal, args) {
            cx.at(
                start(mac.syntax()),
                SQL_RULE,
                "this SQL string interpolates a value, which allows injection; bind values with `?` and `params![..]` or `params_from_iter`".into(),
            );
        }
    }
}

/// The decoded format string and the arguments after it (`write!` has its writer before).
fn split_at_format_string(items: &[ast::Expr]) -> Option<(String, &[ast::Expr])> {
    items.iter().enumerate().find_map(|(index, item)| {
        let ast::Expr::Literal(literal) = item else {
            return None;
        };
        let ast::LiteralKind::String(text) = literal.kind() else {
            return None;
        };
        Some((text.value().ok()?.into_owned(), items.get(index + 1..)?))
    })
}

fn words(text: &str) -> Vec<&str> {
    text.split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
        .filter(|word| !word.is_empty())
        .collect()
}

/// Upper-case keywords in the minimal order of a statement, so prose such as `Select a track`
/// or `Update available` is not SQL.
fn is_sql(text: &str) -> bool {
    let words = words(text);
    let later = |first: &str, second: &str| {
        words
            .iter()
            .position(|word| *word == first)
            .is_some_and(|at| words.iter().skip(at + 1).any(|word| *word == second))
    };
    let adjacent = |first: &str, second: &str| words.windows(2).any(|pair| pair == [first, second]);
    later("SELECT", "FROM")
        || later("UPDATE", "SET")
        || adjacent("INSERT", "INTO")
        || adjacent("DELETE", "FROM")
}

fn is_const_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_')
}

/// A bound `name = expr` argument is judged by its value.
fn argument_value(arg: &ast::Expr) -> (Option<String>, ast::Expr) {
    if let ast::Expr::BinExpr(assign) = arg
        && assign.op_kind() == Some(ast::BinaryOp::Assignment { op: None })
        && let (Some(ast::Expr::PathExpr(key)), Some(value)) = (assign.lhs(), assign.rhs())
    {
        return (Some(key.syntax().text().to_string()), value);
    }
    (None, arg.clone())
}

/// An upper-case `const`: the compiler only allows that case in a `const` or `static`, so it puts text, not data, in SQL.
fn is_sql_text(value: &ast::Expr) -> bool {
    matches!(value, ast::Expr::PathExpr(path)
        if path_name(path).is_some_and(|name| is_const_name(&name)))
}

fn path_name(path: &ast::PathExpr) -> Option<String> {
    path.path()?
        .segment()?
        .name_ref()
        .map(|name| name.text().to_owned())
}

/// Names captured inline (`{name}`, `{name:?}`) in a format string; `{}`/`{0}` capture none.
fn inline_names(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '{' {
            continue;
        }
        if chars.next_if_eq(&'{').is_some() {
            continue;
        }
        let inner: String = chars.by_ref().take_while(|&next| next != '}').collect();
        let name = inner.split(':').next().unwrap_or_default().trim();
        if !name.is_empty() && !name.chars().all(|digit| digit.is_ascii_digit()) {
            names.push(name.to_owned());
        }
    }
    names
}

fn interpolates_value(text: &str, args: &[ast::Expr]) -> bool {
    let values: Vec<(Option<String>, ast::Expr)> = args.iter().map(argument_value).collect();
    let bound = |name: &str| values.iter().any(|(key, _)| key.as_deref() == Some(name));
    values.iter().any(|(_, value)| !is_sql_text(value))
        || inline_names(text)
            .iter()
            .any(|name| !is_const_name(name) && !bound(name))
}

const PLACEHOLDER_RULE: &str = "placeholder-literal";
/// Attribute keys of `#[arg(..)]`/`#[command(..)]` whose value is help text, where a sentence
/// that mentions `example.com` is documentation, not a value the program uses.
const HELP_KEYS: [&str; 4] = ["help", "long_help", "about", "long_about"];
const SEPARATORS: [char; 3] = ['_', '-', ' '];

fn placeholder_literals(cx: &mut Findings<'_>, root: &SyntaxNode) {
    for tok in root
        .descendants_with_tokens()
        .filter_map(ra_ap_syntax::SyntaxElement::into_token)
        .filter(|tok| tok.kind() == SyntaxKind::STRING)
    {
        let offset: usize = tok.text_range().start().into();
        let text = string_value(tok.text());
        if cx.in_test_at(root, offset) || in_help_or_doc_attr(&tok) {
            continue;
        }
        if is_placeholder_text(&text) {
            cx.at(
                offset,
                PLACEHOLDER_RULE,
                format!("`{text}` is placeholder text left in the code, so the program ships a value nobody filled in; read the real value from config or an environment variable, or delete the code that needs it"),
            );
        } else if is_reserved_host_url(&text) {
            cx.at(
                offset,
                PLACEHOLDER_RULE,
                format!("`{text}` points at a reserved example host, so the program talks to a stand-in nobody replaced; read the real URL from config or an environment variable"),
            );
        }
    }
}

/// The text between the quotes of a string or raw string token.
fn string_value(token: &str) -> String {
    let open = token.find('"').map_or(0, |at| at + 1);
    let close = token.rfind('"').unwrap_or(token.len());
    token
        .get(open..close.max(open))
        .unwrap_or_default()
        .to_owned()
}

/// Inside `#[doc = ".."]`, or the help text of a clap `#[arg]`/`#[command]`.
fn in_help_or_doc_attr(tok: &ra_ap_syntax::SyntaxToken) -> bool {
    let Some(attr) = tok.parent_ancestors().find_map(ast::Attr::cast) else {
        return false;
    };
    let path = attrs::path_of(&attr);
    if path == ["doc"] {
        return true;
    }
    if !path
        .last()
        .is_some_and(|last| last == "arg" || last == "command")
    {
        return false;
    }
    let mut before = tok.prev_token();
    while let Some(previous) = &before {
        if previous.kind() == SyntaxKind::WHITESPACE || previous.text() == "=" {
            before = previous.prev_token();
        } else {
            break;
        }
    }
    before.is_some_and(|key| HELP_KEYS.contains(&key.text()))
}

/// Phrases that mean "fill this in" wherever they appear in a string, as whole words. Each is
/// spelled out here because that is what the rule looks for.
const PLACEHOLDER_PHRASES: [&str; 4] = [
    "changeme", // lint-allow(placeholder-literal): the detector must spell the phrases it looks for
    "change-me", // lint-allow(placeholder-literal): the detector must spell the phrases it looks for
    "lorem ipsum", // lint-allow(placeholder-literal): the detector must spell the phrases it looks for
    "replace with your", // lint-allow(placeholder-literal): the detector must spell the phrases it looks for
];
/// Phrases that are a placeholder only as the whole string: inside a sentence they are a
/// question or an instruction to the user ("Do you want to replace this file?").
const WHOLE_STRING_PHRASES: [&str; 2] = [
    "replace me", // lint-allow(placeholder-literal): the detector must spell the phrases it looks for
    "replace this", // lint-allow(placeholder-literal): the detector must spell the phrases it looks for
];
/// Hosts RFC 2606 reserves for documentation.
const RESERVED_HOSTS: [&str; 3] = [
    "example.com", // lint-allow(placeholder-literal): the detector must spell the hosts it looks for
    "example.org", // lint-allow(placeholder-literal): the detector must spell the hosts it looks for
    "example.net", // lint-allow(placeholder-literal): the detector must spell the hosts it looks for
];
const INSERT: &str = "insert";
const ANGLE_INSERT: &str = "<insert";
const ANGLE_YOUR: &str = "<your";
const YOUR: &str = "your";
const HERE_ENDINGS: [&str; 2] = ["_here", "-here"];

/// Whether `phrase` appears in `text` with no letter or digit touching either end.
fn contains_phrase(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase).any(|(at, found)| {
        let before = text.get(..at).and_then(|head| head.chars().next_back());
        let after = text
            .get(at + found.len()..)
            .and_then(|tail| tail.chars().next());
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

fn is_placeholder_text(text: &str) -> bool {
    let lower = text.to_lowercase();
    // Because "Enter your password here" is a sentence for the user, only a single word counts.
    let one_word = |start: &str| {
        lower.split_whitespace().any(|word| {
            word.match_indices(start).any(|(at, found)| {
                word.get(at + found.len()..).is_some_and(|rest| {
                    rest.starts_with(['_', '-'])
                        && HERE_ENDINGS.iter().any(|end| rest.contains(end))
                })
            })
        })
    };
    let angle = |start: &str, ending: &str| {
        lower.match_indices(start).any(|(at, found)| {
            lower.get(at + found.len()..).is_some_and(|rest| {
                rest.starts_with(SEPARATORS)
                    && rest
                        .split('>')
                        .next()
                        .is_some_and(|inside| inside.contains(ending))
            })
        })
    };
    let your_here = one_word(YOUR) || one_word(INSERT);
    let inserted = angle(ANGLE_INSERT, "here");
    let angled = angle(ANGLE_YOUR, "");
    your_here
        || angled
        || inserted
        || WHOLE_STRING_PHRASES.contains(&lower.trim())
        || PLACEHOLDER_PHRASES
            .iter()
            .any(|phrase| contains_phrase(&lower, phrase))
}

/// A string that is nothing but a URL or `host[:port]` on `example.com`, `.org` or `.net`
/// (or a subdomain), which RFC 2606 reserves for documentation.
fn is_reserved_host_url(text: &str) -> bool {
    if text.is_empty() || text.contains(char::is_whitespace) {
        return false;
    }
    let (rest, has_scheme) = text
        .split_once("://")
        .map_or((text, false), |(_, rest)| (rest, true));
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if !has_scheme && (authority != rest || authority.contains('@')) {
        return false;
    }
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host)
        .split(':')
        .next()
        .unwrap_or_default()
        .to_lowercase();
    RESERVED_HOSTS
        .iter()
        .any(|reserved| host == *reserved || host.ends_with(&format!(".{reserved}")))
}
