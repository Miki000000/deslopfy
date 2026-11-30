use std::collections::{BTreeMap, BTreeSet};

use ra_ap_syntax::ast::{self, AstNode as _, HasArgList as _, HasName as _};
use ra_ap_syntax::{SyntaxKind, SyntaxNode, TextSize, WalkEvent};

use super::Findings;
use super::attrs;
use super::flow;
use super::macros::{self, Body};
use super::paths::Uses;
use super::project::{CrateFacts, FileFacts, FileOrigin, FnKey, enclosing_type};
use super::types;

mod tasks;

const RULE: &str = "blocking-in-async";
const PROBE_RULE: &str = "blocking-fs-probe";
/// Directory or file names whose code is test support.
const TEST_PATH_PARTS: [&str; 3] = ["test", "tests", "testing"];
/// Functions that return a `Metadata` (in a `Result`).
const METADATA_FNS: [&str; 2] = ["metadata", "symlink_metadata"];
/// Methods that pass a `Result`'s value through.
const UNWRAPS: [&str; 3] = ["unwrap", "expect", "ok"];
const TRANSITIVE_RULE: &str = "blocking-transitive";
/// How many of the async functions that reach one blocking call the message names.
const REACH_NAMED: usize = 3;
const UNANALYZABLE_RULE: &str = "unanalyzable-macro";
/// No async API shares these names, so the receiver type does not matter.
const ALWAYS_BLOCKING: [&str; 7] = [
    "block_on",
    "blocking_recv",
    "blocking_send",
    "blocking_lock",
    "blocking_read",
    "blocking_write",
    "recv_timeout",
];
/// No future has these methods, so a `.recv()` feeding one is std's blocking `recv`.
const RESULT_ONLY: [&str; 10] = [
    "unwrap",
    "expect",
    "ok",
    "err",
    "is_ok",
    "is_err",
    "unwrap_or",
    "unwrap_or_else",
    "unwrap_or_default",
    "map_err",
];
const STDIN_READS: [&str; 6] = [
    "read_line",
    "read_to_string",
    "read_to_end",
    "read_exact",
    "read",
    "lines",
];
/// Calls whose closure argument runs on a thread made for blocking: the sanctioned place for it.
const RUNS_ELSEWHERE: [&str; 5] = [
    "spawn",
    "spawn_blocking",
    "block_in_place",
    "block",
    "unblock",
];
/// A name with one of these words says its value is a filesystem path.
const PATH_WORDS: [&str; 3] = ["path", "dir", "file"];
/// Constructors and methods whose result is a path.
const PATH_BUILDERS: [&str; 3] = ["join", "as_path", "to_path_buf"];
const PATH_CONSTRUCTORS: [&str; 3] = ["Path::new", "PathBuf::from", "PathBuf::new"];
/// `Path` methods that `Metadata` and `FileType` share: on those they read memory.
const META_READS: [&str; 3] = ["is_file", "is_dir", "is_symlink"];
/// `Path`/`PathBuf` methods that stat or read the filesystem; tokio's versions are awaited.
const FS_PROBES: [&str; 10] = [
    "exists",
    "try_exists",
    "is_file",
    "is_dir",
    "is_symlink",
    "metadata",
    "symlink_metadata",
    "read_dir",
    "read_link",
    "canonicalize",
];
/// `(constructor the chain starts from, blocking methods on the value it builds)`.
const CHAIN_BLOCKERS: [(&[&str], &[&str]); 9] = [
    (
        &["std", "process", "Command", "new"],
        &["output", "status", "wait", "wait_with_output"],
    ),
    (&["std", "io", "stdin"], &STDIN_READS),
    (&["std", "thread", "spawn"], &["join"]),
    (&["std", "thread", "Builder", "new"], &["join"]),
    (
        &["std", "net", "TcpListener", "bind"],
        &["accept", "incoming"],
    ),
    (
        &["std", "net", "UdpSocket", "bind"],
        &["recv_from", "send_to", "recv", "send"],
    ),
    (&["std", "sync", "Barrier", "new"], &["wait"]),
    (&["std", "fs", "OpenOptions", "new"], &["open"]),
    (&["std", "fs", "File", "options"], &["open"]),
];

pub struct Site {
    pub offset: usize,
    pub rule: &'static str,
    pub what: String,
}

impl Site {
    /// Probes and unanalyzable macros are reported where they are, but do not make a function a
    /// blocker for its callers: a probe's receiver may be a value that was already awaited.
    pub fn blocks(&self) -> bool {
        self.rule == RULE
    }
}

/// A call into a function of this crate, resolved later against the crate's call graph. Several
/// keys when the callee's module is unknown (a glob import), of which at most one exists.
pub struct Call {
    pub offset: usize,
    /// The function the async body sits in.
    pub func: String,
    pub keys: Vec<FnKey>,
    pub shown: String,
}

#[derive(Default)]
pub struct Found {
    pub sites: Vec<Site>,
    pub calls: Vec<Call>,
}

enum Finding {
    Site(&'static str, String),
    Call(Vec<FnKey>, String),
}

struct Walk<'w> {
    uses: &'w Uses,
    origin: &'w FileOrigin,
    facts: Option<&'w CrateFacts>,
    anchor: Option<&'w SyntaxNode>,
    map: &'w dyn Fn(usize) -> usize,
}

pub fn check(
    cx: &mut Findings<'_>,
    root: &SyntaxNode,
    uses: &Uses,
    file: &FileFacts<'_>,
    path: &str,
) {
    tasks::check(cx, root, uses);
    let walk = Walk {
        uses,
        origin: &file.origin,
        facts: file.facts,
        anchor: None,
        map: &|offset| offset,
    };
    let mut found = Found::default();
    async_bodies(root, None, &walk, &mut found);
    let startup = startup_zones(root, path);
    let sites: Vec<Site> = found
        .sites
        .into_iter()
        .filter(|site| !cx.in_test_at(root, site.offset))
        .filter(|site| site.rule != RULE || !in_startup(&startup, site.offset))
        .collect();
    for site in sites {
        let msg = site_message(&site);
        cx.at(site.offset, site.rule, msg);
    }
    let Some(facts) = file.facts else {
        return;
    };
    let calls = live_calls(found.calls, root, path, cx.is_test_file());
    report_chains(cx, facts, calls, path);
}

/// Test helpers block on purpose: any directory or file stem named like a test module.
fn in_test_path(path: &str) -> bool {
    path.split('/')
        .map(|part| part.strip_suffix(".rs").unwrap_or(part))
        .any(|part| TEST_PATH_PARTS.contains(&part))
}

/// The calls that count: not in test code, not in a test path, not in an entry point's start-up.
fn live_calls(calls: Vec<Call>, root: &SyntaxNode, path: &str, test_file: bool) -> Vec<Call> {
    if in_test_path(path) {
        return Vec::new();
    }
    let startup = startup_zones(root, path);
    calls
        .into_iter()
        .filter(|call| !in_test_code(root, call.offset, test_file))
        .filter(|call| !in_startup(&startup, call.offset))
        .collect()
}

fn in_test_code(root: &SyntaxNode, offset: usize, test_file: bool) -> bool {
    test_file
        || u32::try_from(offset)
            .ok()
            .and_then(|at| root.token_at_offset(TextSize::from(at)).right_biased())
            .and_then(|tok| tok.parent())
            .is_some_and(|parent| attrs::in_test(&parent))
}

/// The async call sites of a file, for the crate-wide count of who reaches each blocking leaf.
pub fn async_calls(root: &SyntaxNode, uses: &Uses, file: &FileFacts<'_>, path: &str) -> Vec<Call> {
    let walk = Walk {
        uses,
        origin: &file.origin,
        facts: file.facts,
        anchor: None,
        map: &|offset| offset,
    };
    let mut found = Found::default();
    async_bodies(root, None, &walk, &mut found);
    live_calls(found.calls, root, path, file.is_test_file)
}

/// One finding per blocking leaf for the whole crate, at its first call site in crate order
/// (path, then offset); the facts hold every site, so the choice does not depend on lint order.
fn report_chains(cx: &mut Findings<'_>, facts: &CrateFacts, calls: Vec<Call>, path: &str) {
    for call in calls {
        let Some((chain, leaf)) = facts.blocking_chain_of(&call.keys) else {
            continue;
        };
        let Some(reach) = facts.blocking_reach(&leaf) else {
            continue;
        };
        let is_first = reach
            .keys()
            .next()
            .is_some_and(|(first, at)| first == path && *at == call.offset);
        if !is_first {
            continue;
        }
        let shown = &call.shown;
        let extra = reach_note(reach);
        cx.at(
            call.offset,
            TRANSITIVE_RULE,
            format!(
                "`{shown}` blocks: {chain}; that stalls the runtime worker, so fix the blocking call at the end of the chain (make it async or run it through `spawn_blocking`){extra}"
            ),
        );
    }
}

/// How many async functions reach the leaf and the first of them; empty for one call site.
fn reach_note(reach: &BTreeMap<(String, usize), String>) -> String {
    let mut functions: Vec<&str> = Vec::new();
    let mut seen = BTreeSet::new();
    for ((path, _), name) in reach {
        if seen.insert((path, name)) {
            functions.push(name);
        }
    }
    let sites = reach.len();
    let count = functions.len();
    let named = functions
        .iter()
        .take(REACH_NAMED)
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    match (count, sites) {
        (1, 1) => String::new(),
        (1, _) => format!("; reached from 1 async function through {sites} call sites: {named}"),
        _ => {
            let more = count.saturating_sub(REACH_NAMED);
            let rest = if more == 0 {
                String::new()
            } else {
                format!(" (+{more} more)")
            };
            format!("; reached from {count} async functions: {named}{rest}")
        }
    }
}

fn site_message(site: &Site) -> String {
    match site.rule {
        PROBE_RULE => format!(
            "`{}` hits the filesystem inside async code and stalls the runtime worker; use `tokio::fs` or move it into `spawn_blocking`",
            site.what
        ),
        UNANALYZABLE_RULE => format!(
            "`{}` has arms this linter cannot read, so blocking calls inside go unchecked; write the arms as `pattern = future => handler`",
            site.what
        ),
        _ => format!(
            "blocking `{}` inside async code stalls the runtime worker; use the async equivalent (`tokio::fs`, `tokio::time::sleep`, `tokio::process`) or move it into `spawn_blocking`/`std::thread`",
            site.what
        ),
    }
}

/// Calls after which an async `main` is no longer single-threaded startup: other tasks may
/// already be running, so a blocking call from here on stalls them.
const STARTUP_ENDERS: [&str; 6] = [
    "spawn",
    "spawn_local",
    "spawn_blocking",
    "serve",
    "run",
    "bind",
];
/// Macros that wait on futures without a visible `.await`.
const AWAITING_MACROS: [&str; 4] = ["select", "select_biased", "join", "try_join"];
/// Runtimes whose `#[..::main]` attribute makes a function the program's entry point.
const MAIN_RUNTIMES: [&str; 4] = ["tokio", "actix_web", "actix_rt", "async_std"];

/// The part of an async entry point that runs before anything else is alive.
struct Startup {
    range: std::ops::Range<usize>,
    /// Loops that also hold a task-starting call or await (later passes run beside the tasks
    /// of earlier ones) and closures (they may be called after the cutoff).
    repeated: Vec<std::ops::Range<usize>>,
}

/// The byte ranges of an async entry point that run before its first `.await` or call that
/// starts other work. A spawn hidden in a library constructor is not seen.
fn startup_zones(root: &SyntaxNode, path: &str) -> Vec<Startup> {
    root.descendants()
        .filter_map(ast::Fn::cast)
        .filter(|function| function.async_token().is_some() && is_entry_point(function, path))
        .filter_map(|function| {
            let body = function.body()?;
            let range = node_range(body.syntax());
            let cutoff = body
                .syntax()
                .descendants()
                .filter(ends_startup)
                .map(|node| usize::from(node.text_range().start()))
                .min()
                .unwrap_or(range.end);
            let repeated = body
                .syntax()
                .descendants()
                .filter(|node| {
                    let kind = node.kind();
                    let is_loop = [
                        SyntaxKind::LOOP_EXPR,
                        SyntaxKind::WHILE_EXPR,
                        SyntaxKind::FOR_EXPR,
                    ]
                    .contains(&kind);
                    kind == SyntaxKind::CLOSURE_EXPR
                        || is_async(node)
                        || is_loop && node.descendants().any(|inner| ends_startup(&inner))
                })
                .map(|node| node_range(&node))
                .collect();
            Some(Startup {
                range: range.start..cutoff,
                repeated,
            })
        })
        .collect()
}

fn node_range(node: &SyntaxNode) -> std::ops::Range<usize> {
    node.text_range().start().into()..node.text_range().end().into()
}

/// A `#[tokio::main]`-style function, or the top-level `async fn main` of a crate or binary root.
fn is_entry_point(function: &ast::Fn, path: &str) -> bool {
    let attributed = attrs::attrs_of(function.syntax()).any(|attr| {
        let segments = attrs::path_of(&attr);
        matches!(segments.as_slice(), [runtime, last]
            if last == "main" && MAIN_RUNTIMES.contains(&runtime.as_str()))
    });
    let top_level = function
        .syntax()
        .parent()
        .is_some_and(|parent| parent.kind() == SyntaxKind::SOURCE_FILE);
    let named = function.name().is_some_and(|name| name.text() == "main");
    let under_src = path.starts_with("src/") || path.contains("/src/");
    let root_file = !under_src
        || path == "src/main.rs"
        || path.ends_with("/src/main.rs")
        || path.starts_with("src/bin/")
        || path.contains("/src/bin/");
    attributed || named && top_level && root_file
}

fn ends_startup(node: &SyntaxNode) -> bool {
    if node.kind() == SyntaxKind::AWAIT_EXPR {
        return true;
    }
    if let Some(mac) = ast::MacroCall::cast(node.clone()) {
        let waits = mac
            .path()
            .and_then(|path| path.segment()?.name_ref())
            .is_some_and(|name| AWAITING_MACROS.contains(&name.text()));
        return waits || node.text().to_string().contains(".await");
    }
    let name = if let Some(call) = ast::CallExpr::cast(node.clone()) {
        let Some(ast::Expr::PathExpr(callee)) = call.expr() else {
            return false;
        };
        callee.path().and_then(|path| path.segment()?.name_ref())
    } else if let Some(call) = ast::MethodCallExpr::cast(node.clone()) {
        call.name_ref()
    } else {
        return false;
    };
    name.is_some_and(|name| STARTUP_ENDERS.contains(&name.text()))
}

fn in_startup(zones: &[Startup], offset: usize) -> bool {
    zones.iter().any(|zone| {
        zone.range.contains(&offset) && !zone.repeated.iter().any(|span| span.contains(&offset))
    })
}

/// What a sync function body blocks on and which crate functions it calls, for the call graph.
pub fn sync_body(
    body: &SyntaxNode,
    uses: &Uses,
    origin: &FileOrigin,
    facts: Option<&CrateFacts>,
) -> Found {
    let walk = Walk {
        uses,
        origin,
        facts,
        anchor: None,
        map: &|offset| offset,
    };
    let mut found = Found::default();
    visit_body(body, &walk, &mut found);
    found
}

/// `wrapper` is the synthetic `async fn` of a macro expansion: its body is not async code.
fn async_bodies(root: &SyntaxNode, wrapper: Option<&SyntaxNode>, walk: &Walk<'_>, out: &mut Found) {
    for node in root
        .descendants()
        .filter(|node| is_async(node) && Some(node) != wrapper)
    {
        visit_body(&node, walk, out);
    }
    for mac in root.descendants().filter_map(ast::MacroCall::cast) {
        if let Body::Parsed(expansion) = macros::expand(&mac, walk.anchor) {
            let inner = |offset| (walk.map)(expansion.map(offset));
            let nested = Walk {
                anchor: Some(&expansion.anchor),
                map: &inner,
                ..*walk
            };
            let inner_wrapper = expansion
                .root
                .children()
                .find(|node| node.kind() == SyntaxKind::FN);
            async_bodies(&expansion.root, inner_wrapper.as_ref(), &nested, out);
        }
    }
}

fn is_async(node: &SyntaxNode) -> bool {
    matches!(
        node.kind(),
        SyntaxKind::FN | SyntaxKind::BLOCK_EXPR | SyntaxKind::CLOSURE_EXPR
    ) && node
        .children_with_tokens()
        .any(|element| element.kind() == SyntaxKind::ASYNC_KW)
}

/// Name of the function an async body sits in, for the message that lists who reaches a leaf.
fn enclosing_fn_name(body: &SyntaxNode) -> String {
    body.ancestors()
        .find_map(ast::Fn::cast)
        .and_then(|function| function.name())
        .map_or_else(|| "{async block}".to_owned(), |name| name.text().to_owned())
}

/// Nested async bodies and macro-nested async bodies are left to `async_bodies`.
fn visit_body(body: &SyntaxNode, walk: &Walk<'_>, out: &mut Found) {
    let mut events = body.preorder();
    while let Some(event) = events.next() {
        let WalkEvent::Enter(node) = event else {
            continue;
        };
        if node == *body {
            continue;
        }
        if is_async(&node) || node.kind() == SyntaxKind::FN || runs_elsewhere(&node) {
            events.skip_subtree();
            continue;
        }
        if let Some(mac) = ast::MacroCall::cast(node.clone()) {
            visit_macro(&mac, walk, out);
            continue;
        }
        let Some((finding, at)) = classify(&node, walk) else {
            continue;
        };
        let offset = (walk.map)(at);
        match finding {
            Finding::Site(rule, what) => out.sites.push(Site { offset, rule, what }),
            Finding::Call(keys, shown) => out.calls.push(Call {
                offset,
                func: enclosing_fn_name(body),
                keys,
                shown,
            }),
        }
    }
}

fn visit_macro(mac: &ast::MacroCall, walk: &Walk<'_>, out: &mut Found) {
    match macros::expand(mac, walk.anchor) {
        Body::Parsed(expansion) => {
            let inner = |offset| (walk.map)(expansion.map(offset));
            let nested = Walk {
                anchor: Some(&expansion.anchor),
                map: &inner,
                ..*walk
            };
            let body = expansion
                .root
                .children()
                .find(|node| node.kind() == SyntaxKind::FN)
                .and_then(|wrapper| {
                    wrapper
                        .children()
                        .find(|node| node.kind() == SyntaxKind::BLOCK_EXPR)
                });
            if let Some(body) = body {
                visit_body(&body, &nested, out);
            }
        }
        Body::Opaque => {}
        Body::Unanalyzable(name) => out.sites.push(Site {
            offset: (walk.map)(mac.syntax().text_range().start().into()),
            rule: UNANALYZABLE_RULE,
            what: format!("{name}!"),
        }),
    }
}

/// These closures run off the executor, so blocking inside them is the sanctioned pattern.
fn runs_elsewhere(node: &SyntaxNode) -> bool {
    if node.kind() != SyntaxKind::CLOSURE_EXPR {
        return false;
    }
    let Some(call) = node
        .parent()
        .filter(|parent| parent.kind() == SyntaxKind::ARG_LIST)
        .and_then(|args| args.parent())
    else {
        return false;
    };
    let name = ast::CallExpr::cast(call.clone())
        .and_then(|call| call.expr())
        .and_then(|callee| {
            let ast::Expr::PathExpr(path_expr) = callee else {
                return None;
            };
            path_expr.path()?.segment()?.name_ref()
        })
        .or_else(|| ast::MethodCallExpr::cast(call).and_then(|method| method.name_ref()));
    name.is_some_and(|name| RUNS_ELSEWHERE.contains(&name.text()))
}

/// Method findings point at the method name, so in a chain split over lines they land on the
/// line of `.output()` rather than of `Command::new`.
fn classify(node: &SyntaxNode, walk: &Walk<'_>) -> Option<(Finding, usize)> {
    let at = node.text_range().start().into();
    if let Some(call) = ast::CallExpr::cast(node.clone()) {
        let ast::Expr::PathExpr(callee) = call.expr()? else {
            return None;
        };
        let path = callee.path()?;
        if let Some(full) = walk.uses.resolve_at(&path, walk.anchor)
            && blocking_path(&full)
        {
            return Some((Finding::Site(RULE, full.join("::")), at));
        }
        let keys = crate_call_keys(&path, walk);
        return Some((Finding::Call(keys, path.syntax().text().to_string()), at));
    }
    let call = ast::MethodCallExpr::cast(node.clone())?;
    let name_ref = call.name_ref()?;
    let name = name_ref.text().to_owned();
    let name_at = name_ref.syntax().text_range().start().into();
    if method_blocks(&call, &name, walk) {
        return Some((Finding::Site(RULE, format!(".{name}()")), name_at));
    }
    if FS_PROBES.contains(&name.as_str())
        && !awaited(call.syntax())
        && !receiver_awaited(&call)
        && probes_filesystem(&call, &name)
    {
        return Some((Finding::Site(PROBE_RULE, format!(".{name}()")), name_at));
    }
    let receiver = call.receiver()?;
    let owner_at = walk.anchor.unwrap_or_else(|| call.syntax());
    let on_self = matches!(&receiver, ast::Expr::PathExpr(path)
        if path.path().and_then(|full| full.as_single_name_ref()).is_some_and(|ident| ident.text() == "self"));
    let ty = if on_self {
        enclosing_type(owner_at)
    } else {
        walk.facts.and_then(|facts| {
            let scope = types::Scope {
                uses: walk.uses,
                facts,
                anchor: walk.anchor,
            };
            scope.receiver_type(&receiver, call.syntax(), owner_at)
        })
    }?;
    let shown = format!("{}.{name}()", receiver.syntax().text());
    Some((
        Finding::Call(vec![FnKey::Assoc { ty, name }], shown),
        name_at,
    ))
}

/// The crate functions a call may mean; an associated function of a type the crate does not own
/// (`reqwest::Client::new`) is not looked up by its type's bare name.
fn crate_call_keys(path: &ast::Path, walk: &Walk<'_>) -> Vec<FnKey> {
    let mut keys = walk.origin.call_keys(path, walk.uses, walk.anchor);
    let foreign = walk
        .facts
        .is_some_and(|facts| facts.owns(path, walk.uses, walk.anchor) == Some(false));
    if foreign {
        keys.retain(|key| !matches!(key, FnKey::Assoc { .. }));
    }
    keys
}

/// Whether a probe method reads the filesystem: `metadata` also names gRPC and HTTP metadata, and
/// `is_dir` on a `Metadata` or `FileType` value reads memory.
fn probes_filesystem(call: &ast::MethodCallExpr, name: &str) -> bool {
    if call
        .arg_list()
        .is_some_and(|args| args.args().next().is_some())
    {
        return false;
    }
    let Some(receiver) = call.receiver() else {
        return true;
    };
    if name == "metadata" {
        return is_path_like(&receiver, call.syntax());
    }
    if META_READS.contains(&name) {
        return !single_name(&receiver).is_some_and(|binding| {
            declared_with(&binding, call.syntax(), &["Metadata", "FileType"])
                || bound_from_metadata(&binding, call.syntax())
        });
    }
    true
}

/// Whether `name` was bound by `let`, `if let` or a `match` arm from a `metadata(..)` result.
fn bound_from_metadata(name: &str, at: &SyntaxNode) -> bool {
    if flow::init_before(name, at).is_some_and(|init| is_metadata_result(&init)) {
        return true;
    }
    let binds = |pat: Option<ast::Pat>| {
        pat.is_some_and(|pat| {
            pat.syntax()
                .descendants()
                .filter_map(ast::IdentPat::cast)
                .any(|ident| ident.name().is_some_and(|bound| bound.text() == name))
        })
    };
    at.ancestors().any(|node| {
        if let Some(arm) = ast::MatchArm::cast(node.clone()) {
            let scrutinee = arm
                .syntax()
                .ancestors()
                .find_map(ast::MatchExpr::cast)
                .and_then(|matched| matched.expr());
            return binds(arm.pat()) && scrutinee.is_some_and(|expr| is_metadata_result(&expr));
        }
        ast::IfExpr::cast(node)
            .and_then(|branch| branch.condition())
            .is_some_and(|cond| {
                cond.syntax()
                    .descendants()
                    .filter_map(ast::LetExpr::cast)
                    .any(|let_expr| {
                        binds(let_expr.pat())
                            && let_expr
                                .expr()
                                .is_some_and(|expr| is_metadata_result(&expr))
                    })
            })
    })
}

/// `metadata(..)`/`symlink_metadata(..)`, as a call or method, through `.await`, `?` and unwraps.
fn is_metadata_result(expr: &ast::Expr) -> bool {
    let through = |inner: Option<ast::Expr>| inner.is_some_and(|inner| is_metadata_result(&inner));
    if let ast::Expr::AwaitExpr(inner) = expr {
        return through(inner.expr());
    }
    if let ast::Expr::TryExpr(inner) = expr {
        return through(inner.expr());
    }
    if let ast::Expr::ParenExpr(inner) = expr {
        return through(inner.expr());
    }
    if let ast::Expr::CallExpr(call) = expr {
        return matches!(call.expr(), Some(ast::Expr::PathExpr(path))
            if path.path().and_then(|full| full.segment()).and_then(|seg| seg.name_ref())
                .is_some_and(|last| METADATA_FNS.contains(&last.text())));
    }
    let ast::Expr::MethodCallExpr(call) = expr else {
        return false;
    };
    let name = call.name_ref();
    let name = name.as_ref().map_or("", |name| name.text());
    METADATA_FNS.contains(&name) || (UNWRAPS.contains(&name) && through(call.receiver()))
}

fn single_name(expr: &ast::Expr) -> Option<String> {
    let ast::Expr::PathExpr(path) = expr else {
        return None;
    };
    Some(path.path()?.as_single_name_ref()?.text().to_owned())
}

fn is_path_like(expr: &ast::Expr, at: &SyntaxNode) -> bool {
    if let ast::Expr::ParenExpr(inner) = expr {
        return inner.expr().is_some_and(|inner| is_path_like(&inner, at));
    }
    if let ast::Expr::RefExpr(inner) = expr {
        return inner.expr().is_some_and(|inner| is_path_like(&inner, at));
    }
    if let ast::Expr::FieldExpr(field) = expr {
        return field
            .name_ref()
            .is_some_and(|name| names_a_path(name.text()));
    }
    if let Some(name) = single_name(expr) {
        return names_a_path(&name)
            || declared_with(&name, at, &["Path"])
            || flow::init_before(&name, at).is_some_and(|init| builds_a_path(&init));
    }
    builds_a_path(expr)
}

fn names_a_path(name: &str) -> bool {
    name.to_lowercase()
        .split('_')
        .any(|word| PATH_WORDS.contains(&word))
}

fn builds_a_path(expr: &ast::Expr) -> bool {
    if let ast::Expr::MethodCallExpr(call) = expr {
        return call
            .name_ref()
            .is_some_and(|name| PATH_BUILDERS.iter().any(|known| name.text() == *known));
    }
    let ast::Expr::CallExpr(call) = expr else {
        return false;
    };
    call.expr().is_some_and(|callee| {
        let written = callee.syntax().text().to_string();
        PATH_CONSTRUCTORS
            .iter()
            .any(|known| written.ends_with(known))
    })
}

/// Whether the nearest typed `let` or parameter that binds `name` is declared with a type
/// naming one of `words`.
fn declared_with(name: &str, at: &SyntaxNode, words: &[&str]) -> bool {
    flow::declared_type(name, at).is_some_and(|ty| {
        let written = ty.syntax().text().to_string();
        words.iter().any(|word| written.contains(word))
    })
}

fn method_blocks(call: &ast::MethodCallExpr, name: &str, walk: &Walk<'_>) -> bool {
    if ALWAYS_BLOCKING.contains(&name) || (name == "recv" && feeds_result(call)) {
        return true;
    }
    let Some(root) = call
        .receiver()
        .and_then(|receiver| flow::chain_of(receiver.syntax()).root)
        .and_then(|root| root.expr())
        .and_then(|callee| walk.uses.resolve_expr_at(&callee, walk.anchor))
    else {
        return false;
    };
    CHAIN_BLOCKERS
        .iter()
        .any(|(start, methods)| *root == **start && methods.contains(&name))
}

fn blocking_path(full: &[String]) -> bool {
    let segs: Vec<&str> = full.iter().map(String::as_str).collect();
    match segs.as_slice() {
        [.., "block_on"]
        | ["std", "io", "read_to_string"]
        | ["std", "thread", "scope"]
        | ["std", "thread", "JoinHandle", "join"]
        | ["std", "sync", "Barrier", "wait"]
        | ["std", "net", "TcpListener", "accept" | "incoming"]
        | [
            "std",
            "net",
            "UdpSocket",
            "recv_from" | "send_to" | "recv" | "send",
        ] => true,
        [first, middle @ .., _]
            if !matches!(*first, "crate" | "self" | "super") && middle.contains(&"blocking") =>
        {
            true
        }
        ["std", "fs", name] => name.starts_with(|ch: char| ch.is_ascii_lowercase()),
        ["std", "fs", "File", name] => {
            matches!(*name, "open" | "create" | "create_new" | "open_buffered")
        }
        ["std", "thread", name] => {
            matches!(*name, "sleep" | "sleep_ms" | "park" | "park_timeout")
        }
        ["std", "net", "TcpStream", name] => matches!(*name, "connect" | "connect_timeout"),
        ["std", "sync", "Condvar", name] => name.starts_with("wait"),
        _ => false,
    }
}

fn awaited(call: &SyntaxNode) -> bool {
    let mut node = call.clone();
    while let Some(parent) = node
        .parent()
        .filter(|parent| parent.kind() == SyntaxKind::PAREN_EXPR)
    {
        node = parent;
    }
    node.parent()
        .is_some_and(|parent| parent.kind() == SyntaxKind::AWAIT_EXPR)
}

/// A probe on a value that came out of an `.await` (a tokio `Metadata`, `FileType`) reads
/// memory, not the filesystem: either the chain itself awaited, or the probe runs in a closure
/// handed to a method of an awaited chain.
fn receiver_awaited(call: &ast::MethodCallExpr) -> bool {
    let chain_awaits = |receiver: Option<ast::Expr>| {
        receiver.is_some_and(|receiver| flow::chain_of(receiver.syntax()).awaited)
    };
    chain_awaits(call.receiver())
        || call
            .syntax()
            .ancestors()
            .filter(|node| node.kind() == SyntaxKind::CLOSURE_EXPR)
            .filter_map(|closure| closure.parent()?.parent())
            .filter_map(ast::MethodCallExpr::cast)
            .any(|owner| chain_awaits(owner.receiver()))
}

fn feeds_result(call: &ast::MethodCallExpr) -> bool {
    let mut node = call.syntax().clone();
    while let Some(parent) = node
        .parent()
        .filter(|parent| parent.kind() == SyntaxKind::PAREN_EXPR)
    {
        node = parent;
    }
    let Some(parent) = node.parent() else {
        return false;
    };
    if parent.kind() == SyntaxKind::TRY_EXPR {
        return true;
    }
    if let Some(method) = ast::MethodCallExpr::cast(parent.clone()) {
        let is_receiver = method
            .receiver()
            .is_some_and(|receiver| *receiver.syntax() == node);
        return is_receiver
            && method
                .name_ref()
                .is_some_and(|name| RESULT_ONLY.contains(&name.text()));
    }
    matched_patterns(parent).iter().any(|pat| {
        let ast::Pat::TupleStructPat(tuple) = pat else {
            return false;
        };
        tuple
            .path()
            .and_then(|path| path.as_single_name_ref())
            .is_some_and(|name| matches!(name.text(), "Ok" | "Err"))
    })
}

fn matched_patterns(parent: SyntaxNode) -> Vec<ast::Pat> {
    ast::LetExpr::cast(parent.clone())
        .and_then(|binding| binding.pat())
        .or_else(|| ast::LetStmt::cast(parent.clone()).and_then(|binding| binding.pat()))
        .into_iter()
        .chain(
            ast::MatchExpr::cast(parent)
                .and_then(|scrutinee| scrutinee.match_arm_list())
                .into_iter()
                .flat_map(|arms| arms.arms())
                .filter_map(|arm| arm.pat()),
        )
        .collect()
}
