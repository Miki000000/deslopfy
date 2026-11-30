# Changelog

## 0.4.0

### Changed (breaking)
- Custom checks are held to their contract: reporting a rule that no check declares in `rules()`, a check that panics (now exit 2 naming its rules and the file, not exit 101), and a rule name that is empty, not kebab-case or `lint-allow` are errors.
- `Options` is no longer `Eq` (it holds the TOML tables of custom rules).
- `Check` requires `Sync`: files are linted on all cores, which roughly halves the run on a large crate. A rule without interior mutability needs no change.
- `drop-call-result` reports `let _ = ..` and `let _x = ..` on `std::fs`/`std::io`/`tokio::fs` calls, `File::open` and the parsing calls of `result-to-default` (`let _ = fs::remove_file(..)`, until now only `fs::remove_file(..).ok();` was reported). Best-effort cleanup that may fail needs a `lint-allow` saying so, or a match on `NotFound`.
- One table of fallible library calls (`std_failure`) is read by `drop-call-result`, `swallowed-error` and `result-to-default`, so the three agree on which calls return a `Result`; `swallowed-error` still accepts `.parse().ok()`/`env::var(..).ok()` keeping the `Option`.
- A `lint-allow` reason needs two distinct words that are not the rule's name (`drop-call-result drop-call-result drop-call-result` is rejected).
- `test-without-assertion` reports only a test where nothing can fail (empty, literals, bindings, prints). A test that runs code but fails only if that code panics is the new `smoke-test` rule (default); move a `lint-allow(test-without-assertion)` on such a test to `smoke-test`.
- `drop-call-result` no longer reports channel sends (`send`, `try_send`) by default; `[options.drop-call-result] channel-sends = true` brings them back (a crate whose own `send`/`try_send` returns a `Result` is still reported). In `drop(..)` it reports only calls known to return a `Result`: the "any unknown call" fallback and the infallible list are gone, a crate function counts only when every definition of that name and arity returns a `Result`, `clone`, `from`, `into`, `as_ref`, `to_owned` are never reported, and `let _: T = call` with a non-`Result` type is not.
- `result-to-default` no longer reports a plain `std::env::var` default (`.ok().unwrap_or_else(..)`, `.unwrap_or_default()`), only one whose chain parses the value; the separate "error is logged" message is gone. `swallowed-error` skips test code.
- `swallowed-error` no longer has a built-in exemption for lookups on a `Query` parameter (`let Ok(x) = query.single() else { return }`); they are reported like any other discarded error. Use `lint-allow`, a custom rule, or turn the rule off.
- `todo-marker` no longer reports a `TODO`/`FIXME`/`XXX`/`HACK` with an issue reference: `#<n>` in the comment (`TODO(#1138)`), or `/issues/<n>` / `/pull/<n>` in the comment or in the `//` comment right below. `TODO(name)` is still reported.
- `bool-literal-arg` reports one finding per call (at its first bare bool), naming the bool parameters (`run(_, false, true)`), and skips test code by default (`[options.bool-literal-arg] skip-tests = false` restores it).
- `secret-in-debug`: a bare `token`/`*_token` field is reported only with a qualifier (`auth`, `access`, `api`, `refresh`, `session`, `bearer`, `csrf`) or a text/bytes type; `token_url` is no longer a secret name. Fields of type `bool`, integers, floats, `Duration`, `Instant`, `SystemTime`, syn tokens, and fields hidden by `#[debug(skip)]`, `#[debug("..")]`, `#[derivative(Debug = "ignore")]` or `#[educe(Debug(ignore))]` are skipped.
- `sql-format` skips `AssertSqlSafe(format!(..))`, wrappers from `[options.sql-format] trusted-wrappers`, and test code.
- Custom rules declare their options: `RuleInfo` has a new `options` field (`RuleInfo::with_options`); a rule that declares none takes no `[options.<rule>]` table, and undeclared keys or wrong types are config errors (exit 2). `lint::first_syntax_error` takes the `Parse` and the text (internal module); `Project::file` takes a `SourceRef`.
- Fixture-harness problems read `file.rs:3 (src/lib.rs:2): ...` (fixture line, then section line); a `//@ foo:` line that is not a directive is a problem.
- All files under one package's `tests/` are one crate: helpers in `tests/common/mod.rs` are visible to every test file.
- The summary line is `<name>: N violation(s) in K of M file(s)` (K files with findings, M checked); every line the CLI prefixes with the tool name uses the binary's name.
- `--changed-since <rev>` compares against the merge base (`git diff --merge-base`, git 2.30+), so lines only the base branch changed are not "changed".
- Public API: `deslopfy::Error` gains a `Baseline` variant; `workspace::Workspace` gains `unreadable`, and `workspace::exclude` became `Workspace::exclude`.

### Added
- Custom rules: `Check::macro_arms` returning `MacroArms::Read` runs the check on each `macro_rules!` arm too (`SourceFile::is_macro_arm`); `CrateFacts::function_returns_result`, `method_returns_result`, `functions_named` and `diverges` are public; `[options.<custom-rule>]` tables reach the check through `Options::custom`, and `deslopfy::toml` is re-exported.
- Options `[options.redundant-comment] skip-tests` (default `true`: comments in test code, mostly labels of test data, are not reported) and `[options.blanket-expect] skip-tests` (default `false`).
- Custom rules can exempt findings of other rules: `Check::exempts(file, finding)` (default: never) is asked before `lint-allow` for every default and opt-in finding, never for core rules, so a project states its own expected cases in its binary instead of the core knowing any framework. With it come `Finding` (`rule()`, `token(file)`), `flow::declared_type(name, at)` (the type a parameter or typed `let` was declared with), `testing::check_fixtures_with_builtin` (fixtures run next to the built-in rules; only your rules need a failing and a clean case) and `examples/exempt_rule.rs`.
- A custom binary named `cargo-<name>` runs as `cargo <name>`: the subcommand argument cargo passes is dropped, and usage and error messages name `cargo <name>` instead of `cargo deslopfy`.
- The arms of a `macro_rules!` are linted: each is rebuilt as a function body (`$name` as `name`, `$crate` as `crate`, a repetition written once, the `use` items around the macro in scope) and read by the rules on errors and results, `sql-format`, `secret-in-debug`, the `select!` rules and the test rules; findings point into the macro. Arms that build a pattern or a type, and macros of test code, are skipped; naming, comment and dead-code rules do not run on them.
- `--format json` prints one JSON document: `findings` (`path`, `line`, `column`, `rule`, `message`), `stale_baseline` and `files`.
- `--changed-since <rev>` reports only findings on lines added or changed since a git revision (working tree included; untracked files count as new), so a pull request is held to the rules on its own lines.
- `comment-without-why` knows the reason words of Portuguese and Spanish (`porque`, `pois`, `senão`), French (`parce`, `puisque`, `sinon`) and German (`weil`, `sonst`) without `extra-why-words`.
- A file that parses only as edition 2021 (`mod gen;`) is read as 2021 instead of being reported as a syntax error.
- A file the parser cannot read whole gets a warning on stderr naming its first syntax error; it is still linted as far as it parses.
- `sql-format` reads keywords in any case (`format!("select * from users where name = '{}'", user)`); outside upper case the text must also hold a `where`, `values`, `join`, `limit`, `order`, `group`, `having`, `returning`, `*` or `=`, so UI text stays unreported.
- `narrative-comment` reports `to fix the bug` anywhere in a comment and a comment that opens with an edit: `Added this`/`Added it`/`Added to fix`, `Changed from`/`Changed this`, `Updated to use`/`Updated this`, `Fixed the bug`/`Fixed a bug`, `Refactored`, `Moved from`/`Moved here` (not in docs).
- `redundant-comment` reads `*`, `+`, `-`, `/` and `%` as words (`// multiply base by mult` over `base * mult`).
- `tautological-assert` reports an `assert!`/`debug_assert!` whose condition is always true (`x || true`, `!(x && false)`, `assert!(true)`).
- `result-to-default` reports parsing calls that fail on bad input: `str::parse` (`s.parse::<u16>().unwrap_or(8080)`; an inferred `parse()` only when the crate has no `parse()` of its own), `std::env::var`, `T::from_str`/`from_str_radix` and the `from_*` functions of `serde_json`, `toml` and `serde_yaml`. `.parse().ok()` that keeps the `Option` stays unreported.
- `result-to-default` reports `match call { Ok(v) => v, Err(_) => 0 }` (also through a `let` bound to the call) when the `Err` arm is a literal, a constant or binding, an empty constructor (`new`, `default`, `empty`) or `vec![]`; `Err(_) => Default::default()` stays with `swallowed-error`, and an arm that binds the error, returns, panics or calls `unreachable_unchecked()` is not reported.
- `smoke-test` (default): a test with no failure point whose body calls a function, method or non-print/format macro; it carries the "say it is a smoke test in a `lint-allow`" advice.
- `sleep-in-test` (opt-in): `std::thread::sleep` / `tokio::time::sleep` (resolved through `use`) in test code.
- `if-let-ok-without-else` (opt-in) and `log-without-cause` (opt-in), for the error handling of `Result`s.
- `shell-format` (opt-in): `Command::new("sh"|"bash"|"zsh"|"cmd"|"powershell")` with `-c`/`/C`/`-Command` and a `format!` argument that interpolates. `hardcoded-secret` (opt-in): a literal (also via `.to_string()`/`.into()`/`.to_owned()`/`String::from`) given to a secret-named const, static, let or struct field outside tests.
- `http-no-timeout` (opt-in): `reqwest::Client::new()`, `reqwest::get`, their `blocking` forms and a `Client::builder()` / `ClientBuilder::new()` chain that reaches `.build()` without `.timeout(..)`, `.connect_timeout(..)` or `.read_timeout(..)`; not in test code. `ignored-task-result` (opt-in): `tokio::spawn(async { .. ? })` as a statement, and `let _ = handle.await;` / `let _ = handle.join();` on a spawn call or a binding initialized by one; not in test code.
- `secret-in-debug` reports a one-field tuple struct over text/bytes deriving `Debug` whose type name says secret (`Password`, `ApiKey`, `SecretKey`, `AuthToken`); `sql-format` reports fragments such as `format!(" AND name = '{}'", name)`.
- `deferral-phrase` in `//` comments: `in production you would`, `in a real application`, `for demonstration purposes`, `omitted for brevity`, `rest of the code`, `your code here`, `implementation goes here`.
- Test attributes `#[rstest]`, `#[test_case(..)]`, `#[wasm_bindgen_test]`, `#[quickcheck]`, `#[proptest]` mark tests (last path segment).
- `OptionKind` (bool, integer, string, list of strings) and `RuleInfo::with_options` declare a custom rule's options; `#[cfg(test)] mod x;` (any test attribute) makes `x.rs`, `x/mod.rs` and `x/**` test code.
- `--version` / `-V`; `--format github` (`::error file=,line=,col=,title=::msg` annotations); JSON findings carry `why` and `fix`; a CI workflow.

### Fixed
- A `.rs` file that is not Rust source (it holds an ESC character, or its first syntax error is on line 1) is skipped with one warning and yields no findings; a syntax error on a later line keeps the old warning and the findings.
- `drop-call-result` and the other `Result` rules: an awaited `recv()` (the async channel one returns an `Option`) counts only on a receiver known to be a type of the crate whose `recv` returns a `Result`; a blocking `recv()` is unchanged. With `channel-sends` off, a crate `send` that returns a `Result` makes a dropped send reportable only on `self` or a known crate receiver, in both forms (`let _ = tx.send(..)` and `tx.send(..).ok();`).
- `log-without-cause`: `Err(_req)` (an underscore name other than `_`, `_e`, `_err`, `_error`) is not reported, the payload is not an error.
- `deferral-phrase`: the phrases that elide code on purpose (`for demonstration purposes`, `in a real application`, `omitted for brevity`, `in production you would`, `rest of the code`, `your code here`, `implementation goes here`) are not reported under an `examples/` directory.
- `blanket-expect`: an inner `#![allow(dead_code)]` is spared in a module shared by integration tests (a subdirectory of `tests/`), and compile-test inputs (`fail`, `pass` or `ui` directory under `tests/`) are skipped.
- `redundant-comment`: a comment with no letter in it (`// 11`) and pseudo-code that `commented-out-code` spares (`// r[p2] = p1`) are not reported.
- `bool-literal-arg`: the message agrees in number (`a bare bool (..) that hides what it means`, `bare bools (..) that hide what they mean`).
- The fixture harness dropped every line before the first `//@ file:`, so a fixture without that line tested nothing and passed; that code is now `src/lib.rs`.
- An offset past the end of the file is reported on its last line instead of a line the file does not have.
- `--changed-since` saw no change in a file whose path git quotes (`src/ação/mod.rs`, printed as `"src/a\303\247..."`), nor in any tracked file when `diff.noprefix` or `diff.mnemonicPrefix` is set: deslopfy now passes `core.quotePath=false` and its own `a/`/`b/` prefixes, decodes quoted paths, drops the TAB git puts after a path with a space (`src/sp ace.rs`), and reads untracked files NUL-separated.
- The table of fallible library calls counts only free functions of `std::io`, `std::fs`, `tokio::fs` and `dunce`, without the handles (`stdin`, `stdout`, `stderr`, `sink`, `empty`, `repeat`, `dunce::simplified`): `let _ = io::stdin()`, `io::BufReader::new(f)`, `io::Error::other(..)`, `fs::OpenOptions::new()` and `fs::Permissions::from(..)` are not `Result`s.
- `result-to-default` counts a negative literal (`Err(_) => -1`) as a made-up default.
- `select-timer-reset` reports `sleep_until(deadline())` when every crate function of that name reads the clock (`now()`); a getter of a stored deadline stays unreported.
- An always-true `assert!` (`x || true`) is reported once, by `tautological-assert`; `test-without-assertion` no longer reports the same test again.
- `test-without-assertion` trusts a helper called by an unqualified name when every crate function of that name can fail (two `test_case`/`check` helpers in different files used to make every caller a finding), reads `should_panic` inside `cfg_attr`, counts `trybuild::TestCases`, does not count an assert in a loop over an empty literal (`for _ in vec![]`), and its message no longer claims a smoke test cannot fail.
- `bool-literal-arg` skips one-`bool` setter methods named for their property (`.line_number(true)` on `fn line_number(&mut self, yes: bool)`), and its message names the parameter instead of always suggesting `Direction::Forward`.
- `select-timer-reset` skips `sleep_until`/`timeout_at` on a deadline fixed before the loop; it still reports one computed from `now()` on each pass.
- `result-to-default` and `drop-call-result` no longer trust a crate method named like a std one (`get`, `first`, `pop`, `find`, ..) when the receiver is not `self` or of a known crate type: `map.get(k).map(..).unwrap_or(0)` on a `HashMap` is an `Option`.
- `narrative-comment` reads `previously` as history only when the comment opens with it or says `this/it/we previously`, not in `a value previously associated with the key`.
- `deferral-phrase` in docs reports "not yet implemented" only when a sentence opens with it (optionally after `this is`/`it is currently`), not when a doc describes commands another system does not implement.
- `cargo test` passes on a clean clone: the CLI tests build the `custom_rule` example with `cargo run` instead of expecting its binary in `target/`.
- `rust-version` is 1.98, what the pinned `ra_ap_syntax` needs; `rust-toolchain.toml` pins it and the pre-commit hook no longer needs a nix shell at a fixed path (`DESLOPFY_DEVSHELL` still selects one).
- `test-without-assertion`/`smoke-test` trust calls named `assert*`, `check*`, `verify*`, `expect_*` (`checked_*` excluded; when the crate defines a function of that name, crate facts decide), `trycmd::TestCases`, helpers bound to a local, crate `macro_rules!` that can fail, macros named like those from other crates, `ensure!`/`bail!` in a `Result` test, and helpers defined in `tests/common/mod.rs`.
- `test-cannot-fail`: an extra conditional assert is no longer reported when the test has a failure point that always runs outside branches; an early `return` right after a `println!`/`eprintln!` saying `skip` is the skip idiom.
- `result-to-default` and `drop-call-result`: `write` counts as fallible only with an argument (`RwLock::write()`); `unwrap_or_else`/`map_or_else` whose fallback receives the error is not reported (except after `.ok()`); `T::from_str(..)` is not fallible when the crate's own `from_str` of that arity does not return a `Result`. `generic-error-message` no longer says "printed literally" for strings inside any macro.
- `redundant-comment` and `comment-without-why` skip argument-name comments (`/* wanter = */ false`) and a comment that is the only content of a `{ }` block; `redundant-comment` also skips a comment with no word left to compare. `commented-out-code` skips pseudo-code with an index (`// r[p3] = r[p1] + r[p2]`), complexity notes (`// O(n^2)`) and examples led by `e.g.`/`i.e.`.
- `bool-literal-arg` ignores a literal with a block name comment and no longer flags `insert`, `push`, `push_back`, `push_front`, `resize`, `send`, `try_send`, `set`, `store`, `replace`, `swap`, `fill`, `extend`, `contains` unless the receiver is `self` or a crate type.
- `blanket-expect` suggests `#[allow(lint)]` with a comment when the package MSRV is below 1.81, points a crate-root `#![allow]` to the `[lints]` table of `Cargo.toml`, and skips an attribute or lint that has a comment above, at its end, or after it inside the parentheses.
- `deferral-phrase`: `stub`/`placeholder`/`dummy` count only when they say the code itself is one (the word opens the comment or follows `this is a`, and ends it or is followed by `until`, `for`, `to`, `data`, `value(s)`, `implementation`, `code`). `narrative-comment`: `fixed:` only as the label opening a `//` comment, never in docs; `no longer`, `this/it/we previously`, `changed to`, `now uses` only when a `//` comment opens with them; `as requested by ..` is not history. `version-suffix-ident`: `_v4`/`_v6` are address families.
- `duplicate-fn-body` and the `_name` case of `silenced-dead-code` report on the item's name line, so a `lint-allow` above a documented or attributed item matches.
- `blocking-in-async`/`blocking-fs-probe`/`blocking-transitive` skip closures passed to `block_in_place`, `block` and `unblock`; `blocking-fs-probe` reports `.metadata()` only on a receiver that looks like a path, and not `.is_dir()`/`.is_file()`/`.is_symlink()` on a `Metadata`/`FileType` binding; `blocking-transitive` no longer lets `reqwest::Client::new()` inherit the chain of the crate's own `Client::new`.
- `select-timer-reset` is not reported when every other arm ends in `break`/`return`. `flattened-error` skips a closure whose only formatting is inside a logging macro.
- A `lint-allow` above `#[test]`, `#[derive]` or any attribute covers the attributes down to the item's first line, so it reaches findings reported on the item's name; "suppresses nothing" uses the same range.
- A panicking custom check prints only the clean error (with `file:line` of the panic); the default hook and backtrace return when `RUST_BACKTRACE` is set.
- A non-UTF-8 `.rs` file no longer aborts the run: it is skipped with a stderr warning, and `paths.exclude` is applied before files are read. A malformed `deslopfy-baseline.toml` names itself and says to run `cargo deslopfy baseline`; a failed JSON report write is reported as an output-stream I/O error.

## 0.3.0

### Changed (breaking)
- `swallowed-error`, `drop-call-result`, `blocking-in-async` and `blocking-transitive` moved from core to default: `[rules] name = "off"` now turns them off.
- `result-to-default` keeps only real defaults (`unwrap_or*`, `map_or*`, also after `.ok()`). An `.ok()` that keeps the `Option` is now reported by `swallowed-error`, and `x.ok();` as a statement by `drop-call-result`; move any `lint-allow(result-to-default)` on those lines to the new rule.
- A fallback to the call's own input after a normalizing call (`canonicalize(&p).unwrap_or(p)`, also `read_link`, `resolve_symlink`, `decode`, `unescape`, `normalize` and crate functions with a normalizing name (`canonical`, `normaliz`, `resolv`, `clean`, `expand`, `unescape`, `decode`) whose first parameter has the type of their `Ok`) moves from `result-to-default` to `swallowed-error`; `x.unwrap_or_default();` and `x.unwrap_or(());` as statements move to `drop-call-result`. In both cases move the `lint-allow` to the new rule.

### Added
- `debug-print-leftover` (opt-in): a print macro whose string is only a marker (`here`, `got here`), a labelled debug line (`DEBUG:`, `[DEBUG]`, `XXX:`) or a bare Debug placeholder (`{x:?}`), outside tests, `examples/` and `benches/`; a bare Debug dump inside an `if`, `match` arm or `let .. else` is exempt.
- `hedge-comment` (opt-in): a `//` comment that doubts its own code (`i think`, `hopefully`, `not sure`, `seems to work`, `probably works`, `might not work`, `fingers crossed`, `should work`); not in docs, tests or `tests/`, and `should work with/around/on/in/as/offline` is a requirement, not a hedge.
- `generic-error-message` (opt-in): an error message made only of words that never say what failed, in `Err(..)`, `anyhow!`/`bail!`/`eyre!`, `.context`, `#[error]`, `.expect` and `panic!` outside tests. It is a floor, not a judgement: one specific word makes a message pass. It also reports an empty message, and a `{path}` placeholder in `.context`, `.expect` or `Err(..)`, which print it literally. `[options.generic-error-message] extra-generic-words` adds words of your language.
- `duplicate-fn-body` (default, promoted after 25 reviewed findings with no false positive): a function whose body is another function's of the crate once locals and parameters are renamed (at least 40 tokens, strings and numbers compared as written). The finding is on the later copy and names the first; copies in two trait impls get a message that suggests a generic or a macro.
- `step-comment` (opt-in): two `//` comments of one function numbered in sequence with code between them (`// 1.`, `// 2)`, `// Step 3:`, or a step label from a closed list: step, passo, etapa, paso, fase, phase, stage, schritt, étape, the same along the sequence); a block of comments that lays out a plan, a number like `1.5`, and references to a spec (`RFC`, `§`, `step N of`) are exempt.
- `silenced-dead-code` (opt-in): `allow`/`expect` of `dead_code` or an `unused_*` lint, a `cfg_attr` that silences it in one build only (the message says to put `#[cfg(not(C))]` on the item), or an item named with a leading `_`. Only lints that mean unused code count (`unused_imports`, `unused_variables`, ..., not `unused_must_use`); extern blocks, `#[used]`/`#[link_section]`, `#[doc(hidden)]` items, reachable `pub` items and `include!` modules are exempt, and a name shared by two functions gets the neutral message. For an enum variant, only a construction counts as use (a variant that is only matched is reported as never constructed). For a field, only a read counts as use (`x.name` not on the left of `=`, or a pattern): a field that is only filled in a struct literal is reported as never read. The message comes from how the item is used: the allow suppresses nothing (the item is used in production code, or is `pub` and reachable from a library root, or a `#[macro_use]` crate whose macros are called), the item is only used by tests (`#[cfg(test)]`), its module is compiled twice (lib and bin) and the bin never uses it, a method whose name may be std's gets a neutral message, or the item is dead.
- Fixture harness: `//~ rule: some words` requires the finding's message to contain the text, so a rule that words its message by case can be tested per case (a line without `:` still checks only the rule).
- `partial-cmp-unwrap` (opt-in): `partial_cmp(..)` with `unwrap`/`expect` or a constant fallback inside a `sort_by`, `max_by`-style comparator; use `total_cmp` or `cmp`.

### Fixed
- `fixed-temp-path` counts `tempfile` as a marker only as the crate in a path (`tempfile::tempdir()`), not a user's own `tempfile()` helper.
- `deferral-phrase` reads only the reason of a `lint-allow` comment, not the rule name in it.
- `result-to-default` skips `unwrap_or_else` closures that never return (`process::exit`, `process::abort`, `panic!`, a `-> !` function).
- `result-to-default` and the `.ok()` check skip `benches/` and `build.rs` outside `src/` (`src/build.rs` and `src/cmd/build.rs` are still linted).
- `result-to-default` has a second message when the closure logs its error, since the value is still made up but the failure leaves a trace.
- `drop-call-result` spares an `unwrap_or_else` statement that exits, panics or logs.
- `drop-call-result` no longer reads `collect()` into a `Vec` as a `Result`.
- `fixed-temp-path` skips names that differ on every run (`new_v4`/`new_v7`, `as_nanos`, `tempfile`/`tempdir`/`TempDir`, or a counter together with `process::id()`), counting a marker only when it is called or a path segment, never a variable or text in a string; it gives a truthful message for a name used by a single test, which also says concurrent runs collide.
- `blocking-in-async` and `blocking-transitive` skip an async entry point (`main.rs`, `src/bin/`, or `#[tokio::main]`-style) before its first `.await`, `select!`/`join!` or spawn; loops that spawn or await, closures and `async` blocks are not startup.
- `test-without-assertion` follows a crate helper that can itself fail, by owner (`Type::new`) and through other helpers; a call to a function that cannot fail still leaves the test empty.

## 0.2.0

### Changed (breaking)
- `RuleInfo` has new `why` and `fix` fields and `RuleInfo::new` takes them: `new(name, tier, summary, why, fix)`. Built-in rules fill them; custom rules must.
- A custom rule's finding prints as `what; why; fix` on one line (the message you pass to `Findings::report` is the *what*).
- `cargo deslopfy rules` lists `why:` and `fix:` under each rule.

### Added
- `require-why-and-fix` in `deslopfy.toml` (default `true`): a custom rule with an empty `why` or `fix` is exit 2; `false` allows it and the output omits the empty parts.
- `testing::check_fixtures` reports a rule with an empty `why` or `fix`; `testing::check_fixtures_with(.., Explanations::Optional)` turns that off.

## 0.1.0

First release.
