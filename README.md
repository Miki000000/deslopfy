# deslopfy

Docs for coding agents (MCP): [context7.com/miki000000/deslopfy](https://context7.com/miki000000/deslopfy)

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
cargo deslopfy --format json   # the same findings as one JSON document (`findings`, `stale_baseline`, `files`, `disabled_core`)
cargo deslopfy --format github # the same findings as GitHub Actions `::error` annotations
cargo deslopfy --changed-since origin/main  # only findings on lines changed since the merge base with a git revision (git 2.30+; untracked files count whole)
cargo deslopfy measure <rule>  # findings of one rule by file and message, then its lint-allows
cargo deslopfy rules           # every rule with tier, on/off in this config, a summary, and indented `why:`/`fix:` lines
cargo deslopfy baseline        # record current counts in deslopfy-baseline.toml
cargo deslopfy --version       # also `-V`
```

## Documentation

The full documentation lives in [`docs/`](docs), published with Docs7:

- [Usage, output and exit codes](docs/index.mdx)
- [Tiers](docs/tiers.mdx) and [Rules](docs/rules.mdx)
- [`lint-allow`](docs/lint-allow.mdx), [Configuration](docs/configuration.mdx) and [Baseline](docs/baseline.mdx)
- [Using the rules well](docs/using-the-rules-well.mdx)
- [Your own rules](docs/custom-rules.mdx)
- [No type information (by design)](docs/no-type-information.mdx), [Corpus](docs/corpus.mdx) and [Limits](docs/limits.mdx)

License: MIT OR Apache-2.0.
