# deslopfy

A deterministic linter for the slop and bug-prone choices that `rustc` and `clippy` do not catch: comments that narrate instead of explain, tests that cannot fail, errors that vanish, copy-pasted function bodies, warnings silenced instead of fixed, blocking calls in async code, secrets in `Debug`, SQL built by `format!`.

It parses with `ra_ap_syntax` (edition 2024, pinned) and resolves names only through `use` items. There are no types, so every result is reproducible and every message says what is wrong, why it matters and how to fix it, in one line. Clippy covers what needs types; deslopfy covers what name- and structure-level checks can.

![Plausible AI-written Rust that compiles, passes clippy and its test, and still hides four bugs; deslopfy reports six findings, and the fixed version has none](assets/demo.png)

Both snippets compile with clippy's default lints and pass their test; the findings are verbatim output. `assets/demo.html` is the source of the image.

## Install

```sh
cargo install deslopfy
```

Or the latest commit:

```sh
cargo install --git https://github.com/Miki000000/deslopfy
```

## Use

```sh
cargo deslopfy                 # lint the workspace; same as `cargo deslopfy lint`
cargo deslopfy --format json   # the same findings as one JSON document (`findings`, `stale_baseline`, `files`)
cargo deslopfy --changed-since origin/main  # only findings on lines changed since a git revision (untracked files count whole)
cargo deslopfy measure <rule>  # findings of one rule by file and message, then its lint-allows
cargo deslopfy rules           # every rule with tier, on/off in this config, a summary, and indented `why:`/`fix:` lines
cargo deslopfy baseline        # record current counts in deslopfy-baseline.toml
```

Output is `file:line:column: [rule] message`, then `deslopfy: N violation(s) in M file(s)`. Exit codes: **0** clean, **1** findings (or a stale baseline), **2** usage or configuration error (unknown rule, bad `deslopfy.toml`, a dead `paths.exclude` glob, not in a cargo workspace). `measure` runs a rule even if it is off, so you can size it before turning it on. A file that does not parse (as edition 2024, or 2021 for older code) gets a warning on stderr naming its first syntax error. Files are linted on all cores. The arms of `macro_rules!` are linted too, for the rules on errors and results, SQL, secrets, `select!` and tests.

Files are the `src/`, `tests/`, `benches/`, `examples/` and `build.rs` of every workspace member (`cargo metadata`), skipping `target/`. `src/` is one crate (library and binaries together, `src/bin/*` roots of their own); each file in `tests/`, `benches/`, `examples/` is its own crate. Files under `tests/` count as test code. Limits: `#[path]` and manifest target paths outside those directories are not followed.

## Tiers

| Tier | Meaning |
|---|---|
| core | always on; `deslopfy.toml` cannot switch it off (trying is a config error); only a per-line `lint-allow` |
| default | on; `[rules] name = "off"` turns it off |
| opt-in | off; `[rules] name = "on"` turns it on |

There is no `warn` level: a finding fails the run. Adopt in existing code with the baseline below.

A tier is earned by measurement, not argument. Every new rule ships opt-in and is run on real code: crates from the registry, small open-source applications (CLI, web, TUI, GUI, games) and code written by AI models for set tasks. Each finding is read by hand and counts as a false positive when its message is not true of that code. A rule becomes default when its findings are almost all true and core only with no false positive at all. A rule with no real finding anywhere is removed, however plausible it looks.

## Rules

| Rule | Tier | What it catches; how to fix |
|---|---|---|
| `blocking-in-async` | default | a blocking call inside async code; use the async equivalent or `spawn_blocking` |
| `blocking-transitive` | default | async code calling a crate function that blocks further down; break the chain at its first link |
| `unanalyzable-macro` | core | a `select!`/`join!` whose arms the linter cannot read; write arms as `pattern = future => handler` |
| `unresolved-glob` | core | a glob import of a std module the linter cannot resolve; import the names you use |
| `drop-call-result` | default | a `Result` dropped on purpose (`drop(call)`, `let _x = call`, `let _ = call`, including `std::fs`/`std::io` calls such as `let _ = fs::remove_file(..)`); propagate, log or handle it |
| `result-to-default` | core | `.unwrap_or*`/`.map_or*` (also after `.ok()`), or a `match` with `Err(_) => <literal, constant or empty constructor>`, turning a fallible call into a default in production code; handle the error. Fallible calls: `std::fs`/`std::io`, `File::open`, `send`/`recv`/`write`/`flush`-style methods, this crate's functions returning `Result`, `str::parse` (without a turbofish only when the crate has no `parse()` of its own), `std::env::var`, `T::from_str`/`from_str_radix` and `serde_json`/`toml`/`serde_yaml` `from_*` |
| `swallowed-error` | default | an error discarded without a log (`Err(_) => {}`, or `.ok()` keeping an `Option`); log it, propagate it or justify it |
| `test-without-assertion` | core | a test that checks nothing: no assertion, `unwrap`/`expect`, panic, `?` or call to a crate helper that can fail; assert on the result, or say in a `lint-allow` that it is a smoke test. A helper called by name counts when every crate function of that name can fail; `should_panic` also counts inside `cfg_attr`; `trybuild::TestCases` counts; an assert in `for _ in vec![]`/`[]`/`Vec::new()` does not (an always-true one is left to `tautological-assert`) |
| `test-cannot-fail` | core | a test that can return before its asserts; make every path assert or panic |
| `tautological-assert` | core | an assert comparing a value with itself, or an `assert!` whose condition is always true (`x \|\| true`, `!(x && false)`); compare with an independent value |
| `masked-test-failure` | core | an assert where an `unwrap_or*` fallback equals the expected value; use `.expect(..)` |
| `assert-in-detached-task` | core | an assert in a spawned task never joined; join it and assert in the test |
| `fixed-temp-path` | core | a fixed temp path in a test; use a unique per-test directory |
| `select-cancel-unsafe` | core | `read_exact`/`read_line`/`write_all`.. in a `select!` arm in a loop, losing data when another arm wins (not reported when every other arm breaks or returns); use a task or a cancel-safe call |
| `flattened-error` | default | `map_err` turning the error into a string; keep the error and add context |
| `select-timer-reset` | default | `sleep`/`timeout` built inside a `select!` arm in a loop; create it before the loop. `sleep_until`/`timeout_at` only when the deadline is computed afresh each pass (`Instant::now() + d`, directly or through a `let` inside the loop) |
| `secret-in-debug` | default | a secret-named field under derived `Debug`; implement `Debug` by hand |
| `sql-format` | default | SQL built with `format!` interpolation; bind parameters. Keywords in any case count; outside upper case the text also needs a `where`, `values`, `join`, `limit`, `order`, `group`, `having`, `returning`, `*` or `=`, so UI text such as `select a track from {source}` is not SQL |
| `blocking-fs-probe` | default | `Path` probes (`exists`, `is_dir`) in async code; use async fs or `spawn_blocking` |
| `cfg-test-in-production` | default | `cfg!(test)` / `#[cfg(not(test))]` in production; inject the difference |
| `commented-out-code` | default | commented-out code; delete it |
| `todo-marker` | default | `TODO`/`FIXME`/`XXX`/`HACK` in a comment; finish or delete |
| `deferral-phrase` | default | wording announcing unfinished work; finish it or delete it. In docs, "not yet implemented" counts only when a sentence opens with it (optionally after `this is`/`it is currently`), so a doc describing what another system does not implement passes |
| `narrative-comment` | default | a comment narrating an edit (`now uses`, `this/it/we previously` or a comment opening with `previously`, `no longer`, `changed to`, `as requested`, `to fix the bug`, or a comment opening with `Added this`, `Changed from`, `Updated to use`, `Fixed the bug`, `Refactored`, `Moved from` and similar); delete it, git has the history |
| `redundant-comment` | default | a comment restating its code line, operators read as words (`*` multiply, `+` add, `-` subtract, `/` divide, `%` modulo, `+=` increment, `==` equals, ..); delete it |
| `redundant-doc` | default | a doc repeating the name or signature; state a reason or delete |
| `version-suffix-ident` | default | `foo_v2`/`foo_old` beside `foo`; keep one |
| `unused-underscore-param` | default | a `_x` parameter of a free fn or inherent method; remove it |
| `blanket-expect` | default | `#![allow]` or allowing a lint group; use `#[expect(lint, reason = ..)]` |
| `bool-literal-arg` | default | `true`/`false` passed to a crate function; take an enum. A one-`bool` setter method is exempt when its name is the property (`set_*`, `with_*`, `enable_*`, `show_*`, ..., or the parameter is `yes`/`enabled`/`on`/`value`/`flag` or the method's name or last word) |
| `comment-without-why` | opt-in | a `//` comment saying what, not why; a reason word (`because`, `since`, `so`, `otherwise`, `unless`, and `porque`, `pois`, `senão`, `parce`, `puisque`, `sinon`, `weil`, `sonst`) or `extra-why-words` makes it a why |
| `magic-number` | opt-in | a numeric literal with no name; extract a `const` |
| `const-named-after-value` | opt-in | `PADDING_3`; name it for what it means |
| `short-ident` | opt-in | a one-letter binding (not `i j x y`, tiny closures, or trait-impl parameters) |
| `opaque-error-type` | opt-in | `Box<dyn Error>` or `Result<_, String>`; use a typed error |
| `silenced-dead-code` | opt-in | `allow`/`expect` of `dead_code` or of an unused-code lint (`unused_imports`, `unused_variables`, `unused_mut`, `unused_assignments`, `unused_macros`, `unused_macro_rules`, `unused_labels`, `unused_extern_crates`), a `cfg_attr` that does it in some builds, or an item named `_x` so rustc stops looking. The message follows the use it can see: the allow suppresses nothing (the item is used), only tests use it (`#[cfg(test)]`), a field is never read, a variant is never constructed, a module compiled into both the library and a binary is dead in the binary, a `cfg_attr(C, ..)` should be `#[cfg(not(C))]` on the item, or the item is dead. Not reported: a `cfg_attr` on a platform or feature predicate (`target_*`, `unix`, `windows`, `feature`, `panic`) for an item used somewhere in the crate; foreign items (`extern` blocks, `#[no_mangle]`, `#[used]`, `#[link_name]`); a `_` name on a `#[doc(hidden)]` or reachable `pub` item; `repr(C)` fields; generated modules (`include!`); tests |
| `duplicate-fn-body` | default | a function whose body is another's of the crate after renaming locals and parameters (40 tokens or more; strings and numbers stay as written); the finding sits on the later copy and names the first. Tests, `tests/`, generated files (`@generated`, `do not edit`) and copies under different `#[cfg]`s are exempt; hand-written trait impls for different types get their own message |
| `step-comment` | opt-in | two `//` comments of one function numbered in sequence with code between them (`// 1.`, `// 2)`, `// Passo 3:` with a label from a closed list in several languages, the same all along); a plan written as a block of comments, `1.5 s`, and a spec reference (`RFC`, `§`, `step N of`) are not; extract each step into a named function |
| `generic-error-message` | opt-in | an error message (`Err(..)`, `anyhow!`/`bail!`/`eyre!`, `.context`, `#[error]`, `.expect`, `panic!`) made only of words that never say what failed (`error`, `occurred`, `failed`, `something went wrong`, `request`, `operation`, `try again`, ..). A **floor**: `an error occurred while processing the request` is caught, a generic sentence with one specific word passes; add words of your language with `extra-generic-words`. Also reported: an empty message, and `{name}` in a `.context`/`.expect`/`Err` string, which do not format and print the braces literally (use `.with_context(|| format!(..))`) |
| `hedge-comment` | opt-in | a `//` comment that doubts its own code (`i think`, `hopefully`, `not sure`, `seems to work`, `should work`, ..); whole phrases, English only, not in docs or tests |
| `debug-print-leftover` | opt-in | `print!`/`println!`/`eprint!`/`eprintln!` whose whole string is `here`/`got here`, starts with `DEBUG:`/`debug:`/`XXX:` or `[DEBUG]`, or is only a Debug placeholder (`{x:?}`); not tests, `examples/`, `benches/`, `>>> ` prompts |
| `partial-cmp-unwrap` | opt-in | `partial_cmp(..).unwrap()`/`expect`/`unwrap_or(Equal)` inside a `sort_by`/`max_by`-style comparator; use `total_cmp` or `cmp` |

Groups: **comments** (`comment-without-why`, `redundant-*`, `commented-out-code`, `todo-marker`, `deferral-phrase`, `narrative-comment`; in docs only unambiguous phrases count, in strings only "not yet implemented" and "in a real implementation"), **async** (`blocking-*`, `unanalyzable-macro`, `unresolved-glob`, `select-*`; test code is ignored), **errors** (`generic-error-message`, `drop-call-result`, `result-to-default`, `swallowed-error`, `flattened-error`, `opaque-error-type`), **tests** (`test-*`, `tautological-assert`, `masked-test-failure`, `assert-in-detached-task`, `fixed-temp-path`, `cfg-test-in-production`), **security** (`secret-in-debug`, `sql-format`), **names** (`short-ident`, `magic-number`, `const-named-after-value`, `version-suffix-ident`, `unused-underscore-param`, `bool-literal-arg`, `blanket-expect`), **slop** (`silenced-dead-code`, `step-comment`, `duplicate-fn-body`, `hedge-comment`, `debug-print-leftover`), **collections** (`partial-cmp-unwrap`).

## `lint-allow`

```rust
// lint-allow(swallowed-error): the socket is already closed, so there is nobody to tell
```

It covers exactly one line: its own when trailing code; otherwise the next line of code (for comment rules, the next non-blank line). The reason needs at least three words, two of them different from each other and from the words of the rule name. An allow with an unknown rule, a thin reason, or one that suppresses nothing is itself an error (`lint-allow`) and cannot be allowed. An allow for a rule that is switched off is ignored.

## Configuration: `deslopfy.toml` (workspace root; absent means defaults)

```toml
require-why-and-fix = true  # default; a custom rule with an empty `why` or `fix` is exit 2. `false` allows it

[rules]
magic-number = "on"          # opt-in rule on
narrative-comment = "off"    # default rule off; a core rule here is a config error

[paths]
exclude = ["benches/**", "src/generated/**"]   # globs (`*`, `**`, `?`); one that matches nothing is exit 2

[options.magic-number]
exempt-callees = ["Constraint", "mode"]        # literal arguments of these callees need no name

[options.secret-in-debug]
extra-field-words = ["sapisid"]                # more snake_case segments that mark a secret

[options.comment-without-why]
extra-why-words = ["perché", "giacché"]        # reason words of your language

[options.generic-error-message]
extra-generic-words = ["falhou", "erro"]       # words of your language that never say what failed

```

Unknown rules, tables or keys are exit 2 with the fix in the message. The internal name lists (fallible names, deferral phrases) are deliberately not configurable: a list you can edit is a list you can empty. All options are additive.

`require-why-and-fix` (top-level key, before any table; default `true`) makes every rule added through `run_with` carry a `why` and a `fix`: before linting, a custom rule whose `why` or `fix` is empty or blank stops the run with exit 2, naming the rule. With `false` the empty parts are allowed and left out of the output. Built-in rules always carry both.

## Baseline

`cargo deslopfy baseline` writes `deslopfy-baseline.toml` (generated, do not edit) with the finding count per file and rule. Afterwards `cargo deslopfy` stays quiet while a count is equal, reports every finding of a (file, rule) pair whose count grew, and fails with a request to regenerate when a count fell, so the debt can only shrink. A renamed file loses its entry and fails closed. Limit: swapping an old finding for a new one in the same file and rule passes.

## Recommended clippy lints alongside

These catch slop or hidden bugs too but are off by default (`pedantic`, `restriction` or `nursery`), so deslopfy does not repeat them:

- errors and panics: `map_err_ignore`, `let_underscore_must_use`, `unwrap_used`/`expect_used`/`panic`, `indexing_slicing`, `panic_in_result_fn`, `fallible_impl_from`, `unnecessary_wraps`;
- numbers and time: `cast_possible_truncation`, `cast_sign_loss`, `cast_possible_wrap`, `manual_midpoint`, `unchecked_time_subtraction`;
- leftovers: `dbg_macro`, `todo`, `unimplemented`, `print_stdout`/`print_stderr` in libraries, `exit` outside `main`;
- silencing: `allow_attributes`, `allow_attributes_without_reason`;
- tests: `should_panic_without_expect`, `assertions_on_result_states`, `ignore_without_reason`, `assertions_on_constants`, `eq_op`;
- unsafe: `undocumented_unsafe_blocks` (also covers `unsafe impl Send`);
- other: `wildcard_imports`, `iter_over_hash_type`, `non_std_lazy_statics`, `read_zero_byte_vec`, and rustc's `unreachable_pub`.

In `clippy.toml`, set `allow-unwrap-in-tests`, `allow-expect-in-tests` and `allow-panic-in-tests`.

## Your own rules

Implement `Check`, hand it to `cli::run_with`, and test it with `testing::check_fixtures`; your rules then show up in `rules`, `measure`, `deslopfy.toml` and `lint-allow` like the built-in ones. Name the binary `cargo-<name>` and it runs as `cargo <name>`, with usage and error messages naming that command.

A rule name is kebab-case (`unwrap-in-system`), not empty and not `lint-allow`, since it is written in `lint-allow(..)` and as a TOML key; reporting a rule your check does not declare in `rules()`, or a check that panics, stops the run with exit 2 and a message naming the rule and the file.

Every rule says **what** (the message you pass to `Findings::report`), **why** it matters and **how to fix** it (`RuleInfo::new(name, tier, summary, why, fix)`, one sentence each). A custom finding prints as `what; why; fix` on one line, e.g. ``src/lib.rs:2:5: [println-in-lib] `println!` in a library; a library that prints writes to the caller's stdout, which it cannot silence; return the text or log it so the caller decides``. A rule with an empty `why` or `fix` is exit 2 unless `require-why-and-fix = false`; `testing::check_fixtures` fails the same way, and `check_fixtures_with(dir, checks, Explanations::Optional)` is the opt-out for that setting.

```rust
use deslopfy::syntax::ast::{self, AstNode as _};
use deslopfy::{Check, Findings, RuleInfo, SourceFile, Tier};

static RULES: [RuleInfo; 1] = [RuleInfo::new(
    "println-in-lib",
    Tier::Default,
    "`println!` in `src/lib.rs`; return the text or log it",
    "a library that prints writes to the caller's stdout, which it cannot silence",
    "return the text or log it so the caller decides",
)];
struct NoPrintln;
impl Check for NoPrintln {
    fn rules(&self) -> &'static [RuleInfo] { &RULES }
    fn check(&self, file: &SourceFile<'_>, out: &mut Findings<'_>) {
        // walk file.tree(), call out.report(&node, "println-in-lib", "message")
    }
}
fn main() -> std::process::ExitCode { deslopfy::cli::run_with(vec![Box::new(NoPrintln)]) }
```

`SourceFile` exposes `path()`, `text()`, `tree()`, `uses()` (name resolution), `crate_facts()` and `options()`; `Findings::in_test` and the `attrs`/`flow` helpers cover test detection and dataflow.

- **Macro arms**: return `MacroArms::Read` from `Check::macro_arms` and `check` also runs on each `macro_rules!` arm rebuilt as a function body (`SourceFile::is_macro_arm()` tells which), with findings mapped into the macro; the built-in rules on errors, results, SQL, secrets, `select!` and tests use the same hook.
- **Crate facts**: `CrateFacts::function_returns_result(name, arity)`, `method_returns_result`, `functions_named`, `diverges`, `reads_clock`, `calls_failing_helper`, `defines_type`, `defines_module` and `owns` answer what the built-in rules ask about the rest of the crate.
- **Options**: an `[options.<your-rule>]` table in `deslopfy.toml` reaches your check as `file.options().custom("your-rule")`, a `toml::Table` (`deslopfy::toml` is the same version); a table for no declared rule is exit 2.

A fixture file uses `//@ rules: a, b`, `//@ config: <toml line>`, `//@ file: src/x.rs` (code before the first one is `src/lib.rs`) and `//~ rule` at the end of a line (`//~ rule: some words` also requires the message to contain `some words`); every rule needs a failing and a clean case. See `examples/custom_rule.rs`.

**The API is 0.x**: `deslopfy::syntax` re-exports a pinned `ra_ap_syntax`, which has no stable API, so updating it can break custom rules.

## Limits

No types: rules match by name, arity and `use`-resolved paths (a `Result` alias is invisible; `self`-only method graph for `blocking-transitive`). Comment rules understand English only, except `step-comment`, whose numbers and step labels work in several languages. Heuristics have false negatives by design; precision comes first.

License: MIT OR Apache-2.0.
