# AGENTS.md

Guidance for any AI agent working on `deslopfy` (Rust 2024), a deterministic linter for the slop and bug-prone choices rustc and clippy miss. The toolchain is pinned in `rust-toolchain.toml` (the MSRV, 1.98) and rustup picks it up; without rustup, `flake.nix` is a dev shell with that same toolchain: `nix develop -c <cmd>`, and `DESLOPFY_DEVSHELL=.` runs the pre-commit hook in it.

## Done means green

A change is done only when `.githooks/pre-commit` passes: `cargo fmt --all --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked`, rustdoc with `-D warnings`, and the dogfood run `cargo run --bin cargo-deslopfy -- deslopfy` with zero findings. Never loosen `Cargo.toml` `[lints]`, `clippy.toml`, `rustfmt.toml` or `deslopfy.toml` to make them pass, and never commit with `--no-verify`.

The repo lints itself with every rule on, opt-in ones included (`deslopfy.toml`). Suppress a finding only with `// lint-allow(rule): reason` on the line it is reported on, and only when justified; an allow that suppresses nothing is an error.

## Code policy

- Comments are rare and say only **why**; the how lives in names. When a comment rule fires, delete the comment or rename.
- No `unwrap`/`expect`/`panic`/indexing/slicing in production code (tests may use `unwrap`/`expect`/`panic`). No `#[allow]`; use `#[expect(lint, reason = "...")]` when truly justified.
- Errors are the typed `deslopfy::Error`, never `String` or `Box<dyn Error>`; a `map_err` keeps the source.
- Name numbers with a `const`; pass enums, not bare `true`/`false`.
- `mod_module_files` is denied: `src/lint.rs` + `src/lint/paths.rs`, never `mod.rs`.
- Every item reachable from the public API has a doc that says why, not what (`missing_docs` is deny). Use plain `pub` for module-internal items and `pub(crate)` only on methods of public types.
- A change to the extension API (`Check`, `SourceFile`, `Findings`, `Finding`, `CrateFacts`, `Options`, `RuleInfo`, `cli::run_with`, `flow`, `testing`) updates the signature block in the README's "Your own rules" and in `docs/custom-rules.mdx`: Context7 serves that block to agents, and without it they guess signatures.
- No new dependencies unless unavoidable: the set is `ra_ap_syntax` (pinned), `serde`, `serde_json`, `toml`.
- No types: a new rule cannot depend on type information. A rule that only works with types does not go into deslopfy; add a line to the typed-alternatives part of the README's "No type information (by design)" section (subsection 5) and of `docs/no-type-information.mdx` naming the clippy or dylint lint that covers that case.

## Module map

| File | Responsibility |
|---|---|
| `src/main.rs` | the `cargo-deslopfy` binary, one call into `cli::run_with` |
| `src/cli.rs` | `lint`, `measure`, `rules`, exit codes, `run_with(extra)` |
| `src/config.rs` | `deslopfy.toml`: rule switches, `paths.exclude`, the options |
| `src/diff.rs` | `--changed-since`: changed lines since the merge base from `git diff`, untracked files |
| `src/baseline.rs` | `cargo deslopfy baseline`: per-file, per-rule counts in `deslopfy-baseline.toml` and the stale check |
| `src/glob.rs` | `*`, `**`, `?` matcher for `paths.exclude` |
| `src/workspace.rs` | `cargo metadata` project model, file discovery, exclude guard |
| `src/rules.rs` | **the one rule table** (`RULES`): name, tier, summary, `why`, `fix`, comment flag; `Tier`, `RuleInfo` |
| `src/check.rs` | public extension point: `Check` trait, `MacroArms`, `SourceFile` |
| `src/lint.rs` | engine: `Findings`, `lint-allow`, config filtering, `Builtin` check wiring all rule modules |
| `src/lint/project.rs` | crate facts gathered across files, `Location` (crate and module of a file) |
| `src/lint/{paths,macros,attrs,flow,types}.rs` | name resolution, macro-body reparse, attributes and test detection, intra-function dataflow, receiver types |
| `src/lint/{comments,hygiene,dead,dupes,blocking,results,policy,security,select_timer,naming,magic,test_rules,collections}.rs`, `src/lint/blocking/tasks.rs` | the rules, grouped by area (`tasks.rs`: `http-no-timeout`, `ignored-task-result`, called from `blocking::check`) |
| `src/testing.rs` | public fixture harness (`check_fixtures`) |
| `src/error.rs` | `Error` |
| `tests/fixtures/*.rs` | rule fixtures; `tests/fixtures.rs` runs them; `tests/cli.rs` runs the binary |
| `examples/custom_rule.rs` | a project's own rule, tested by `cargo test` |
| `corpus/projects.toml` | the corpus: real projects pinned by commit |
| `corpus/expected/` | findings of the corpus (`<name>.txt`, `<name>.opt-in.txt`), regenerated only by the script or the CI artifact |
| `scripts/corpus.sh` | lints the corpus, compares with `corpus/expected/`; `--bless`, `--shard`, `--compare` |
| `docs/` | the Docs7 site (`docs.json` + one `.mdx` per README section); every README change goes to its page too |
| `context7.json` | how Context7 indexes the repo for agents: `docs/` and `corpus/` left out, and the rules it hands agents |

## Adding or changing a rule

1. Write the smallest fixture that fails **first** (`tests/fixtures/<area>.rs`): a missed finding gets a `//~ rule` line (`//~ rule: some words` also pins a word of the message, for a rule that words it by case), a false positive a line without one. A fixture that does not fail means the bug did not exist.
2. Add the rule to the table in `src/rules.rs` (tier is provisional and changes there only) and implement it in the area module, called from `Builtin::check` in `src/lint.rs`.
3. Every message says what is wrong, why it matters and how to fix it, in one line; the table entry repeats the why and the fix as separate sentences (`RuleInfo::why`/`fix`), which custom rules must also fill (`require-why-and-fix`).
4. Every rule needs one failing and one clean case; `check_fixtures` enforces it. Size a new rule on real code with `cargo deslopfy measure <rule>` before relying on it.
5. Run `scripts/corpus.sh` and review its diff in the PR: a rule change lands only with its corpus diff reviewed, and every finding that disappears must be a confirmed false positive, not a lost true finding. Approve with `scripts/corpus.sh --bless` or the `corpus-expected` artifact of the PR's run; `corpus/expected/` is never edited by hand.
6. Update the rule table and group section of `README.md` and `docs/rules.mdx`.
