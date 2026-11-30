# Changelog

## Unreleased

### Changed (breaking)
- Custom checks are held to their contract: reporting a rule that no check declares in `rules()`, a check that panics (now exit 2 naming its rules and the file, not exit 101), and a rule name that is empty, not kebab-case or `lint-allow` are errors.
- `Options` is no longer `Eq` (it holds the TOML tables of custom rules).
- `Check` requires `Sync`: files are linted on all cores, which roughly halves the run on a large crate. A rule without interior mutability needs no change.
- `drop-call-result` reports `let _ = ..` and `let _x = ..` on `std::fs`/`std::io`/`tokio::fs` calls, `File::open` and the parsing calls of `result-to-default` (`let _ = fs::remove_file(..)`, until now only `fs::remove_file(..).ok();` was reported). Best-effort cleanup that may fail needs a `lint-allow` saying so, or a match on `NotFound`.
- One table of fallible library calls (`std_failure`) is read by `drop-call-result`, `swallowed-error` and `result-to-default`, so the three agree on which calls return a `Result`; `swallowed-error` still accepts `.parse().ok()`/`env::var(..).ok()` keeping the `Option`.
- A `lint-allow` reason needs two distinct words that are not the rule's name (`drop-call-result drop-call-result drop-call-result` is rejected).

### Added
- Custom rules: `Check::macro_arms` returning `MacroArms::Read` runs the check on each `macro_rules!` arm too (`SourceFile::is_macro_arm`); `CrateFacts::function_returns_result`, `method_returns_result`, `functions_named` and `diverges` are public; `[options.<custom-rule>]` tables reach the check through `Options::custom`, and `deslopfy::toml` is re-exported.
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

### Fixed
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
- `swallowed-error` skips lookups on a Bevy `Query` parameter (`single`, `get`, `get_mut`, `get_many`, ..), not on a `Query` of another crate such as sqlx.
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
