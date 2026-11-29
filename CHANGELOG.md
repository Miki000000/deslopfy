# Changelog

## Unreleased

### Changed (breaking)
- `swallowed-error`, `drop-call-result`, `blocking-in-async` and `blocking-transitive` moved from core to default: `[rules] name = "off"` now turns them off.
- `result-to-default` keeps only real defaults (`unwrap_or*`, `map_or*`, also after `.ok()`). An `.ok()` that keeps the `Option` is now reported by `swallowed-error`, and `x.ok();` as a statement by `drop-call-result`; move any `lint-allow(result-to-default)` on those lines to the new rule.

### Added
- `silenced-dead-code` (opt-in): `allow`/`expect` of `dead_code` or an `unused_*` lint, a `cfg_attr` that silences it in one build only, or an item named with a leading `_`. The message tells a `pub` item reachable from the crate root (the allow suppresses nothing), an item only tests use (`#[cfg(test)]`) and a dead one.
- `placeholder-literal` (opt-in): a string of placeholder text (`your-api-key-here`, `changeme`, `lorem ipsum`) or one that is only a reserved `example.com`/`.org`/`.net` URL; tests, `examples/`, docs and clap `help`/`about` are exempt.
- `chat-residue` (opt-in): a comment that is the chat assistant talking (`here's the updated`, `let me`, `i've added`); whole phrases at the start of a comment line, a narrower list in docs. `[options.chat-residue] extra-phrases` adds phrases of your language (compared with Unicode lowercasing).
- Fixture harness: `//~ rule: some words` requires the finding's message to contain the text, so a rule that words its message by case can be tested per case (a line without `:` still checks only the rule).
- `partial-cmp-unwrap` (opt-in): `partial_cmp(..)` with `unwrap`/`expect` or a constant fallback inside a `sort_by`, `max_by`-style comparator; use `total_cmp` or `cmp`.

### Fixed
- `deferral-phrase` reads only the reason of a `lint-allow` comment, not the rule name in it (`lint-allow(placeholder-literal)` is not deferred work).
- `result-to-default` skips `unwrap_or_else` closures that never return (`process::exit`, `panic!`, a `-> !` function).
- `result-to-default` and the `.ok()` check skip `benches/` and `build.rs`.
- `drop-call-result` no longer reads `collect()` into a `Vec` as a `Result`.
- `fixed-temp-path` skips names that differ on every call (`Uuid`, nanos, a counter, `tempfile`) and gives a truthful message for a name used by a single test.
- `swallowed-error` skips lookups on a Bevy `Query` parameter (`query.single()`, `query.get_mut(e)`).
- `blocking-in-async` and `blocking-transitive` skip an async `main` before its first `.await` or spawn.
- `test-without-assertion` follows a crate helper that can itself fail.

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
