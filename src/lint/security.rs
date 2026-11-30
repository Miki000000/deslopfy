//! Rules about values that leak where they should not: secrets printed by a derived `Debug` or
//! written into the source, values spliced into SQL text, and values spliced into a shell command.

use ra_ap_syntax::ast::{self, AstNode as _, HasArgList as _, HasName as _};
use ra_ap_syntax::{SyntaxKind, SyntaxNode};

use super::Findings;
use super::attrs;
use super::flow;
use super::macros::{self, Body};
use super::paths::segments;
use crate::check::SourceFile;

const SECRET_RULE: &str = "secret-in-debug";
const SQL_RULE: &str = "sql-format";
const SHELL_RULE: &str = "shell-format";
const HARDCODED_RULE: &str = "hardcoded-secret";

/// `snake_case` segments of a field name that say it holds a secret. `key` alone is not one, since
/// map keys and sort keys are everywhere; `token` is judged apart, by [`names_secret`].
const SECRET_SEGMENTS: [&str; 8] = [
    "password",
    "passwd",
    "secret",
    "cookie",
    "cookies",
    "apikey",
    "credential",
    "credentials",
];
/// Two-segment names: `api_key`, `private_key`.
const SECRET_PAIRS: [[&str; 2]; 2] = [["api", "key"], ["private", "key"]];
/// A `token` is a secret only with one of these, or when the field holds text or bytes: parsers
/// and cancellation handles have tokens too.
const TOKEN_QUALIFIERS: [&str; 7] = [
    "auth", "access", "api", "refresh", "session", "bearer", "csrf",
];
/// A field of these types masks itself in `Debug`.
const MASKING_TYPES: [&str; 3] = ["SecretString", "SecretBox", "Secret"];
/// Types too small to hold a credential: flags, counts, times.
const NON_CREDENTIAL_TYPES: [&str; 18] = [
    "bool",
    "u8",
    "u16",
    "u32",
    "u64",
    "u128",
    "usize",
    "i8",
    "i16",
    "i32",
    "i64",
    "i128",
    "isize",
    "f32",
    "f64",
    "Duration",
    "Instant",
    "SystemTime",
];
/// Words of a type path that do not change what the type holds.
const TYPE_WRAPPERS: [&str; 4] = ["Option", "std", "core", "time"];
/// Types of `syn` punctuation, whose `token` is a source position, not a credential.
const SYN_TOKEN_TYPES: [&str; 3] = ["Brace", "Bracket", "Paren"];
/// Types that hold text or bytes.
const STRINGY_TYPES: [&str; 5] = ["String", "str", "Vec", "Bytes", "BytesMut"];

const FORMAT_MACROS: [&str; 4] = ["format", "format_args", "write", "writeln"];
/// The `sqlx` marker that says the SQL is safe; always trusted.
const ASSERT_SQL_SAFE: &str = "AssertSqlSafe";
/// Functions that escape an identifier, so the value they return is not injectable.
const ESCAPERS: [&str; 2] = ["quote_ident", "quote_identifier"];
const FRAGMENT_KEYWORDS: [&str; 4] = ["WHERE", "AND", "OR", "SET"];
const COMPARISONS: [&str; 4] = ["=", "<>", "!=", "LIKE"];
const SHELLS: [&str; 5] = ["sh", "bash", "zsh", "cmd", "powershell"];
const SHELL_FLAGS: [&str; 4] = ["-c", "/C", "/c", "-Command"];
const STRING_CONVERSIONS: [&str; 3] = ["to_string", "into", "to_owned"];
const LABEL_WORDS: [&str; 11] = [
    "name", "env", "var", "url", "path", "header", "prompt", "label", "group", "field", "param",
];
/// Last words of a name that points at a file: it holds a location, not the secret.
const LOCATION_WORDS: [&str; 3] = ["file", "path", "dir"];
const PATH_TYPES: [&str; 2] = ["Path", "PathBuf"];
const ENV_PROGRAM: &str = "env";

pub fn check(cx: &mut Findings<'_>, file: &SourceFile<'_>) {
    let root = file.tree();
    let options = file.options();
    secrets_in_debug(cx, root, &options.extra_field_words);
    sql_in_format(cx, root, &options.trusted_sql_wrappers);
    shell_in_format(cx, root);
    hardcoded_secrets(cx, root, &options.extra_field_words);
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
            if field_leaks(name.text(), field.syntax(), field.ty(), extra_words) {
                cx.at(
                    start(name.syntax()),
                    SECRET_RULE,
                    format!(
                        "derived `Debug` prints `{name}` into logs and error reports; implement `Debug` by hand masking it, or hold it in `secrecy::SecretString`"
                    ),
                );
            }
        }
        if let Some(name) = secret_tuple_struct(&item, extra_words) {
            cx.at(
                start(name.syntax()),
                SECRET_RULE,
                format!(
                    "derived `Debug` prints the value inside `{name}` into logs and error reports; implement `Debug` by hand masking it, or hold it in `secrecy::SecretString`"
                ),
            );
        }
    }
}

fn field_leaks(
    name: &str,
    field: &SyntaxNode,
    ty: Option<ast::Type>,
    extra_words: &[String],
) -> bool {
    let tokens = ty.map(|ty| attrs::tokens(ty.syntax())).unwrap_or_default();
    let masked = tokens
        .iter()
        .any(|tok| MASKING_TYPES.contains(&tok.as_str()));
    !masked
        && !is_syn_token(&tokens)
        && !names_a_location(name, &tokens)
        && !cannot_hold_credential(&tokens)
        && !hidden_from_debug(field)
        && names_secret(name, Holds::of(&tokens), extra_words)
}

/// A one-field tuple struct whose own name says secret: `struct ApiKey(String)`.
fn secret_tuple_struct(item: &SyntaxNode, extra_words: &[String]) -> Option<ast::Name> {
    let strukt = ast::Struct::cast(item.clone())?;
    let Some(ast::FieldList::TupleFieldList(list)) = strukt.field_list() else {
        return None;
    };
    let mut fields = list.fields();
    let field = fields.next()?;
    if fields.next().is_some() || hidden_from_debug(field.syntax()) {
        return None;
    }
    let name = strukt.name()?;
    let tokens = attrs::tokens(field.ty()?.syntax());
    let masked = tokens
        .iter()
        .any(|tok| MASKING_TYPES.contains(&tok.as_str()));
    (is_stringy(&tokens)
        && !masked
        && names_secret(&snake_case(name.text()), Holds::Text, extra_words))
    .then_some(name)
}

fn snake_case(camel: &str) -> String {
    let mut out = String::new();
    for (index, ch) in camel.chars().enumerate() {
        if ch.is_uppercase() && index > 0 {
            out.push('_');
        }
        out.extend(ch.to_lowercase());
    }
    out
}

fn is_ident(tok: &str) -> bool {
    tok.chars()
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_')
}

fn is_stringy(ty: &[String]) -> bool {
    ty.iter()
        .any(|tok| tok == "[" || STRINGY_TYPES.contains(&tok.as_str()))
}

fn is_syn_token(ty: &[String]) -> bool {
    ty.iter().any(|tok| SYN_TOKEN_TYPES.contains(&tok.as_str()))
        || ty
            .windows(2)
            .any(|pair| matches!(pair, [head, next] if (head == "Token" && next == "!") || (head == "token" && next == "::")))
}

fn cannot_hold_credential(ty: &[String]) -> bool {
    if ty.iter().any(|tok| tok == "[") {
        return false;
    }
    let idents: Vec<&str> = ty
        .iter()
        .map(String::as_str)
        .filter(|tok| is_ident(tok))
        .collect();
    idents
        .iter()
        .any(|word| NON_CREDENTIAL_TYPES.contains(word))
        && idents
            .iter()
            .all(|word| NON_CREDENTIAL_TYPES.contains(word) || TYPE_WRAPPERS.contains(word))
}

/// `#[debug(skip)]` or `#[debug("..")]` (`derive_more`), `#[derivative(Debug = "ignore")]`,
/// `#[educe(Debug(ignore))]`.
fn hidden_from_debug(field: &SyntaxNode) -> bool {
    attrs::attrs_of(field).any(|attr| {
        let tokens = attrs::tokens_of(&attr);
        match attrs::path_of(&attr).last().map(String::as_str) {
            Some("debug") => tokens
                .iter()
                .any(|tok| tok == "skip" || tok.starts_with('"')),
            Some("derivative" | "educe") => tokens
                .iter()
                .any(|tok| tok == "ignore" || tok == "\"ignore\""),
            _ => false,
        }
    })
}

fn derives_debug(item: &SyntaxNode) -> bool {
    attrs::attrs_of(item).any(|attr| {
        attrs::path_of(&attr)
            .last()
            .is_some_and(|last| last == "derive")
            && attrs::tokens_of(&attr).iter().any(|tok| tok == "Debug")
    })
}

/// Whether a name says secret. `holds` says whether the value is text or bytes, which settles a
/// bare `token`.
fn names_secret(field: &str, holds: Holds, extra_words: &[String]) -> bool {
    let parts: Vec<&str> = field.split('_').collect();
    let token = (field == "token" || field.ends_with("_token"))
        && (holds == Holds::Text || parts.iter().any(|part| TOKEN_QUALIFIERS.contains(part)));
    token
        || parts.iter().any(|part| {
            SECRET_SEGMENTS.contains(part) || extra_words.iter().any(|word| word == part)
        })
        || parts
            .windows(2)
            .any(|pair| SECRET_PAIRS.iter().any(|want| pair == want))
}

fn sql_in_format(cx: &mut Findings<'_>, root: &SyntaxNode, trusted: &[String]) {
    for mac in root.descendants().filter_map(ast::MacroCall::cast) {
        let Some((literal, args)) = format_parts(&mac) else {
            continue;
        };
        if (is_sql(&literal) || is_sql_fragment(&literal))
            && interpolates_value(
                &literal,
                &args,
                &|value| {
                    is_sql_text(value)
                        || is_own_text(value, root)
                        || is_escaped(value, trusted)
                        || matches!(value, ast::Expr::PathExpr(path)
                            if path_name(path).is_some_and(|name| escaped_local(&name, mac.syntax(), trusted)))
                },
                &|name| escaped_local(name, mac.syntax(), trusted),
            )
            && !in_trusted_wrapper(&mac, trusted)
            && !only_trusted_uses(&mac, trusted)
            && !cx.in_test(mac.syntax())
        {
            cx.at(
                start(mac.syntax()),
                SQL_RULE,
                "this SQL string interpolates a value, which allows injection; bind values with `?` and `params![..]` or `params_from_iter`".into(),
            );
        }
    }
}

/// A call to an identifier escaper (`quote_ident(t)`, `escape_*`) or to a configured wrapper.
fn is_escaped(value: &ast::Expr, trusted: &[String]) -> bool {
    let name = if let ast::Expr::CallExpr(call) = value {
        if let Some(ast::Expr::PathExpr(path)) = call.expr() {
            path_name(&path)
        } else {
            None
        }
    } else if let ast::Expr::MethodCallExpr(call) = value {
        call.name_ref().map(|name| name.text().to_owned())
    } else {
        None
    };
    name.is_some_and(|name| {
        ESCAPERS.contains(&name.as_str()) || name.starts_with("escape_") || trusted.contains(&name)
    })
}

/// A local whose `let` initializer is an escaper call, or maps its items through one.
fn escaped_local(name: &str, at: &SyntaxNode, trusted: &[String]) -> bool {
    flow::init_before(name, at).is_some_and(|init| {
        is_escaped(&init, trusted)
            || init
                .syntax()
                .descendants()
                .filter_map(ast::MethodCallExpr::cast)
                .filter(|call| call.name_ref().is_some_and(|method| method.text() == "map"))
                .filter_map(|call| call.arg_list())
                .flat_map(|args| args.syntax().descendants())
                .filter_map(ast::Expr::cast)
                .any(|inner| is_escaped(&inner, trusted))
    })
}

fn macro_name(mac: &ast::MacroCall) -> Option<String> {
    Some(mac.path()?.segment()?.name_ref()?.text().to_owned())
}

/// The format string and arguments of a `format!`-like call.
fn format_parts(mac: &ast::MacroCall) -> Option<(String, Vec<ast::Expr>)> {
    if !FORMAT_MACROS.contains(&macro_name(mac)?.as_str()) {
        return None;
    }
    let Body::Parsed(expansion) = macros::expand(mac, None) else {
        return None;
    };
    let items: Vec<ast::Expr> = expansion
        .root
        .descendants()
        .find_map(ast::ArrayExpr::cast)?
        .exprs()
        .collect();
    let (literal, args) = split_at_format_string(&items)?;
    Some((literal, args.to_vec()))
}

/// `AssertSqlSafe(format!(..))`: the call marks its argument as safe on purpose.
fn in_trusted_wrapper(mac: &ast::MacroCall, trusted: &[String]) -> bool {
    mac.syntax()
        .parent()
        .is_some_and(|expr| argument_of_trusted(&expr, trusted))
}

/// `let sql = format!(..)` whose every later use is an argument of a trusted wrapper.
fn only_trusted_uses(mac: &ast::MacroCall, trusted: &[String]) -> bool {
    let Some((ident, _)) = mac
        .syntax()
        .parent()
        .and_then(|p| p.parent())
        .and_then(|n| named_value(&n))
    else {
        return false;
    };
    let name = ident.text().to_string();
    let Some(scope) = mac
        .syntax()
        .ancestors()
        .find(|n| n.kind() == SyntaxKind::FN)
    else {
        return false;
    };
    let after = mac.syntax().text_range().end();
    let uses: Vec<SyntaxNode> = scope
        .descendants()
        .filter(|node| node.text_range().start() >= after)
        .filter_map(ast::PathExpr::cast)
        .filter(|path| path_name(path).as_deref() == Some(name.as_str()))
        .map(|path| path.syntax().clone())
        .collect();
    !uses.is_empty() && uses.iter().all(|node| argument_of_trusted(node, trusted))
}

/// A call to a function of this file that only builds text, with arguments that are literals or
/// constants, or a macro call that gets only literals: `columns()`, `shown("c")`.
fn is_own_text(value: &ast::Expr, root: &SyntaxNode) -> bool {
    if let ast::Expr::MacroExpr(mac) = value {
        return mac
            .macro_call()
            .and_then(|call| call.token_tree())
            .is_some_and(|tree| {
                tree.syntax()
                    .descendants_with_tokens()
                    .filter_map(ra_ap_syntax::NodeOrToken::into_token)
                    .all(|tok| tok.kind() != SyntaxKind::IDENT)
            });
    }
    let ast::Expr::CallExpr(call) = value else {
        return false;
    };
    let (Some(ast::Expr::PathExpr(callee)), Some(list)) = (call.expr(), call.arg_list()) else {
        return false;
    };
    let Some(name) = path_name(&callee) else {
        return false;
    };
    list.args().all(|arg| is_constant(&arg))
        && root
            .descendants()
            .filter_map(ast::Fn::cast)
            .filter(|func| func.name().is_some_and(|n| n.text() == name))
            .any(|func| func.body().is_some_and(|body| builds_text(body.syntax())))
}

fn is_string_from(call: &ast::CallExpr) -> bool {
    let Some(ast::Expr::PathExpr(callee)) = call.expr() else {
        return false;
    };
    callee.path().and_then(|path| segments(&path)).is_some_and(
        |segs| matches!(segs.as_slice(), [.., ty, from] if ty == "String" && from == "from"),
    )
}

/// A body with no call that could fetch data: only text macros, conversions and `String::from`.
fn builds_text(body: &SyntaxNode) -> bool {
    body.descendants().all(|node| {
        if let Some(call) = ast::MethodCallExpr::cast(node.clone()) {
            return call
                .name_ref()
                .is_some_and(|name| STRING_CONVERSIONS.contains(&name.text()));
        }
        if let Some(call) = ast::CallExpr::cast(node.clone()) {
            return is_string_from(&call);
        }
        if let Some(mac) = ast::MacroCall::cast(node.clone()) {
            return macro_name(&mac).is_some_and(|name| FORMAT_MACROS.contains(&name.as_str()));
        }
        node.kind() != SyntaxKind::FIELD_EXPR
    })
}

fn argument_of_trusted(expr: &SyntaxNode, trusted: &[String]) -> bool {
    let mut up = expr.ancestors().skip(1);
    let in_args = up
        .next()
        .is_some_and(|node| node.kind() == SyntaxKind::ARG_LIST);
    let callee = up
        .next()
        .and_then(ast::CallExpr::cast)
        .and_then(|call| call.expr());
    let name = match callee {
        Some(ast::Expr::PathExpr(path)) => path
            .path()
            .and_then(|path| segments(&path))
            .and_then(|segs| segs.last().cloned()),
        _ => None,
    };
    in_args && name.is_some_and(|name| name == ASSERT_SQL_SAFE || trusted.contains(&name))
}

/// A clause built in pieces: `AND name = '{}'` has no full statement but is as injectable.
fn is_sql_fragment(text: &str) -> bool {
    COMPARISONS
        .iter()
        .flat_map(|op| text.match_indices(op))
        .any(|(at, op)| {
            let before = text.get(..at).unwrap_or_default();
            let after = text.get(at + op.len()..).unwrap_or_default();
            words(before)
                .iter()
                .any(|word| FRAGMENT_KEYWORDS.contains(word))
                && quoted_placeholder(after.trim_start())
        })
}

fn quoted_placeholder(text: &str) -> bool {
    text.strip_prefix("'{")
        .filter(|rest| !rest.starts_with('{'))
        .and_then(|rest| rest.split_once('}'))
        .is_some_and(|(_, after)| after.starts_with('\''))
}

fn shell_in_format(cx: &mut Findings<'_>, root: &SyntaxNode) {
    for mac in root.descendants().filter_map(ast::MacroCall::cast) {
        if macro_name(&mac).as_deref() != Some("format") {
            continue;
        }
        let Some((literal, args)) = format_parts(&mac) else {
            continue;
        };
        if interpolates_value(&literal, &args, &is_constant, &|_| false)
            && runs_shell(&mac).is_some()
        {
            cx.at(
                start(mac.syntax()),
                SHELL_RULE,
                "this shell command line interpolates a value, which becomes shell syntax (command injection); run the program directly with separate `.arg(value)` calls".into(),
            );
        }
    }
}

/// A literal or a `SCREAMING_CASE` path: nothing a caller can choose.
fn is_constant(value: &ast::Expr) -> bool {
    matches!(value, ast::Expr::Literal(_)) || is_sql_text(value)
}

/// The `.arg(..)` call the `format!` is passed to, directly or through `let cmd = format!(..)`.
fn arg_call(mac: &ast::MacroCall) -> Option<ast::MethodCallExpr> {
    let is_arg = |call: &ast::MethodCallExpr| {
        call.name_ref()
            .is_some_and(|name| ["arg", "args"].contains(&name.text()))
    };
    if let Some(call) = mac
        .syntax()
        .ancestors()
        .find_map(ast::MethodCallExpr::cast)
        .filter(is_arg)
    {
        return Some(call);
    }
    let (ident, _) = named_value(&mac.syntax().parent()?.parent()?)?;
    let name = ident.text().to_string();
    let fn_node = mac
        .syntax()
        .ancestors()
        .find(|n| n.kind() == SyntaxKind::FN)?;
    let after = mac.syntax().text_range().end();
    fn_node
        .descendants()
        .filter_map(ast::MethodCallExpr::cast)
        .filter(|call| call.syntax().text_range().start() >= after)
        .filter(is_arg)
        .find(|call| {
            call.arg_list().is_some_and(|list| {
                list.syntax().descendants().any(|node| {
                    ast::PathExpr::cast(node).is_some_and(|path| {
                        path_name(&path).as_deref() == Some(name.as_str())
                            && flow::let_init(&path)
                                .is_some_and(|init| init.syntax().text_range().end() == after)
                    })
                })
            })
        })
}

/// The literal given to the `.arg(..)` right after `Command::new(..)`.
fn first_arg(root: &ast::CallExpr) -> Option<String> {
    let call = ast::MethodCallExpr::cast(root.syntax().parent()?)?;
    string_value(&call.arg_list()?.args().next()?)
}

/// Whether the `format!` is an argument of a `Command::new(<shell>)` that gets a `-c` flag.
fn runs_shell(mac: &ast::MacroCall) -> Option<()> {
    let call = arg_call(mac)?;
    let root = flow::chain_of(call.syntax()).root?;
    let ast::Expr::PathExpr(callee) = root.expr()? else {
        return None;
    };
    let segs = segments(&callee.path()?)?;
    if !matches!(segs.as_slice(), [.., ty, new] if ty == "Command" && new == "new") {
        return None;
    }
    let program = string_value(&root.arg_list()?.args().next()?)?;
    let program = program.rsplit('/').next().unwrap_or_default();
    let scope = call
        .syntax()
        .ancestors()
        .find(|node| node.kind() == SyntaxKind::FN)
        .unwrap_or_else(|| call.syntax().clone());
    let texts: Vec<String> = scope
        .descendants()
        .filter_map(ast::Literal::cast)
        .filter_map(|literal| literal_text(&literal))
        .collect();
    let shell_named = SHELLS.contains(&program)
        || (program == ENV_PROGRAM
            && first_arg(&root).is_some_and(|arg| SHELLS.contains(&arg.as_str())));
    (shell_named
        && texts
            .iter()
            .any(|text| SHELL_FLAGS.contains(&text.as_str())))
    .then_some(())
}

fn literal_text(literal: &ast::Literal) -> Option<String> {
    let ast::LiteralKind::String(text) = literal.kind() else {
        return None;
    };
    Some(text.value().ok()?.into_owned())
}

fn string_value(expr: &ast::Expr) -> Option<String> {
    let ast::Expr::Literal(literal) = expr else {
        return None;
    };
    literal_text(literal)
}

fn hardcoded_secrets(cx: &mut Findings<'_>, root: &SyntaxNode, extra_words: &[String]) {
    for node in root.descendants() {
        let Some((ident, value)) = named_value(&node) else {
            continue;
        };
        let name = ident.text().to_string();
        if names_secret(&name.to_ascii_lowercase(), Holds::Other, extra_words)
            && !names_a_label(&name.to_ascii_lowercase())
            && secret_literal(&value)
                .is_some_and(|text| looks_like_value(&text) && !names_itself(&text, &name))
            && !cx.in_test(&node)
        {
            cx.at(
                start(&ident),
                HARDCODED_RULE,
                format!(
                    "`{name}` is given a literal secret, which ships in the binary and stays in the repository's history; read it from the environment or a secret store"
                ),
            );
        }
    }
}

/// The name of a `const`, `static`, `let` or struct-literal field and what it is given.
fn named_value(node: &SyntaxNode) -> Option<(SyntaxNode, ast::Expr)> {
    if let Some(item) = ast::Const::cast(node.clone()) {
        return Some((item.name()?.syntax().clone(), item.body()?));
    }
    if let Some(item) = ast::Static::cast(node.clone()) {
        return Some((item.name()?.syntax().clone(), item.body()?));
    }
    if let Some(stmt) = ast::LetStmt::cast(node.clone()) {
        let ast::Pat::IdentPat(pat) = stmt.pat()? else {
            return None;
        };
        return Some((pat.name()?.syntax().clone(), stmt.initializer()?));
    }
    let field = ast::RecordExprField::cast(node.clone())?;
    Some((field.field_name()?.syntax().clone(), field.expr()?))
}

/// The literal behind `"x"`, `"x".to_string()`, `"x".into()` and `String::from("x")`.
fn secret_literal(expr: &ast::Expr) -> Option<String> {
    if let ast::Expr::Literal(literal) = expr {
        return literal_text(literal);
    }
    if let ast::Expr::MethodCallExpr(call) = expr {
        if !STRING_CONVERSIONS.contains(&call.name_ref()?.text()) {
            return None;
        }
        return secret_literal(&call.receiver()?);
    }
    let ast::Expr::CallExpr(call) = expr else {
        return None;
    };
    let ast::Expr::PathExpr(callee) = call.expr()? else {
        return None;
    };
    let segs = segments(&callee.path()?)?;
    if !matches!(segs.as_slice(), [.., ty, from] if ty == "String" && from == "from") {
        return None;
    }
    secret_literal(&call.arg_list()?.args().next()?)
}

/// Not an environment variable's name, a placeholder or a sentence.
fn looks_like_value(text: &str) -> bool {
    !text.is_empty()
        && !is_const_name(text)
        && !text.contains(|ch: char| ch.is_whitespace() || ch == '{' || ch == '<')
}

/// An identifier, a key path or the name repeated: what the name refers to, not a credential.
fn names_itself(text: &str, name: &str) -> bool {
    let squash = |word: &str| {
        word.chars()
            .filter(|ch| !matches!(ch, '_' | '-'))
            .collect::<String>()
            .to_ascii_lowercase()
    };
    let one_word = text.chars().all(|ch| ch.is_ascii_lowercase());
    let key_path = text.contains(['.', '/'])
        && text.chars().all(|ch| {
            ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '.' | '/' | '_' | '-')
        });
    one_word || key_path || squash(text) == squash(name)
}

/// A `PathBuf` field, or a name ending in `_file`, `_path` or `_dir`.
fn names_a_location(name: &str, ty: &[String]) -> bool {
    ty.iter().any(|tok| PATH_TYPES.contains(&tok.as_str()))
        || name
            .rsplit('_')
            .next()
            .is_some_and(|last| LOCATION_WORDS.contains(&last))
}

/// A last word that makes the name label something about a secret, not hold one: `cookie_name`.
fn names_a_label(name: &str) -> bool {
    name.rsplit('_')
        .next()
        .is_some_and(|last| LABEL_WORDS.contains(&last))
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

/// Keywords in the minimal order of a statement. Upper case is SQL by convention; in any other
/// case prose reads the same (`select a track from {source}`), so the text must also hold
/// something only a statement has: a clause such as `where`, a `*` or an `=`.
fn is_sql(text: &str) -> bool {
    let words = words(text);
    let lower: Vec<String> = words.iter().map(|word| word.to_ascii_lowercase()).collect();
    let statement = |same: &dyn Fn(&str, &str) -> bool| {
        let later = |first: &str, second: &str| {
            words
                .iter()
                .position(|word| same(word, first))
                .is_some_and(|at| words.iter().skip(at + 1).any(|word| same(word, second)))
        };
        let adjacent = |first: &str, second: &str| {
            words
                .windows(2)
                .any(|pair| matches!(pair, [one, two] if same(one, first) && same(two, second)))
        };
        later("SELECT", "FROM")
            || later("UPDATE", "SET")
            || adjacent("INSERT", "INTO")
            || adjacent("DELETE", "FROM")
    };
    if statement(&|word, keyword| word == keyword) {
        return true;
    }
    let clause = lower
        .iter()
        .any(|word| SQL_CLAUSES.contains(&word.as_str()));
    let operator = text.contains('*') || text.contains('=');
    (clause || operator) && statement(&|word, keyword| word.eq_ignore_ascii_case(keyword))
}

/// Words that only a statement has, which confirm keywords not written in upper case.
const SQL_CLAUSES: [&str; 8] = [
    "where",
    "values",
    "join",
    "limit",
    "order",
    "group",
    "returning",
    "having",
];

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

fn interpolates_value(
    text: &str,
    args: &[ast::Expr],
    harmless: &dyn Fn(&ast::Expr) -> bool,
    harmless_name: &dyn Fn(&str) -> bool,
) -> bool {
    let values: Vec<(Option<String>, ast::Expr)> = args.iter().map(argument_value).collect();
    let bound = |name: &str| values.iter().any(|(key, _)| key.as_deref() == Some(name));
    values.iter().any(|(_, value)| !harmless(value))
        || inline_names(text)
            .iter()
            .any(|name| !is_const_name(name) && !bound(name) && !harmless_name(name))
}

/// What a value can hold, which settles whether a bare `token` is a credential.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
    Text,
    Other,
}

impl Holds {
    fn of(ty: &[String]) -> Self {
        if is_stringy(ty) {
            Self::Text
        } else {
            Self::Other
        }
    }
}
