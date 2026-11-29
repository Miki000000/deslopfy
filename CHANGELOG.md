# Changelog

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
