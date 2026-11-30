//! Rules about tests that cannot fail: early returns, tautologies, fallbacks that hide the
//! failure, assertions nobody waits for, and test code leaking into production.

use ra_ap_syntax::ast::{self, AstNode as _, HasArgList as _, HasLoopBody as _, HasName as _};
use ra_ap_syntax::{Direction, SyntaxKind, SyntaxNode};

use super::Findings;
use super::attrs;
use super::flow;
use super::macros::{self, Body};
use super::paths::Uses;
use super::project::{CrateFacts, FileFacts, string_tokens};
use super::results::trivial;

const SPAWNS: [&str; 3] = ["spawn", "spawn_blocking", "spawn_local"];
const UNWRAPS: [&str; 4] = ["unwrap", "expect", "unwrap_err", "expect_err"];
const HAND_PANICS: [&str; 2] = ["panic", "unreachable"];
/// How many `let a = b;` hops are followed from an asserted name to the call behind it.
const LET_HOPS: usize = 4;
const DEFAULT_LIKE: [&str; 9] = [
    "0",
    "0.0",
    "\"\"",
    "false",
    "None",
    "vec![]",
    "Vec::new()",
    "String::new()",
    "Default::default()",
];
const CANNOT_FAIL_MSG: &str = "this can leave the test early or skip its assertions and still pass, so broken code goes unnoticed; use `let .. else { panic!(\"..\") }` or `.expect(\"..\")` (both allowed in tests) and assert in every branch";
const ONE_TEST_TMP_MSG: &str = "a fixed name under the temp dir persists between runs, so a run that died leaves stale state behind, concurrent runs collide and a /tmp shared between users fails with EACCES; use a directory unique per run (`tempfile`)";
const TMP_MSG: &str = "a fixed path under the temp dir is shared by every test and run, and `process::id()` is the same for all tests of one binary, so parallel tests race; use `tempfile`, or a directory named for this test plus `process::id()`, removed in a `Drop` guard";
const NOTHING_TO_FAIL_MSG: &str = "nothing in this test can fail, so it passes whatever the code does; assert on a result (`assert_eq!`), or delete the test";
const SMOKE_MSG: &str = "this test checks nothing: it fails only if the code it runs panics, so wrong results pass; assert on them (`assert_eq!`), call `.expect(\"..\")` (allowed in tests), use `?` in a `Result` test that does not end in a bare `Ok(..)`, or, for a smoke test that only proves the code runs, say so in a `lint-allow`";
const SLEEP_MSG: &str = "a fixed sleep is a guess at how long the code needs (slow when long, flaky when short); wait for the event itself (a channel, a join handle, `tokio::time::pause`)";
const WIDE_PREFIXES: [&str; 5] = ["assert", "check", "verify", "expect_", "wait_for"];
const RESULT_EXITS: [&str; 2] = ["ensure", "bail"];
const SLEEPS: [[&str; 3]; 2] = [["std", "thread", "sleep"], ["tokio", "time", "sleep"]];
const PAUSE: [&str; 3] = ["tokio", "time", "pause"];
const EQUALITY_WORDS: [&str; 3] = ["eq", "equality", "reflexive"];
const ENV_MACROS: [&str; 3] = ["cfg", "env", "option_env"];
const ENV_VARS: [&str; 2] = ["var", "var_os"];
const PROBE_WORDS: [&str; 6] = [
    "supports",
    "available",
    "installed",
    "exists",
    "enabled",
    "version",
];
const QUIET_MACROS: [&str; 12] = [
    "print",
    "println",
    "eprint",
    "eprintln",
    "format",
    "format_args",
    "write",
    "writeln",
    "dbg",
    "vec",
    "stringify",
    "concat",
];

pub fn check(cx: &mut Findings<'_>, root: &SyntaxNode, uses: &Uses, file: &FileFacts<'_>) {
    for function in root.descendants().filter_map(ast::Fn::cast) {
        if let (true, Some(body)) = (is_test_fn(&function), function.body()) {
            cannot_fail(cx, &body, file.facts);
            masked_failures(cx, &body);
        }
    }
    for mac in root.descendants().filter_map(ast::MacroCall::cast) {
        tautology(cx, &mac);
    }
    for call in root.descendants().filter_map(ast::CallExpr::cast) {
        detached_assertion(cx, &call);
    }
    cfg_in_production(cx, root);
    fixed_temp_paths(cx, root, uses, file.facts);
    sleeps_in_tests(cx, root, uses);
}

/// Flags a test that can only fail by panicking in the code it runs (`smoke-test`), or that
/// cannot fail at all (`test-without-assertion`). Assertion helpers of test libraries count.
pub fn assertions(cx: &mut Findings<'_>, root: &SyntaxNode, facts: Option<&CrateFacts>) {
    for function in root.descendants().filter_map(ast::Fn::cast) {
        let expects_panic =
            attrs::attrs_of(function.syntax()).any(|attr| attrs::is_named(&attr, "should_panic"));
        let returns_result = function.ret_type().is_some_and(|returned| {
            returned
                .syntax()
                .descendants()
                .filter_map(ast::NameRef::cast)
                .any(|name| name.text() == "Result")
        });
        let (Some(body), Some(name)) = (function.body(), function.name()) else {
            continue;
        };
        if !is_test_fn(&function) || expects_panic || can_fail_widely(&body, returns_result, facts)
        {
            continue;
        }
        let (rule, message) = if runs_code(&body) {
            ("smoke-test", SMOKE_MSG)
        } else {
            ("test-without-assertion", NOTHING_TO_FAIL_MSG)
        };
        cx.at(start(name.syntax()), rule, message.into());
    }
}

fn can_fail_widely(
    body: &ast::BlockExpr,
    returns_result: bool,
    facts: Option<&CrateFacts>,
) -> bool {
    can_fail(body, returns_result)
        || calls_failing_helper(body, facts)
        || body.syntax().descendants().any(|node| {
            wide_failure_point(&node, body, returns_result, facts)
                && !is_spawned(&node)
                && !in_empty_loop(&node)
        })
}

/// Names that assert in test libraries (`check_file`, `verify_that`, `expect_stderr`), unless
/// the crate defines one of that name itself: then the crate's facts decide.
fn assertion_named(name: &str, facts: Option<&CrateFacts>) -> bool {
    let named = WIDE_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
        && !name.starts_with("checked_");
    named && facts.is_none_or(|facts| facts.functions_named(name) == 0)
}

fn wide_failure_point(
    node: &SyntaxNode,
    body: &ast::BlockExpr,
    returns_result: bool,
    facts: Option<&CrateFacts>,
) -> bool {
    if let Some(mac) = ast::MacroCall::cast(node.clone()) {
        return macro_name(&mac).is_some_and(|name| {
            name.contains("assert")
                || assertion_named(&name, None)
                || returns_result && RESULT_EXITS.contains(&name.as_str())
                || facts.is_some_and(|facts| facts.macro_can_fail(&name))
        });
    }
    if let Some(call) = ast::MethodCallExpr::cast(node.clone()) {
        return method_name(&call).is_some_and(|name| assertion_named(&name, facts));
    }
    ast::CallExpr::cast(node.clone())
        .and_then(|call| callee_name(&call))
        .is_some_and(|name| assertion_named(&name, facts) || bound_to_assertion(body, &name, facts))
}

/// `let test = assert_de_tokens_error::<T>; test(..)`: a local name for an asserting function.
fn bound_to_assertion(body: &ast::BlockExpr, name: &str, facts: Option<&CrateFacts>) -> bool {
    body.syntax()
        .descendants()
        .filter_map(ast::LetStmt::cast)
        .filter(|binding| {
            matches!(binding.pat(), Some(ast::Pat::IdentPat(pat))
                if pat.name().is_some_and(|bound| bound.text() == name))
        })
        .filter_map(|binding| binding.initializer())
        .any(|init| {
            matches!(init, ast::Expr::PathExpr(path) if path
                .path()
                .and_then(|path| path.segment())
                .and_then(|segment| segment.name_ref())
                .is_some_and(|target| assertion_named(target.text(), facts)))
        })
}

/// Whether the body runs anything that could panic: a call, a method call or a macro outside
/// the print/format family. Tuple-struct and variant constructors (`Ok(())`) run nothing.
fn runs_code(body: &ast::BlockExpr) -> bool {
    body.syntax()
        .descendants()
        .filter(|node| !in_empty_loop(node))
        .any(|node| {
            if let Some(mac) = ast::MacroCall::cast(node.clone()) {
                return macro_name(&mac).is_some_and(|name| !QUIET_MACROS.contains(&name.as_str()));
            }
            if ast::MethodCallExpr::can_cast(node.kind()) {
                return true;
            }
            ast::CallExpr::cast(node).is_some_and(|call| {
                callee_name(&call).is_none_or(|name| !name.starts_with(char::is_uppercase))
            })
        })
}

/// Whether the test calls a function of the crate that can panic or assert, so the test can
/// fail through it. A helper with no failure point of its own (a plain `new`) does not count.
fn calls_failing_helper(body: &ast::BlockExpr, facts: Option<&CrateFacts>) -> bool {
    let Some(facts) = facts else { return false };
    body.syntax()
        .descendants()
        .filter_map(|node| super::project::callee_of(&node))
        .any(|(qualifier, name)| facts.calls_failing_helper(qualifier.as_deref(), &name))
}

/// `std::thread::sleep(..)` or `tokio::time::sleep(..)` in test code, however imported.
fn sleeps_in_tests(cx: &mut Findings<'_>, root: &SyntaxNode, uses: &Uses) {
    let test_file = cx.is_test_file();
    for call in root
        .descendants()
        .filter_map(ast::CallExpr::cast)
        .filter(|call| test_file || attrs::in_test(call.syntax()))
    {
        let Some(ast::Expr::PathExpr(callee)) = call.expr() else {
            continue;
        };
        let full = callee.path().and_then(|path| uses.resolve(&path));
        if full.is_some_and(|full| SLEEPS.iter().any(|sleep| full == *sleep))
            && !paused(&call, uses)
            && !simulates_work(&call)
            && !polls(&call)
            && !test_double(&call)
            && !explained(&call)
        {
            cx.at(start(call.syntax()), "sleep-in-test", SLEEP_MSG.into());
        }
    }
}

/// A sleep in a method of an `impl` in test code: a fake simulating the behavior of the real
/// thing, not a wait for an event.
fn test_double(sleep: &ast::CallExpr) -> bool {
    sleep
        .syntax()
        .ancestors()
        .any(|node| ast::Impl::can_cast(node.kind()))
}

/// A `//` comment on the line above the sleep statement, or trailing it, gives the reason.
fn explained(sleep: &ast::CallExpr) -> bool {
    let Some(stmt) = sleep.syntax().ancestors().find(|node| {
        node.parent()
            .is_some_and(|up| up.kind() == SyntaxKind::STMT_LIST)
    }) else {
        return false;
    };
    let trailing = stmt
        .siblings_with_tokens(Direction::Next)
        .skip(1)
        .take_while(|part| {
            !part.as_token().is_some_and(|tok| {
                tok.kind() == SyntaxKind::WHITESPACE && tok.text().contains('\n')
            })
        })
        .any(|part| part.as_token().is_some_and(plain_comment));
    trailing || comment_above(&stmt, |_| true)
}

/// A `//` comment (not a doc comment or a fixture marker).
fn plain_comment(tok: &ra_ap_syntax::SyntaxToken) -> bool {
    tok.kind() == SyntaxKind::COMMENT
        && tok.text().starts_with("//")
        && !["///", "//!", "//~"]
            .iter()
            .any(|prefix| tok.text().starts_with(prefix))
}

/// Whether the comment lines directly above `node` (no blank line between) include one `wanted`.
fn comment_above(node: &SyntaxNode, wanted: impl Fn(&str) -> bool) -> bool {
    let on_own_line = |tok: &ra_ap_syntax::SyntaxToken| {
        tok.prev_token().is_some_and(|before| {
            before.kind() == SyntaxKind::WHITESPACE && before.text().contains('\n')
        })
    };
    node.siblings_with_tokens(Direction::Prev)
        .skip(1)
        .map_while(|part| {
            part.into_token().filter(|tok| {
                if tok.kind() == SyntaxKind::WHITESPACE {
                    tok.text().matches('\n').count() < 2
                } else {
                    plain_comment(tok) && on_own_line(tok)
                }
            })
        })
        .any(|tok| tok.kind() == SyntaxKind::COMMENT && wanted(tok.text()))
}

/// `start_paused = true` on the test, or a `tokio::time::pause()` before the sleep: the clock
/// is virtual, so the sleep is instant. (shortcut: `start_paused = false` still counts.)
fn paused(sleep: &ast::CallExpr, uses: &Uses) -> bool {
    let Some(function) = sleep.syntax().ancestors().find_map(ast::Fn::cast) else {
        return false;
    };
    if attrs::attrs_of(function.syntax())
        .any(|attr| attrs::tokens_of(&attr).iter().any(|t| t == "start_paused"))
    {
        return true;
    }
    let before = start(sleep.syntax());
    function
        .syntax()
        .descendants()
        .filter_map(ast::CallExpr::cast)
        .filter(|call| start(call.syntax()) < before)
        .filter_map(|call| {
            let ast::Expr::PathExpr(callee) = call.expr()? else {
                return None;
            };
            uses.resolve(&callee.path()?)
        })
        .any(|full| full == PAUSE)
}

/// A sleep inside a closure or async block handed to a fake handler or a task: slow work
/// being simulated, not a guess at how long to wait.
fn simulates_work(sleep: &ast::CallExpr) -> bool {
    sleep
        .syntax()
        .ancestors()
        .take_while(|ancestor| ancestor.kind() != SyntaxKind::FN)
        .filter(is_deferred)
        .filter_map(|task| {
            task.parent()
                .filter(|parent| parent.kind() == SyntaxKind::ARG_LIST)
        })
        .filter_map(|args| args.parent())
        .any(|call| {
            let name = ast::CallExpr::cast(call.clone())
                .and_then(|path_call| callee_name(&path_call))
                .or_else(|| ast::MethodCallExpr::cast(call).and_then(|each| method_name(&each)));
            name.is_some_and(|name| name == "service_fn" || SPAWNS.contains(&name.as_str()))
        })
}

/// A sleep in a loop that can leave (`break`, `return`, a `while` condition or a comparison):
/// the loop waits for the event and the sleep only paces it.
fn polls(sleep: &ast::CallExpr) -> bool {
    let Some(looped) = sleep
        .syntax()
        .ancestors()
        .take_while(|ancestor| ancestor.kind() != SyntaxKind::FN)
        .find(is_loop)
    else {
        return false;
    };
    looped.kind() == SyntaxKind::WHILE_EXPR
        || looped.descendants().any(|node| {
            matches!(
                node.kind(),
                SyntaxKind::BREAK_EXPR | SyntaxKind::RETURN_EXPR
            ) || ast::BinExpr::cast(node)
                .is_some_and(|bin| matches!(bin.op_kind(), Some(ast::BinaryOp::CmpOp(_))))
        })
}

fn start(node: &SyntaxNode) -> usize {
    node.text_range().start().into()
}

pub fn is_test_fn(function: &ast::Fn) -> bool {
    attrs::attrs_of(function.syntax()).any(|attr| attrs::is_test_marker(&attr))
}

fn macro_name(mac: &ast::MacroCall) -> Option<String> {
    let segment = mac.path()?.segment()?;
    Some(segment.name_ref()?.text().to_owned())
}

fn callee_name(call: &ast::CallExpr) -> Option<String> {
    let ast::Expr::PathExpr(callee) = call.expr()? else {
        return None;
    };
    Some(callee.path()?.segment()?.name_ref()?.text().to_owned())
}

fn method_name(call: &ast::MethodCallExpr) -> Option<String> {
    Some(call.name_ref()?.text().to_owned())
}

fn is_assert_name(name: &str) -> bool {
    name.starts_with("assert") || name.starts_with("debug_assert")
}

/// An `assert*!` macro, or a call or method named `assert*` (a helper that asserts).
fn is_assertion(node: &SyntaxNode) -> bool {
    let name = ast::MacroCall::cast(node.clone())
        .and_then(|mac| macro_name(&mac))
        .or_else(|| ast::CallExpr::cast(node.clone()).and_then(|call| callee_name(&call)))
        .or_else(|| ast::MethodCallExpr::cast(node.clone()).and_then(|call| method_name(&call)));
    name.is_some_and(|name| is_assert_name(&name))
}

/// A closure or `async` block: code that may never run when the enclosing function does.
fn is_deferred(node: &SyntaxNode) -> bool {
    ast::ClosureExpr::can_cast(node.kind())
        || ast::BlockExpr::cast(node.clone()).is_some_and(|block| block.async_token().is_some())
}

fn within_deferred(node: &SyntaxNode) -> bool {
    node.ancestors()
        .take_while(|ancestor| ancestor.kind() != SyntaxKind::FN)
        .any(|ancestor| is_deferred(&ancestor))
}

fn is_spawn(call: &ast::CallExpr) -> bool {
    callee_name(call).is_some_and(|name| SPAWNS.contains(&name.as_str()))
}

/// Inside a closure or async block handed to `spawn`: a failure there ends the task, not the test.
fn is_spawned(node: &SyntaxNode) -> bool {
    node.ancestors()
        .take_while(|ancestor| ancestor.kind() != SyntaxKind::FN)
        .filter(is_deferred)
        .filter_map(|task| {
            task.parent()
                .filter(|parent| parent.kind() == SyntaxKind::ARG_LIST)
        })
        .filter_map(|args| ast::CallExpr::cast(args.parent()?))
        .any(|call| is_spawn(&call))
}

fn is_ok_literal(expr: &ast::Expr) -> bool {
    matches!(expr, ast::Expr::CallExpr(call) if callee_name(call).as_deref() == Some("Ok"))
}

fn failure_point(node: &SyntaxNode) -> bool {
    if ast::CallExpr::cast(node.clone()).is_some_and(|call| is_trybuild(&call)) {
        return true;
    }
    // an always-true assert still counts, because `tautological-assert` reports it on its line
    if is_assertion(node) {
        return true;
    }
    if let Some(mac) = ast::MacroCall::cast(node.clone()) {
        return macro_name(&mac).is_some_and(|name| HAND_PANICS.contains(&name.as_str()));
    }
    if let Some(call) = ast::MethodCallExpr::cast(node.clone()) {
        return method_name(&call).is_some_and(|name| UNWRAPS.contains(&name.as_str()));
    }
    node.kind() == SyntaxKind::TRY_EXPR && !within_deferred(node)
}

/// A `-> Result` test that ends in anything but a literal `Ok(..)` hands the failure to the harness.
fn result_leaves_without_ok(body: &ast::BlockExpr) -> bool {
    let tail = body
        .stmt_list()
        .and_then(|list| list.tail_expr())
        .is_some_and(|tail| !is_ok_literal(&tail));
    tail || body
        .syntax()
        .descendants()
        .filter_map(ast::ReturnExpr::cast)
        .filter(|exit| !within_deferred(exit.syntax()))
        .any(|exit| exit.expr().is_none_or(|value| !is_ok_literal(&value)))
}

/// Whether the test body has something that can fail it. Macro arguments are not looked into
/// (shortcut: `println!("{}", x.unwrap())` alone does not count, upgrade with `macros::expand`).
pub fn can_fail(body: &ast::BlockExpr, returns_result: bool) -> bool {
    has_failure_point(body) || returns_result && result_leaves_without_ok(body)
}

/// An assertion, `unwrap`, `expect` or panic that runs in the body itself, not in a spawned task
/// or a loop over nothing.
pub fn has_failure_point(body: &ast::BlockExpr) -> bool {
    body.syntax()
        .descendants()
        .any(|node| failure_point(&node) && !is_spawned(&node) && !in_empty_loop(&node))
}

/// Inside `for _ in vec![]`, `[]`, `Vec::new()` or `iter::empty()`: the body never runs.
fn in_empty_loop(node: &SyntaxNode) -> bool {
    node.ancestors()
        .filter_map(ast::ForExpr::cast)
        .filter(|each| {
            each.loop_body()
                .is_some_and(|body| body.syntax().text_range().contains_range(node.text_range()))
        })
        .filter_map(|each| each.iterable())
        .any(|iterable| is_empty_collection(&peel(iterable)))
}

fn is_empty_collection(expr: &ast::Expr) -> bool {
    const EMPTY_CALLS: [&str; 5] = [
        "Vec::new",
        "iter::empty",
        "std::iter::empty",
        "VecDeque::new",
        "HashMap::new",
    ];
    if let ast::Expr::ArrayExpr(array) = expr {
        return array.exprs().next().is_none() && array.semicolon_token().is_none();
    }
    if let ast::Expr::CallExpr(call) = expr {
        return call
            .arg_list()
            .is_some_and(|args| args.args().next().is_none())
            && call
                .expr()
                .is_some_and(|callee| EMPTY_CALLS.contains(&squash(callee.syntax()).as_str()));
    }
    let ast::Expr::MacroExpr(mac) = expr else {
        return false;
    };
    mac.macro_call().is_some_and(|call| {
        macro_name(&call).is_some_and(|name| name == "vec")
            && call.token_tree().is_some_and(|tree| {
                tree.syntax()
                    .children_with_tokens()
                    .all(|part| part.kind().is_punct() || part.kind() == SyntaxKind::WHITESPACE)
            })
    })
}

fn is_loop(node: &SyntaxNode) -> bool {
    matches!(
        node.kind(),
        SyntaxKind::LOOP_EXPR | SyntaxKind::WHILE_EXPR | SyntaxKind::FOR_EXPR
    )
}

/// Runs whenever the function runs: not inside a loop, a closure or an `async` block.
fn straight(node: &SyntaxNode, root: &SyntaxNode) -> bool {
    !node
        .ancestors()
        .take_while(|ancestor| ancestor != root)
        .any(|ancestor| is_deferred(&ancestor) || is_loop(&ancestor) || is_nested_item(&ancestor))
}

/// A `fn`, `impl`, `trait` or `mod` inside the test: its `return`s and asserts are its own.
fn is_nested_item(node: &SyntaxNode) -> bool {
    matches!(
        node.kind(),
        SyntaxKind::FN | SyntaxKind::IMPL | SyntaxKind::TRAIT | SyntaxKind::MODULE
    )
}

/// An earlier statement of the block holding `exit` calls something named like an assertion
/// (`wait_for(..)`): the code before the `return` can already have failed the test.
fn follows_failing_call(exit: &ast::ReturnExpr) -> bool {
    let Some(list) = exit.syntax().ancestors().find_map(ast::StmtList::cast) else {
        return false;
    };
    let at = start(exit.syntax());
    list.syntax()
        .descendants()
        .take_while(|node| start(node) < at)
        .any(|node| {
            let name = match (
                ast::CallExpr::cast(node.clone()),
                ast::MethodCallExpr::cast(node),
            ) {
                (Some(call), _) => callee_name(&call),
                (_, Some(call)) => method_name(&call),
                _ => None,
            };
            name.is_some_and(|name| assertion_named(&name, None))
        })
}

fn asserts_directly(branch: &SyntaxNode) -> bool {
    branch.descendants().any(|node| {
        is_assertion(&node)
            && !node
                .ancestors()
                .take_while(|ancestor| ancestor != branch)
                .any(|ancestor| is_deferred(&ancestor))
    })
}

/// A `return` that skips the test on purpose: announced (`eprintln!("skipping: ..")` right
/// before it) or guarded by a condition on the environment (`cfg!`, a variable, a probe).
fn is_skip(exit: &ast::ReturnExpr, facts: Option<&CrateFacts>) -> bool {
    announces_skip(exit)
        || guarded_by_environment(exit)
        || comment_says_skip(exit)
        || unavailable_setup(exit, facts)
}

fn mentions_skip(text: &str) -> bool {
    text.to_lowercase().contains("skip")
}

/// A `//` comment saying skip, directly above the `if` / `let .. else` or inside the branch.
fn comment_says_skip(exit: &ast::ReturnExpr) -> bool {
    let inside = exit
        .syntax()
        .ancestors()
        .skip(1)
        .find_map(ast::BlockExpr::cast)
        .is_some_and(|block| {
            block
                .syntax()
                .descendants_with_tokens()
                .filter_map(ra_ap_syntax::NodeOrToken::into_token)
                .any(|tok| plain_comment(&tok) && mentions_skip(tok.text()))
        });
    let guard = exit
        .syntax()
        .ancestors()
        .skip(1)
        .find(|node| matches!(node.kind(), SyntaxKind::IF_EXPR | SyntaxKind::LET_STMT))
        .map(|node| match node.parent() {
            Some(stmt) if stmt.kind() == SyntaxKind::EXPR_STMT => stmt,
            _ => node,
        });
    inside || guard.is_some_and(|node| comment_above(&node, mentions_skip))
}

/// `let Some(x) = setup_in_test_code(..) else { return; }`: the environment the test needs
/// (a shell, a root-owned tree) may be missing, and the helper says so by returning `None`.
fn unavailable_setup(exit: &ast::ReturnExpr, facts: Option<&CrateFacts>) -> bool {
    let Some(stmt) = exit.syntax().ancestors().find_map(ast::LetStmt::cast) else {
        return false;
    };
    let only_returns = stmt
        .let_else()
        .and_then(|each| each.block_expr())
        .is_some_and(|block| {
            block.statements().count() + usize::from(block.tail_expr().is_some()) == 1
                && block
                    .syntax()
                    .text_range()
                    .contains_range(exit.syntax().text_range())
        });
    let callee = stmt
        .initializer()
        .and_then(|init| super::project::callee_of(init.syntax()));
    only_returns
        && facts.zip(callee).is_some_and(|(facts, (qualifier, name))| {
            facts.calls_test_code(qualifier.as_deref(), &name)
        })
}

fn announces_skip(exit: &ast::ReturnExpr) -> bool {
    let stmt = exit
        .syntax()
        .parent()
        .filter(|parent| parent.kind() == SyntaxKind::EXPR_STMT)
        .unwrap_or_else(|| exit.syntax().clone());
    stmt.prev_sibling().is_some_and(|previous| {
        previous
            .descendants()
            .filter_map(ast::MacroCall::cast)
            .filter(|mac| matches!(macro_name(mac).as_deref(), Some("println" | "eprintln")))
            .filter_map(|mac| mac.token_tree())
            .any(|text| {
                text.syntax()
                    .text()
                    .to_string()
                    .to_lowercase()
                    .contains("skip")
            })
    })
}

fn guarded_by_environment(exit: &ast::ReturnExpr) -> bool {
    exit.syntax()
        .ancestors()
        .skip(1)
        .find_map(ast::IfExpr::cast)
        .and_then(|branch| branch.condition())
        .is_some_and(|condition| environmental(condition.syntax()))
}

/// Whether the condition asks about the machine, not the code under test: `cfg!`, an
/// environment variable, or a probe named `has_*`, `is_*`, `*supports*`, `*version*` and kin.
fn environmental(condition: &SyntaxNode) -> bool {
    condition
        .descendants_with_tokens()
        .filter_map(ra_ap_syntax::NodeOrToken::into_token)
        .filter(|tok| tok.kind() == SyntaxKind::IDENT)
        .any(|tok| {
            let name = tok.text();
            match follow(&tok) {
                Follow::Macro => ENV_MACROS.contains(&name),
                Follow::Path => name == "env",
                Follow::Call => probe_name(&tok),
                Follow::Neither => false,
            }
        })
}

/// `has_*`/`is_*` count only as free functions: as a method (`outcome.is_ready()`) they ask the
/// value under test, and returning on that is the silent pass the rule exists for.
fn probe_name(tok: &ra_ap_syntax::SyntaxToken) -> bool {
    let name = tok.text();
    let prefixed = ["has_", "is_"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
        && !is_method(tok);
    prefixed || ENV_VARS.contains(&name) || PROBE_WORDS.iter().any(|word| name.contains(word))
}

fn is_method(tok: &ra_ap_syntax::SyntaxToken) -> bool {
    let mut previous = tok.prev_token();
    while let Some(before) = &previous {
        if before.kind() != SyntaxKind::WHITESPACE {
            break;
        }
        previous = before.prev_token();
    }
    previous.is_some_and(|before| before.text() == ".")
}

fn early_return(node: &SyntaxNode, asserts: &[usize], facts: Option<&CrateFacts>) -> Vec<usize> {
    let Some(exit) = ast::ReturnExpr::cast(node.clone()) else {
        return Vec::new();
    };
    let quiet = exit.expr().is_none_or(|value| is_ok_literal(&value));
    let before_assert = asserts.iter().any(|at| *at > start(node));
    if quiet && before_assert && !is_skip(&exit, facts) && !follows_failing_call(&exit) {
        vec![start(node)]
    } else {
        Vec::new()
    }
}

/// An `if` without `else` that asserts, in a test with no failure point outside such branches.
fn half_if(node: &SyntaxNode, unconditional: bool) -> Vec<usize> {
    let Some(branch) = ast::IfExpr::cast(node.clone()) else {
        return Vec::new();
    };
    let skips = !unconditional
        && branch.else_branch().is_none()
        && branch
            .then_branch()
            .is_some_and(|then| asserts_directly(then.syntax()));
    if skips { vec![start(node)] } else { Vec::new() }
}

fn trivial_arms(node: &SyntaxNode) -> Vec<usize> {
    let Some(arms) = ast::MatchExpr::cast(node.clone()).and_then(|each| each.match_arm_list())
    else {
        return Vec::new();
    };
    let asserting = |arm: &ast::MatchArm| {
        arm.expr()
            .is_some_and(|body| asserts_directly(body.syntax()))
    };
    if !arms.arms().any(|arm| asserting(&arm)) {
        return Vec::new();
    }
    arms.arms()
        .filter(|arm| arm.expr().is_some_and(|body| trivial(&body).is_some()))
        .map(|arm| start(arm.syntax()))
        .collect()
}

/// Whether some failure point runs on every pass of the test: not in a branch, loop or closure.
fn asserts_unconditionally(root: &SyntaxNode) -> bool {
    root.descendants().any(|node| {
        failure_point(&node)
            && straight(&node, root)
            && !node
                .ancestors()
                .take_while(|ancestor| ancestor != root)
                .any(|ancestor| {
                    matches!(
                        ancestor.kind(),
                        SyntaxKind::IF_EXPR | SyntaxKind::MATCH_EXPR | SyntaxKind::LET_ELSE
                    )
                })
    })
}

fn cannot_fail(cx: &mut Findings<'_>, body: &ast::BlockExpr, facts: Option<&CrateFacts>) {
    let root = body.syntax();
    let asserts: Vec<usize> = root
        .descendants()
        .filter(is_assertion)
        .map(|node| start(&node))
        .collect();
    let unconditional = asserts_unconditionally(root);
    let skipped = root
        .descendants()
        .filter(|node| straight(node, root))
        .flat_map(|node| {
            [
                early_return(&node, &asserts, facts),
                half_if(&node, unconditional),
                trivial_arms(&node),
            ]
            .concat()
        });
    for offset in skipped {
        cx.at(offset, "test-cannot-fail", CANNOT_FAIL_MSG.into());
    }
}

fn squash(node: &SyntaxNode) -> String {
    node.text()
        .to_string()
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect()
}

/// The two operands of `assert_eq!`/`assert_ne!`/`assert!(a == b)`, rebuilt from the macro body.
fn comparison(mac: &ast::MacroCall) -> Option<(ast::Expr, ast::Expr)> {
    let name = macro_name(mac)?;
    let Body::Parsed(expansion) = macros::expand(mac, None) else {
        return None;
    };
    let mut args = expansion
        .root
        .descendants()
        .find_map(ast::ArrayExpr::cast)?
        .exprs();
    let first = args.next()?;
    match name.trim_start_matches("debug_") {
        "assert_eq" | "assert_ne" => Some((first, args.next()?)),
        "assert" => {
            let ast::Expr::BinExpr(cmp) = first else {
                return None;
            };
            let equality = matches!(
                cmp.op_kind(),
                Some(ast::BinaryOp::CmpOp(ast::CmpOp::Eq { .. }))
            );
            equality.then_some((cmp.lhs()?, cmp.rhs()?))
        }
        _ => None,
    }
}

/// An `assert!` whose condition is `true` whatever its operands are: `x || true`, `!(x && false)`.
fn always_holds(mac: &ast::MacroCall) -> bool {
    let named_assert =
        macro_name(mac).is_some_and(|name| name.trim_start_matches("debug_") == "assert");
    if !named_assert {
        return false;
    }
    let Body::Parsed(expansion) = macros::expand(mac, None) else {
        return false;
    };
    expansion
        .root
        .descendants()
        .find_map(ast::ArrayExpr::cast)
        .and_then(|args| args.exprs().next())
        .is_some_and(|condition| fixed_truth(&condition) == Some(true))
}

/// The value of a boolean expression that its literals decide alone, as `||` and `&&`
/// short-circuit: `x || true` is `true` and `x && false` is `false`, whatever `x` is.
fn fixed_truth(expr: &ast::Expr) -> Option<bool> {
    if let ast::Expr::Literal(literal) = expr {
        return match literal.kind() {
            ast::LiteralKind::Bool(value) => Some(value),
            ast::LiteralKind::String(_)
            | ast::LiteralKind::ByteString(_)
            | ast::LiteralKind::CString(_)
            | ast::LiteralKind::IntNumber(_)
            | ast::LiteralKind::FloatNumber(_)
            | ast::LiteralKind::Char(_)
            | ast::LiteralKind::Byte(_) => None,
        };
    }
    if let ast::Expr::ParenExpr(paren) = expr {
        return fixed_truth(&paren.expr()?);
    }
    if let ast::Expr::PrefixExpr(prefix) = expr {
        return (prefix.op_kind() == Some(ast::UnaryOp::Not))
            .then(|| fixed_truth(&prefix.expr()?).map(|value| !value))
            .flatten();
    }
    let ast::Expr::BinExpr(joined) = expr else {
        return None;
    };
    let (left, right) = (
        joined.lhs().and_then(|side| fixed_truth(&side)),
        joined.rhs().and_then(|side| fixed_truth(&side)),
    );
    match joined.op_kind()? {
        ast::BinaryOp::LogicOp(ast::LogicOp::Or) => match (left, right) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), Some(false)) => Some(false),
            _ => None,
        },
        ast::BinaryOp::LogicOp(ast::LogicOp::And) => match (left, right) {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (Some(true), Some(true)) => Some(true),
            _ => None,
        },
        ast::BinaryOp::ArithOp(_) | ast::BinaryOp::CmpOp(_) | ast::BinaryOp::Assignment { .. } => {
            None
        }
    }
}

/// `trybuild::TestCases::new()`: its cases panic on drop when a compile result differs.
fn is_trybuild(call: &ast::CallExpr) -> bool {
    call.expr().is_some_and(|callee| {
        let text = callee.syntax().text().to_string();
        text.starts_with("trybuild::") || text.starts_with("trycmd::") || text == "TestCases::new"
    })
}

/// Literals joined by arithmetic: a value fixed at compile time.
fn constant(expr: &ast::Expr) -> bool {
    if matches!(expr, ast::Expr::Literal(_)) {
        return true;
    }
    if let ast::Expr::ParenExpr(paren) = expr {
        return paren.expr().is_some_and(|inner| constant(&inner));
    }
    if let ast::Expr::PrefixExpr(prefix) = expr {
        return prefix.op_kind() == Some(ast::UnaryOp::Neg)
            && prefix.expr().is_some_and(|inner| constant(&inner));
    }
    if let ast::Expr::BinExpr(sum) = expr {
        return matches!(sum.op_kind(), Some(ast::BinaryOp::ArithOp(_)))
            && sum.lhs().is_some_and(|side| constant(&side))
            && sum.rhs().is_some_and(|side| constant(&side));
    }
    false
}

/// A name or a field access, with no call that could return something different each time.
fn place(expr: &ast::Expr) -> bool {
    if matches!(expr, ast::Expr::PathExpr(_)) {
        return true;
    }
    if let ast::Expr::FieldExpr(field) = expr {
        return field.expr().is_some_and(|base| place(&base));
    }
    if let ast::Expr::ParenExpr(paren) = expr {
        return paren.expr().is_some_and(|inner| place(&inner));
    }
    false
}

fn tautology(cx: &mut Findings<'_>, mac: &ast::MacroCall) {
    if always_holds(mac) {
        cx.at(
            start(mac.syntax()),
            "tautological-assert",
            "this condition is always true (`|| true`, `&& false` under `!`), so the assertion cannot fail; drop the constant so the real check decides".into(),
        );
        return;
    }
    let Some((left, right)) = comparison(mac) else {
        return;
    };
    let same_place =
        place(&left) && place(&right) && squash(left.syntax()) == squash(right.syntax());
    if same_place && tests_equality(mac, &squash(left.syntax())) {
        return;
    }
    if same_place || constant(&left) && constant(&right) {
        cx.at(
            start(mac.syntax()),
            "tautological-assert",
            "both sides are the same place or fixed constants, so this assertion cannot fail (clippy `eq_op` skips tests); compare against an independent expected value".into(),
        );
    }
}

/// The test is about `PartialEq` itself: it is named for equality, or it also compares the
/// operand with another value, so the self-comparison is one case of a real check.
fn tests_equality(mac: &ast::MacroCall, operand: &str) -> bool {
    let Some(function) = mac.syntax().ancestors().find_map(ast::Fn::cast) else {
        return false;
    };
    let named = function.name().is_some_and(|name| {
        name.text()
            .split('_')
            .any(|part| EQUALITY_WORDS.contains(&part))
    });
    named
        || function
            .syntax()
            .descendants()
            .filter_map(ast::MacroCall::cast)
            .filter_map(|other| comparison(&other))
            .any(|(left, right)| {
                let (left, right) = (squash(left.syntax()), squash(right.syntax()));
                left != right && (left == operand || right == operand)
            })
}

fn peel(mut expr: ast::Expr) -> ast::Expr {
    loop {
        let inner = if let ast::Expr::RefExpr(borrow) = &expr {
            borrow.expr()
        } else if let ast::Expr::ParenExpr(paren) = &expr {
            paren.expr()
        } else {
            None
        };
        match inner {
            Some(inner) => expr = inner,
            None => return expr,
        }
    }
}

/// `expr` with names replaced by their `let` initializers, as seen from `at`.
fn through_lets(expr: ast::Expr, at: &SyntaxNode) -> ast::Expr {
    let mut expr = peel(expr);
    let mut at = at.clone();
    for _ in 0..LET_HOPS {
        let ast::Expr::PathExpr(path) = &expr else {
            break;
        };
        let Some(name) = path.path().and_then(|full| full.as_single_name_ref()) else {
            break;
        };
        let Some(init) = flow::init_before(name.text(), &at) else {
            break;
        };
        at = init.syntax().clone();
        expr = peel(init);
    }
    expr
}

enum Fallback {
    Default,
    Value(String),
}

fn fallback(expr: &ast::Expr, at: &SyntaxNode) -> Option<Fallback> {
    let ast::Expr::MethodCallExpr(call) = expr else {
        return None;
    };
    // A field or variable cannot have failed, so its default hides nothing.
    if place(&through_lets(call.receiver()?, at)) {
        return None;
    }
    let first = call.arg_list()?.args().next();
    match method_name(call)?.as_str() {
        "unwrap_or_default" => Some(Fallback::Default),
        "unwrap_or" | "map_or" => Some(Fallback::Value(squash(first?.syntax()))),
        "unwrap_or_else" => {
            let ast::Expr::ClosureExpr(closure) = first? else {
                return None;
            };
            Some(Fallback::Value(squash(closure.body()?.syntax())))
        }
        _ => None,
    }
}

fn hides(fallback: &Fallback, other: &ast::Expr, raw: &ast::Expr) -> bool {
    match fallback {
        Fallback::Default => DEFAULT_LIKE.contains(&squash(other.syntax()).as_str()),
        Fallback::Value(value) => {
            squash(other.syntax()) == *value || squash(raw.syntax()) == *value
        }
    }
}

fn masked_failures(cx: &mut Findings<'_>, body: &ast::BlockExpr) {
    for mac in body.syntax().descendants().filter_map(ast::MacroCall::cast) {
        let Some((left, right)) = comparison(&mac) else {
            continue;
        };
        let (left_raw, right_raw) = (peel(left.clone()), peel(right.clone()));
        let (left, right) = (
            through_lets(left, mac.syntax()),
            through_lets(right, mac.syntax()),
        );
        let masked = match (
            fallback(&left, mac.syntax()),
            fallback(&right, mac.syntax()),
        ) {
            (Some(_), Some(_)) => true,
            (Some(used), None) => hides(&used, &right, &right_raw),
            (None, Some(used)) => hides(&used, &left, &left_raw),
            (None, None) => false,
        };
        if masked {
            cx.at(
                start(mac.syntax()),
                "masked-test-failure",
                "a fallback value makes this comparison pass when the call fails, so the test cannot fail; use `.expect(\"..\")` (allowed in tests) and compare the real value".into(),
            );
        }
    }
}

/// Whether the handle of a spawned task is waited on, kept, or handed on.
fn joined(call: &ast::CallExpr) -> bool {
    let mut node = call.syntax().clone();
    while let Some(parent) = node.parent() {
        let kind = parent.kind();
        if kind == SyntaxKind::EXPR_STMT {
            return false;
        }
        if kind == SyntaxKind::LET_STMT {
            return handle_is_used(&parent);
        }
        if kind == SyntaxKind::METHOD_CALL_EXPR {
            let method = ast::MethodCallExpr::cast(parent.clone());
            let receiver = method
                .as_ref()
                .and_then(ast::MethodCallExpr::receiver)
                .is_some_and(|recv| *recv.syntax() == node);
            let joins = method
                .and_then(|each| method_name(&each))
                .is_some_and(|name| name == "join");
            if !receiver || joins {
                return true;
            }
        } else if kind != SyntaxKind::PAREN_EXPR && kind != SyntaxKind::TRY_EXPR {
            return true;
        }
        node = parent;
    }
    true
}

/// `let _ = spawn(..)` drops the handle at once; a named one counts as kept when anything reads
/// it (shortcut: `h.abort()` alone counts as a join, upgrade by looking at the method).
fn handle_is_used(binding: &SyntaxNode) -> bool {
    let Some(pat) = ast::LetStmt::cast(binding.clone()).and_then(|stmt| stmt.pat()) else {
        return true;
    };
    let ast::Pat::IdentPat(ident) = pat else {
        return !matches!(pat, ast::Pat::WildcardPat(_));
    };
    let Some(name) = ident.name() else {
        return true;
    };
    let scope = binding
        .ancestors()
        .find(|ancestor| ancestor.kind() == SyntaxKind::FN)
        .unwrap_or_else(|| binding.clone());
    scope
        .descendants()
        .filter_map(ast::PathExpr::cast)
        .filter_map(|path| path.path()?.as_single_name_ref())
        .any(|used| used.text() == name.text())
}

fn detached_assertion(cx: &mut Findings<'_>, call: &ast::CallExpr) {
    if !is_spawn(call) {
        return;
    }
    let task = call
        .arg_list()
        .into_iter()
        .flat_map(|list| list.args())
        .find(|arg| is_deferred(arg.syntax()));
    let asserts =
        task.is_some_and(|task| task.syntax().descendants().any(|node| is_assertion(&node)));
    if asserts && !joined(call) {
        cx.at(
            start(call.syntax()),
            "assert-in-detached-task",
            "an assertion in a spawned task whose handle is never joined or awaited fails only that task, so the test still passes; keep the handle, `.join()`/`.await` it, then assert in the test".into(),
        );
    }
}

fn cfg_in_production(cx: &mut Findings<'_>, root: &SyntaxNode) {
    for mac in root.descendants().filter_map(ast::MacroCall::cast) {
        let only_test = macro_name(&mac).is_some_and(|name| name == "cfg")
            && mac
                .token_tree()
                .is_some_and(|tree| attrs::tokens(tree.syntax()) == ["(", "test", ")"]);
        if only_test && !cx.in_test(mac.syntax()) {
            cx.at(
                start(mac.syntax()),
                "cfg-test-in-production",
                CFG_MSG.into(),
            );
        }
    }
    for attr in root.descendants().filter_map(ast::Attr::cast) {
        let tokens: Vec<String> = attrs::tokens_of(&attr)
            .into_iter()
            .filter(|tok| tok != "!")
            .collect();
        let negated = tokens == ["#", "[", "cfg", "(", "not", "(", "test", ")", ")", "]"];
        if negated && !cx.in_test(attr.syntax()) {
            cx.at(
                start(attr.syntax()),
                "cfg-test-in-production",
                CFG_MSG.into(),
            );
        }
    }
}

const CFG_MSG: &str = "production code that branches on `cfg(test)` is not the code that ships, so tests prove nothing about it; inject the difference (a parameter or a trait) instead";

fn names_tmp(arg: &ast::Expr, at: &SyntaxNode) -> bool {
    through_lets(arg.clone(), at)
        .syntax()
        .descendants()
        .filter_map(ast::Literal::cast)
        .any(|literal| {
            matches!(literal.kind(), ast::LiteralKind::String(text)
                if text.value().is_ok_and(|path| path == "/tmp" || path.starts_with("/tmp/")))
        })
}

fn touches_filesystem(call: &ast::CallExpr, uses: &Uses) -> bool {
    let Some(ast::Expr::PathExpr(callee)) = call.expr() else {
        return false;
    };
    let Some(full) = callee.path().and_then(|path| uses.resolve(&path)) else {
        return false;
    };
    let owner = full.len().checked_sub(2).and_then(|at| full.get(at));
    full.starts_with(&["std".to_owned(), "fs".to_owned()])
        || owner.is_some_and(|owner| owner == "File" || owner == "OpenOptions")
}

fn is_temp_dir(expr: &ast::Expr, uses: &Uses) -> bool {
    let ast::Expr::CallExpr(call) = expr else {
        return false;
    };
    let Some(ast::Expr::PathExpr(callee)) = call.expr() else {
        return false;
    };
    callee
        .path()
        .and_then(|path| uses.resolve(&path))
        .is_some_and(|full| {
            full.last().is_some_and(|last| last == "temp_dir")
                && full.iter().any(|seg| seg == "env")
        })
}

/// `temp_dir().join(arg)` where `arg` names neither the test nor the module.
fn shares_temp_dir(method: &ast::MethodCallExpr, uses: &Uses) -> bool {
    let (Some(receiver), Some(arg)) = (
        method.receiver(),
        method.arg_list().and_then(|list| list.args().next()),
    ) else {
        return false;
    };
    let Some(owner) = method
        .syntax()
        .ancestors()
        .find_map(ast::Fn::cast)
        .and_then(|function| function.name())
    else {
        return false;
    };
    let named = squash(through_lets(arg, method.syntax()).syntax());
    is_temp_dir(&through_lets(receiver, method.syntax()), uses)
        && !named.contains(owner.text())
        && !named.contains("module_path")
}

/// Whether the path is built from something that differs on every call and every run, so no
/// two runs or tests can meet on it. Only identifiers count, never text inside a string, and
/// `process::id()` alone does not: every test of a binary shares it. A counter restarts at zero
/// each run, so it varies the name only beside the pid.
fn varies_per_call(arg: &ast::Expr) -> bool {
    const MARKERS: [&str; 8] = [
        "new_v4",
        "new_v7",
        "now_v7",
        "as_nanos",
        "subsec_nanos",
        "tempfile",
        "TempDir",
        "NamedTempFile",
    ];
    let idents = |node: &SyntaxNode| -> Vec<String> {
        node.descendants_with_tokens()
            .filter_map(ra_ap_syntax::SyntaxElement::into_token)
            .filter(|tok| tok.kind() == SyntaxKind::IDENT && is_called_or_qualifier(tok))
            .map(|tok| tok.text().to_owned())
            .collect()
    };
    let mut names = idents(arg.syntax());
    let words: Vec<String> = string_tokens(arg.syntax())
        .iter()
        .flat_map(|text| placeholders(text))
        .chain(
            arg.syntax()
                .descendants_with_tokens()
                .filter_map(ra_ap_syntax::SyntaxElement::into_token)
                .filter(|tok| tok.kind() == SyntaxKind::IDENT)
                .map(|tok| tok.text().to_owned()),
        )
        .collect();
    for word in words {
        if let Some(init) = flow::init_before(&word, arg.syntax()) {
            names.extend(idents(init.syntax()));
        }
    }
    let has = |wanted: &str| names.iter().any(|name| name == wanted);
    MARKERS.iter().any(|marker| has(marker)) || has("fetch_add") && has("process") && has("id")
}

/// What follows an identifier: `::` (a path segment), `(` (a call) or neither.
#[derive(PartialEq, Eq)]
enum Follow {
    Path,
    Call,
    Macro,
    Neither,
}

fn follow(tok: &ra_ap_syntax::SyntaxToken) -> Follow {
    let mut next = tok.next_token();
    while let Some(following) = &next {
        if following.kind() != SyntaxKind::WHITESPACE {
            break;
        }
        next = following.next_token();
    }
    // The parser keeps `::` as two `:` tokens inside a macro, because a lone `:` is a field.
    let double_colon = next.as_ref().is_some_and(|following| {
        following.text() == ":"
            && following
                .next_token()
                .is_some_and(|after| after.text() == ":")
    });
    match next.as_ref().map(ra_ap_syntax::SyntaxToken::text) {
        _ if double_colon => Follow::Path,
        Some("::") => Follow::Path,
        Some("(") => Follow::Call,
        Some("!") => Follow::Macro,
        _ => Follow::Neither,
    }
}

/// Whether the identifier is a function or method that is called, or a path segment before
/// `::`; a variable that happens to be named `tempdir` is neither. `tempfile` must be the
/// crate in a path, since a user's own `tempfile()` may return a fixed path.
fn is_called_or_qualifier(tok: &ra_ap_syntax::SyntaxToken) -> bool {
    match follow(tok) {
        Follow::Path => true,
        Follow::Call => tok.text() != "tempfile",
        Follow::Neither | Follow::Macro => false,
    }
}

/// The names written inside `{..}` placeholders of a format string (`{unique}`, `{n:>3}`).
fn placeholders(text: &str) -> Vec<String> {
    text.split('{')
        .skip(1)
        .filter_map(|rest| rest.split(['}', ':']).next())
        .filter(|name| !name.is_empty() && name.chars().all(|ch| ch.is_alphanumeric() || ch == '_'))
        .map(str::to_owned)
        .collect()
}

/// The message that is true of this name: shared by several tests, or only persisting.
fn temp_message(args: &[ast::Expr], facts: Option<&CrateFacts>) -> &'static str {
    let literals: Vec<String> = args
        .iter()
        .flat_map(|arg| string_tokens(arg.syntax()))
        .collect();
    let shared = |literal: &String| {
        facts.is_none_or(|facts| {
            facts
                .test_literals
                .get(literal)
                .is_none_or(|tests| tests.len() > 1)
        })
    };
    if literals.is_empty() || literals.iter().any(shared) {
        TMP_MSG
    } else {
        ONE_TEST_TMP_MSG
    }
}

fn fixed_temp_paths(
    cx: &mut Findings<'_>,
    root: &SyntaxNode,
    uses: &Uses,
    facts: Option<&CrateFacts>,
) {
    let test_file = cx.is_test_file();
    for call in root
        .descendants()
        .filter_map(ast::CallExpr::cast)
        .filter(|call| test_file || attrs::in_test(call.syntax()))
    {
        let args: Vec<ast::Expr> = call
            .arg_list()
            .into_iter()
            .flat_map(|list| list.args())
            .collect();
        let literal = args.iter().any(|arg| names_tmp(arg, call.syntax()));
        if literal && !args.iter().any(varies_per_call) && touches_filesystem(&call, uses) {
            cx.at(
                start(call.syntax()),
                "fixed-temp-path",
                temp_message(&args, facts).into(),
            );
        }
    }
    for method in root
        .descendants()
        .filter_map(ast::MethodCallExpr::cast)
        .filter(|method| test_file || attrs::in_test(method.syntax()))
    {
        let name = method_name(&method);
        let args: Vec<ast::Expr> = method
            .arg_list()
            .into_iter()
            .flat_map(|list| list.args())
            .collect();
        let literal = name.as_deref() == Some("open")
            && args.iter().any(|arg| names_tmp(arg, method.syntax()));
        let shared = name.as_deref() == Some("join") && shares_temp_dir(&method, uses);
        if (literal || shared) && !args.iter().any(varies_per_call) {
            let at = method
                .name_ref()
                .map_or_else(|| start(method.syntax()), |tok| start(tok.syntax()));
            cx.at(at, "fixed-temp-path", temp_message(&args, facts).into());
        }
    }
}
