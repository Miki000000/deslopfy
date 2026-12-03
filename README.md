# deslopfy

Docs for coding agents (MCP): [context7.com/miki000000/deslopfy](https://context7.com/miki000000/deslopfy)

A deterministic linter for the slop and bug-prone choices that `rustc` and `clippy` do not catch: comments that narrate instead of explain, tests that cannot fail, errors that vanish, copy-pasted function bodies, warnings silenced instead of fixed, blocking calls in async code, secrets in `Debug`, SQL built by `format!`.

It parses with `ra_ap_syntax` (edition 2024, pinned) and resolves names only through `use` items. There are no types, so every result is reproducible and every message says what is wrong, why it matters and how to fix it, in one line. Clippy covers what needs types; deslopfy covers what name- and structure-level checks can.

![Plausible AI-written Rust that compiles, passes clippy and its test, and still hides four bugs; deslopfy reports five findings, and the fixed version has none](assets/demo.png)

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

Output is `file:line:column: [rule] message`, then `deslopfy: N violation(s) in K of M file(s)` (K files with findings, M checked). JSON findings also carry `why` and `fix`. Exit codes: **0** clean, **1** findings (or a stale baseline), **2** usage or configuration error (unknown rule, bad `deslopfy.toml`, a dead `paths.exclude` glob, not in a cargo workspace). `measure` runs a rule even if it is off, so you can size it before turning it on. A file that does not parse (as edition 2024, or 2021 for older code) gets a warning on stderr naming its first syntax error; a `.rs` file that is not Rust source (a syntax error on its first line, or anywhere in a file that holds terminal escape codes) is skipped with a warning and yields no findings; a file that is not UTF-8 is skipped with a warning (list it in `paths.exclude`, which is applied before files are read). Files are linted on all cores. The arms of `macro_rules!` are linted too, for the rules on errors and results, SQL, secrets, `select!` and tests.

Files are the `src/`, `tests/`, `benches/`, `examples/` and `build.rs` of every workspace member (`cargo metadata`), skipping `target/`. `src/` is one crate (library and binaries together, `src/bin/*` roots of their own); each file in `benches/` and `examples/` is its own crate, and all of a package's `tests/` are one crate, so a helper in `tests/common/mod.rs` is found from every test file. Files under `tests/` count as test code, and so does the file of a `#[cfg(test)] mod name;`. Limits: `#[path]` and manifest target paths outside those directories are not followed.

## Tiers

| Tier | Meaning |
|---|---|
| core | on; the set the tool recommends never turning off. Only the explicit `[rules] name = { off = "<reason>" }` turns one off (a plain `"off"` is a config error); a per-line `lint-allow` works as for any rule |
| default | on; `[rules] name = "off"` turns it off |
| opt-in | off; `[rules] name = "on"` turns it on |

A core rule that the config turns off never goes quiet: every run prints `deslopfy: warning: core rule <name> is off (deslopfy.toml): <reason>` on stderr (`(no reason given)` for an empty reason), `--format github` adds a `::warning::` line, `--format json` lists it under `disabled_core`, and `cargo deslopfy rules` shows it as `core  off (configured)`. The exit code does not change.

There is no `warn` level: a finding fails the run. Adopt in existing code with the baseline below.

A tier is earned by measurement, not argument. Every new rule ships opt-in and is run on real code: crates from the registry, small open-source applications (CLI, web, TUI, GUI, games) and code written by AI models for set tasks. Each finding is read by hand and counts as a false positive when its message is not true of that code. A rule becomes default when its findings are almost all true and core only with no false positive at all. A rule with no real finding anywhere is removed, however plausible it looks. The corpus that CI measures every rule change on is described in [Corpus](#corpus).

Which default and opt-in rules are worth having depends on the project and its stack: review both lists (`cargo deslopfy rules`) and switch rules off or on to fit yours.

## No type information (by design)

### 1. The decision

deslopfy reads only syntax: it has no type checker, and that will not change.

### 2. Why

- **Speed.** It runs without compiling the project. It reads 22 real projects in about 30 seconds, so it can run on every commit, in a pre-commit hook or inside an agent loop.
- **No build, no network.** It needs only `cargo metadata --no-deps`. It downloads and compiles no dependency, so it works in a lean CI, offline, and in projects whose dependencies are heavy or broken.
- **Works on code that does not compile.** A file with a syntax error is read as far as it parses. Code in the middle of a refactor, or written by an agent before it compiles, is still analysed.
- **No nightly toolchain.** A typed lint (clippy, dylint) needs the compiler's toolchain and breaks with each new version; deslopfy pins only the parser.
- **A simple API for your own rules.** A rule is a function over the syntax tree, with none of rustc's internal structures.
- **Deterministic.** The result does not depend on enabled features, the target or the resolved dependency versions.

### 3. What it means in practice

The blind spots. Each snippet is a fixture (`tests/fixtures/no_type_information.rs`) that CI runs: the first form is reported, the second is not.

- **A `Result` under another name.** A function counts as returning a `Result` when its return type mentions the name `Result`, so `Result<T>`, `io::Result<T>`, `anyhow::Result<T>` and a crate's own `type Result<T> = ..` all count. An alias with another name does not:

  ```rust
  type Res = Result<(), Failure>;
  fn load_plain() -> Result<(), Failure> { Ok(()) }
  fn load_aliased() -> Res { Ok(()) }

  let _ = load_plain();   // drop-call-result
  let _ = load_aliased(); // not reported
  ```

- **Inferred types.** A `let` without annotation is followed back to its initializer (`let r = save(); drop(r);` is judged by `save`), and `save` is known only when it is the crate's own, or in the table of known library calls. The type of a method receiver is known only from an annotation, from `self.field` or from `Type::ctor(..)`, not from what a function returns:

  ```rust
  fn annotated_receiver(handle: Handle) {
      let _ = handle.send(1); // drop-call-result
  }
  fn inferred_receiver() {
      let handle = make_handle();
      let _ = handle.send(1); // not reported
  }
  ```

  The receiver decides here because a dropped channel `send` is an idiom, so `send` is reported only on a receiver known to be a crate type; the same holds for the method names std also has (`get`, `pop`, `find`, ..).

- **Methods by name.** A method is tied to a type by its name and number of arguments. Where two types have a method of the same name, the crate fact is true only when every definition agrees (`Result` everywhere), so a call is reported only when it cannot mean the other one. That cuts false positives and costs findings:

  ```rust
  impl Disk  { fn persist(&self, key: u8) -> Result<(), Failure> { .. } }
  impl Disk  { fn store(&self, key: u8)   -> Result<(), Failure> { .. } }
  impl Cache { fn store(&self, key: u8) {} }

  let _ = disk.persist(1); // drop-call-result
  let _ = disk.store(1);   // not reported: `Cache::store` has no `Result`
  ```

  A call through `dyn Trait` or a generic is resolved the same way, by method name only.

- **Dependencies.** Functions and types of other crates are opaque, except the built-in tables: `std::fs`, `std::io`, `File::open`/`create`, `std::thread::Builder`, `std::env::var`, `std::process::Command`, `std::net` and `std::sync::Barrier` in the std; `tokio::fs`; `reqwest` clients; `serde_json`, `toml` and `serde_yaml` deserializers; `dunce`:

  ```rust
  let _ = std::fs::remove_file("a");           // drop-call-result
  let _ = fs_extra::remove_items(&["a"]);      // not reported
  ```

- **Macros.** The `macro_rules!` of the crate is read: each arm is checked once, as the function body it writes, at the definition, not at each call. Calls of other macros are not expanded: `select!`, `join!` and macro arguments written as a list of expressions (`format!`, `assert!`, `vec!` and the like) are read by the blocking, magic-number, security, `select!` and test rules, and a statement inside any other macro is not read. Proc-macros are not run.

  ```rust
  macro_rules! remove_own {
      ($path:expr) => {
          let _ = std::fs::remove_file($path); // drop-call-result
      };
  }
  other::guard! {
      let _ = std::fs::remove_file("a");       // not reported
  }
  ```

- **`cfg` and features.** Only `cfg(test)` is understood. Every other `#[cfg]` branch is read as if active, so code that a feature switches off is still reported:

  ```rust
  #[cfg(feature = "blocking")]
  async fn wait_blocking() { std::thread::sleep(DELAY); } // blocking-in-async
  ```

  A use that exists only under a feature counts as a use: `silenced-dead-code` leaves an `allow` alone when the item, or a mention of it in its file, sits under a `cfg`, or when every mention of it in the crate sits under a `cfg` the item is not under (a `cfg` attribute, or a file declared by `#[cfg(..)] mod x;`). For an item of an `impl` or a trait, only mentions written after its type count (`Type::name`, `Type::<T>::name`, `<Type>::name`, `Self::name`, a `use` alias): `.name()` may be another type's method of the same name.

- **Trade-off.** These limits mostly cause **false negatives**: cases deslopfy misses. The rules are written to err on that side. When a limit causes a false positive, use `lint-allow(rule): reason`, or `Check::exempts` in a rule of your own.

### 4. What deslopfy does to compensate

- It collects facts from the whole crate: which functions return `Result`, which types are the crate's, which functions read the clock.
- It resolves names through `use`.
- It carries tables of std and popular crates.
- **The CI corpus.** Every rule change is measured on 22 real projects pinned by commit before it lands. See [Corpus](#corpus).

### 5. If you need type-aware analysis

- **Use clippy alongside.** deslopfy complements clippy and does not replace it. The typed version of these cases:

  | Case | Lint | Group |
  |---|---|---|
  | `let _ =` of any `#[must_use]` value, including a `Result` behind an alias | `clippy::let_underscore_must_use` | restriction |
  | a `Result` or other `#[must_use]` value left unused | rustc's `unused_must_use` | on by default |
  | a lock held across an `.await` | `clippy::await_holding_lock` | suspicious |
  | `dbg!` | `clippy::dbg_macro` | restriction |
  | `unwrap` on a `Result` or `Option` | `clippy::unwrap_used` | restriction |
  | `expect` on a `Result` or `Option` | `clippy::expect_used` | restriction |
  | a very large future | `clippy::large_futures` | pedantic |
  | a future that is not `Send` | `clippy::future_not_send` | nursery |

  Other clippy lints catch slop or hidden bugs too, but are off by default (`pedantic`, `restriction` or `nursery`), so deslopfy does not repeat them:

  - errors and panics: `map_err_ignore`, `let_underscore_must_use`, `unwrap_used`/`expect_used`/`panic`, `indexing_slicing`, `panic_in_result_fn`, `fallible_impl_from`, `unnecessary_wraps`;
  - async and errors: `unused_async`, `match_wild_err_arm`, `large_futures`;
  - numbers and time: `cast_possible_truncation`, `cast_sign_loss`, `cast_possible_wrap`, `manual_midpoint`, `unchecked_time_subtraction`;
  - leftovers: `dbg_macro`, `todo`, `unimplemented`, `print_stdout`/`print_stderr` in libraries, `exit` outside `main`;
  - silencing: `allow_attributes`, `allow_attributes_without_reason`;
  - tests: `should_panic_without_expect`, `assertions_on_result_states`, `ignore_without_reason`, `assertions_on_constants`, `eq_op`;
  - unsafe: `undocumented_unsafe_blocks` (also covers `unsafe impl Send`);
  - other: `wildcard_imports`, `iter_over_hash_type`, `non_std_lazy_statics`, `read_zero_byte_vec`, and rustc's `unreachable_pub`.

  In `clippy.toml`, set `allow-unwrap-in-tests`, `allow-expect-in-tests` and `allow-panic-in-tests`.

- **Your own typed rule.** [dylint](https://github.com/trailofbits/dylint) runs lints written as dynamic libraries with access to rustc's type analysis. It is the path for a rule that depends on a type, such as "never call X on any type that implements Y".
- **Your own typed tool, without compiling with rustc.** rust-analyzer's `ra_ap_hir` and `ra_ap_ide` crates give types from source. They are heavy and change incompatibly between versions, so expect a large dependency and frequent updates.
- **Recommendation.** deslopfy in the fast loop (editor, pre-commit, agent), typed clippy in CI.

### 6. Not planned

A typed mode is not planned. It would lose the advantages in 2: speed, no build, code that does not compile, no nightly toolchain, determinism. Whoever needs types uses dylint or clippy.

## Rules

| Rule | Tier | What it catches; how to fix |
|---|---|---|
| `blocking-in-async` | default | a blocking call inside async code; use the async equivalent or `spawn_blocking` (closures given to `spawn_blocking`, `block_in_place`, `block` and `unblock` are exempt) |
| `blocking-transitive` | default | async code calling a crate function that blocks further down; fix the blocking call at the end of the chain. One finding per blocking call for the whole crate, on its first call site, with the count and first names of the async functions that reach it (a `lint-allow` there covers them all); test helpers (`test`, `tests`, `testing` modules) are skipped |
| `unanalyzable-macro` | core | a `select!`/`join!` whose arms the linter cannot read; write arms as `pattern = future => handler` |
| `unresolved-glob` | core | a glob import of a std module the linter cannot resolve; import the names you use |
| `drop-call-result` | default | a `Result` known to come from a call dropped on purpose (`drop(call)`, `let _x = call`, `let _ = call`, including `std::fs`/`std::io` calls such as `let _ = fs::remove_file(..)`); propagate, log or handle it. Channel sends (`send`, `try_send`, also as `tx.send(..).ok();`) are reported only with `channel-sends = true` or on a receiver known to be a type of the crate whose `send` returns a `Result`; an awaited `recv()` only on such a receiver, since the async one usually returns an `Option` |
| `result-to-default` | core | `.unwrap_or*`/`.map_or*` (also after `.ok()`), or a `match` with `Err(_) => <literal, constant or empty constructor>`, turning a fallible call into a default in production code; handle the error. A fallback that uses the error, and a plain `env::var` default, are not reported. Fallible calls: `std::fs`/`std::io`, `File::open`, `recv`/`write(arg)`/`flush`-style methods, this crate's functions returning `Result`, `str::parse` (without a turbofish only when the crate has no `parse()` of its own), `env::var` parsed in the chain, `T::from_str`/`from_str_radix` and `serde_json`/`toml`/`serde_yaml` `from_*` |
| `swallowed-error` | default | an error discarded without a log (`Err(_) => {}`, or `.ok()` keeping an `Option`), outside test code; log it, propagate it or justify it |
| `if-let-ok-without-else` | opt-in | `if let Ok(..) = call { .. }` with no `else` on a call that fails for an outside reason (I/O, a crate function returning a `Result`); handle or log the `Err`. Environment lookups without a parse stay out |
| `log-without-cause` | opt-in | an error branch that logs but whose pattern discards the error (`Err(_) => warn!(..)`); bind the error and log it. Not when the binding is read in the branch (`Err(_err) => debug!("{}", _err)`), names a payload that is not an error (`Err(_req)`), or the `Err` carries a handed-back argument (`try_send(req) -> Result<_, Req>`) |
| `test-without-assertion` | core | a test with nothing that can fail (empty, literals, bindings, prints); assert on a result or delete it. Calls to `assert*`/`check*`/`verify*`/`expect_*`/`wait_for*` and crate helpers that can fail (also in `tests/common/mod.rs`), `should_panic` (also inside `cfg_attr`) and `trybuild::TestCases`/`trycmd::TestCases` count as failure points; an assert in `for _ in vec![]`/`[]`/`Vec::new()` does not (an always-true one is left to `tautological-assert`) |
| `smoke-test` | default | a test that runs code but fails only if that code panics; assert on the result, or say it is a smoke test in a `lint-allow` |
| `test-cannot-fail` | core | a test that can return before its asserts or assert only conditionally (an unconditional assert elsewhere, or a skip before the return, excuses it: a `skipping` notice, a `// skip ..` comment, an environment guard (`cfg!`, `env::var`, a free `has_*`/`is_*` probe, `*supports*`, `*available*`, `*installed*`, `*exists*`, `*enabled*`, `*version*`), or `let Some(x) = helper(..) else { return; }` on a helper defined in test code); a `return` after an asserting call in the same block (`pty.wait_for(..); return;`), or inside an item nested in the test, is not one; make every path assert or panic |
| `tautological-assert` | core | an assert comparing a value with itself, or an `assert!` whose condition is always true (`x \|\| true`, `!(x && false)`); compare with an independent value. `assert_eq!(a, a)` is fine in an equality test (`eq`, `reflexive`) |
| `masked-test-failure` | core | an assert where an `unwrap_or*` fallback equals the expected value, on a fallible call (not a plain field or variable); use `.expect(..)` |
| `assert-in-detached-task` | core | an assert in a spawned task never joined; join it and assert in the test |
| `fixed-temp-path` | core | a fixed temp path in a test; use a unique per-test directory |
| `sleep-in-test` | opt-in | `thread::sleep` or `tokio::time::sleep` in a test; wait for the event itself. Not under a paused clock, in a fake handler or spawned task (`spawn`, `service_fn`), in an `impl` method of test code (a test double), while polling in a loop that can exit, or with a `//` comment on the line above or after it saying why |
| `select-cancel-unsafe` | core | `read_exact`/`read_line`/`write_all`.. in a `select!` arm in a loop, losing data when another arm wins (not reported when every other arm breaks or returns); use a task or a cancel-safe call |
| `http-no-timeout` | opt-in | an HTTP client built without a timeout (`reqwest::Client::new()`, `reqwest::get`, a builder chain reaching `.build()` with no `.timeout(..)`/`.read_timeout(..)`; `.connect_timeout(..)` alone does not count); `reqwest` clients only; set one. Not when every request made with the client sets `.timeout(..)`, through a variable or on the chain that starts at the constructor |
| `ignored-task-result` | opt-in | a spawned task whose result is dropped (`spawn(async { .. ? })` as a statement, `let _ = handle.await`, discarded handles (`let _ = tokio::spawn(..)`, `drop(handle)`) and thread/blocking closures returning a `Result`); handle it |
| `flattened-error` | default | `map_err` turning the error into a string; keep the error and add context. Not a `syn::Error` builder or `{e:#}` (keeps the chain) |
| `select-timer-reset` | default | `sleep`/`timeout` built inside a `select!` arm in a loop; create it before the loop. Not when every other arm is a notification (`notified`, `changed`, `cancelled`, `interrupt`, `backed_off`, `*_requested`). `sleep_until`/`timeout_at` only when the deadline is computed afresh each pass (`Instant::now() + d`, directly or through a `let` inside the loop); a stored deadline with `now` only as its `unwrap_or*` fallback is not |
| `secret-in-debug` | default | a secret-named field, or a secret-named tuple struct over text (`Password`, `ApiKey`), under derived `Debug`; implement `Debug` by hand. A bare `token` needs a qualifier (`auth`, `api`, ..) or a text type; numbers, durations, syn tokens, `Path`/`PathBuf` fields, `_file`/`_path`/`_dir` names and fields hidden by `#[debug(skip)]` and similar are skipped |
| `sql-format` | default | SQL built with `format!` interpolation, also a fragment such as `" AND name = '{}'"`; bind parameters. Keywords in any case count; outside upper case the text also needs a `where`, `values`, `join`, `limit`, `order`, `group`, `having`, `returning`, `*` or `=`, so UI text is not SQL. `AssertSqlSafe(format!(..))` (also through a variable), `[options.sql-format] trusted-wrappers`, values passed through `quote_ident`/`quote_identifier`/`escape_*` or a `trusted-wrappers` name (also a local built through one), own text-building helpers, literal-only macros and tests are skipped |
| `shell-format` | opt-in | `Command::new("sh"\|"bash"\|"cmd"..)` with `-c`/`/C` and a `format!` argument that interpolates (also built in a `let` first, or a shell by full path such as `/bin/sh`); not when every value is a literal or a constant; run the program directly with `.arg(value)` |
| `hardcoded-secret` | opt-in | a string literal given to a secret-named `const`, `static`, `let` or field outside tests; read it from the environment or a secret store. Env/key/group/path-like names, identifier-like values and key paths (`db.password`) are skipped; a bare `token` needs a qualifier |
| `blocking-fs-probe` | default | `Path` probes (`exists`, `is_dir`, `metadata` of something that looks like a path) in async code; use async fs or `spawn_blocking`. No-argument probes only; a `Metadata` bound from `metadata(..)` is not a probe |
| `cfg-test-in-production` | default | `cfg!(test)` / `#[cfg(not(test))]` in production; inject the difference |
| `commented-out-code` | default | commented-out code; delete it |
| `todo-marker` | default | `TODO`/`FIXME`/`XXX`/`HACK` in a comment without an issue reference (`#123`, `/issues/123`; `TODO(name)` still counts), and the Portuguese labels `FAZER:`/`PENDENTE:` (`FAZER(name):` too; only as a label, since `PENDENTE` is an ordinary word in prose); finish or delete |
| `deferral-phrase` | default | wording announcing unfinished work (`in production you would`, `omitted for brevity`, `rest of the code`, a comment that says the code is a `stub`/`placeholder`/`dummy`, `for the time being`, `as a stopgap`, `quick fix`/`quick hack`, `I/we will clean up`, `clean this up later`, `revisit later`; in Portuguese `por enquanto`, `por ora`, `depois a gente`, `gambiarra`, `só pra funcionar`, `ainda não implementado`, `ajustar/implementar/resolver depois` (not before `de`/`do`/`que`), `temporário`/`provisório` next to a fix noun (`solução temporária`) or as a label (`Temporário:`), `comentado temporariamente`, a comment opening with `solução rápida`); finish it or delete it. The phrases from `for the time being` on count in `//` comments only, not in docs or strings. Phrases that elide code on purpose (`for demonstration purposes`, `omitted for brevity`, ..) are not reported under `examples/`. In docs, "not yet implemented" counts only when a sentence opens with it (optionally after `this is`/`it is currently`), so a doc describing what another system does not implement passes |
| `narrative-comment` | default | a comment narrating an edit (`now uses`, `this/it/we previously` or a comment opening with `previously` (not in tests, or with `would`), `no longer`, `changed to`, `this was changed`, `used to be`, `was previously`, `replaced with a/an`, `switched to a/an/use`, `to fix the bug`, `as requested` (opening the comment and not before `by`, or with an edit verb), or a comment opening with `Added this`, `Changed from`, `Updated to use`, `Fixed the bug`, `Refactored`, `Moved from` and similar; in Portuguese a comment opening with `alterado para`, `agora usa`, `não usa mais`, `adicionado para corrigir`, `corrigido o bug`, `refatorado`, `movido de`, `substituído por`, and `mudei para` or `antes era` anywhere; `fixed:`, `old version:`/`new version:` and `versão antiga:`/`versão nova:` only as a label opening a `//` comment; not in docs); delete it, git has the history |
| `redundant-comment` | default | a comment restating its code line, operators read as words (`*` multiply, `+` add, `==` equals, ..); in Portuguese comments accents are ignored (`usuário` is `usuario`), the function words (`o`, `da`, `com`, ..) are skipped and the commonest verbs read as the English word of identifiers (`lê` is `read`, `grava` is `write`, ..); not an argument-name comment (`/* wanter = */ false`), the only content of a block, a number-only label (`// 11`) or notation (`// r[p2] = p1`); delete it. Not in test code unless `skip-tests = false` |
| `redundant-doc` | default | a doc repeating the name or signature; state a reason or delete |
| `version-suffix-ident` | default | `foo_v2`/`foo_old` beside `foo`; keep one (`_v4`/`_v6` are address families). Not when the item's doc names the version, `legacy`, `format`, `protocol` or `API` |
| `unused-underscore-param` | default | a `_x` parameter of a free fn or inherent method; remove it. Not a parameter typed by a generic of its own function (`_f: F`) |
| `blanket-expect` | default | `#![allow]` or allowing a lint group with no comment saying why; use `#[expect(lint, reason = ..)]` (`#[allow]` with a comment below MSRV 1.81). Not `#![allow(dead_code)]` in a helper module shared by integration tests (a subdirectory of `tests/`), nor compile-test inputs (`fail`, `pass` or `ui` directory under `tests/`); `skip-tests = true` leaves all test code alone |
| `bool-literal-arg` | default | `true`/`false` passed to a crate function, one finding per call; take an enum, or name it with `/* name = */`. Not in test code unless `skip-tests = false`; `insert`, `push`, `send`, `set`, `contains` and similar std-named methods count only on `self` or a crate type. A one-`bool` setter method is exempt when its name is the property (`set_*`, `with_*`, `enable_*`, `show_*`, ..., or the parameter is `yes`/`enabled`/`on`/`value`/`flag` or the method's name or last word) |
| `comment-without-why` | opt-in | a `//` comment saying what, not why; a reason word (`because`, `since`, `so`, `otherwise`, `unless`, and `porque`, `pois`, `senão`, `parce`, `puisque`, `sinon`, `weil`, `sonst`) constraint words (`must`, `needs`, `required`, `guarantees`, `invariant`, `ensure`, `avoid`, `prevent`, `make sure`, `to avoid`, `in order to`, `so that`, and `garante`, `precisa`, `obrigatório`, `evita`, `invariante`, `para que`, `pra que`, `por causa`, `caso contrário`, `não pode`), a `NOTE:` tag or `extra-why-words` makes it a why; section titles (`// ===== Title =====`) are not reported. Pedantic: it reports every comment without a stated reason, so expect many findings on existing code and prefer it on new code (`--changed-since`) |
| `magic-number` | opt-in | a numeric literal with no name; extract a `const`. Not a literal with a same-line comment, a `match` arm table keyed by a variant or literal pattern, or an argument of a `*percent*` call |
| `const-named-after-value` | opt-in | `PADDING_3`; name it for what it means |
| `short-ident` | opt-in | a one-letter binding (not `i j x y`, tiny closures, or trait-impl parameters) |
| `opaque-error-type` | opt-in | `Box<dyn Error>`, `String`, `&str`.. as the error of a `Result` returned by a `pub` function or method; use a typed error |
| `silenced-dead-code` | opt-in | `allow`/`expect` of `dead_code` or of an unused-code lint (`unused_imports`, `unused_variables`, `unused_mut`, `unused_assignments`, `unused_macros`, `unused_macro_rules`, `unused_labels`, `unused_extern_crates`), a `cfg_attr` that does it in some builds, or an item named `_x` so rustc stops looking. The message follows the use it can see: the allow suppresses nothing (the item is used), only tests use it (`#[cfg(test)]`), a field is never read, a variant is never constructed, a module compiled into both the library and a binary is dead in the binary, a `cfg_attr(C, ..)` should be `#[cfg(not(C))]` on the item, or the item is dead; a built variant with fields gets the unsure message, since a field read through a pattern binding is not seen. Not reported: a `cfg_attr` on a platform or feature predicate (`target_*`, `unix`, `windows`, `feature`, `panic`) for an item used somewhere in the crate; foreign items (`extern` blocks, `#[no_mangle]`, `#[used]`, `#[link_name]`); a `_` name on a `#[doc(hidden)]` or reachable `pub` item; `repr(C)` fields; generated modules (`include!`); tests. Silent when the code is under `cfg`, or a variant/field of the type may be what it hides. A stated reason (the comment above the attribute, a comment after it on its line and `reason = ".."`, all judged alike) excuses only dead code, and only when it gives a reason (or says what the item is `used for`, or that it is `only` used somewhere, such as on one `platform`) and does not defer (`later`, `for now`, `yet`, `until`, `pending`, `next`, `ainda`); it never excuses an allow that suppresses nothing, and a tests-only item only when it mentions tests |
| `write-only-field` | default | a `pub` field of a library with `publish = false` that no crate of the workspace reads (as `x.name`, in a pattern, or as `.name` inside a macro call); read it or delete it. rustc takes every `pub` field for API and stays silent. Not a published package, a package without `src/lib.rs`, a `_` name, a field with an attribute other than a doc, or a struct with a derive beyond `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq`, `PartialOrd`, `Ord`, `Hash`, `Default` (`Serialize` reads every field), an attribute macro, a `repr`, or an allow of `dead_code` (which `silenced-dead-code` judges); tests and generated files are exempt |
| `duplicate-fn-body` | default | a function whose body is another's of the crate after renaming locals and parameters (40 tokens or more; strings and numbers stay as written); the finding sits on the later copy and names the first. Tests, `tests/`, generated files (`@generated`, `do not edit`) and copies under different `#[cfg]`s are exempt; hand-written trait impls for different types get their own message |
| `duplicate-const` | default | a const of a module declared again in the same crate with the same name, type and value (spacing and comments aside); keep one and import it. The finding sits on the later copy and names the first. Consts in an `impl`, a trait, a block or test code, copies under different `#[cfg]`s and `pub` consts of a published package (API, where two modules may name one value) are exempt |
| `step-comment` | opt-in | two `//` comments of one function numbered in sequence with code between them (`// 1.`, `// 2)`, `// Passo 3:` with a label from a closed list in several languages, the same all along); a plan written as a block of comments, `1.5 s`, and a spec reference (`RFC`, `§`, `step N of`) are not; extract each step into a named function |
| `generic-error-message` | opt-in | an error message (`Err(..)`, `anyhow!`/`bail!`/`eyre!`, `.context`, `#[error]`, `.expect`, `panic!`) made only of words that never say what failed (`error`, `occurred`, `failed`, `something went wrong`, `request`, `operation`, `try again`, and `erro`, `falha`, `erro desconhecido`, `algo deu errado`, `ocorreu um erro`, ..). A **floor**: `an error occurred while processing the request` is caught, a generic sentence with one specific word passes (`erro ao abrir o arquivo`); add words of your language with `extra-generic-words`. Also reported: an empty message, and `{name}` in a `.context`/`.expect`/`Err` string, which do not format and print the braces literally (use `.with_context(|| format!(..))`) |
| `hedge-comment` | opt-in | a `//` comment that doubts its own code (`i think`, `hopefully`, `not sure`, `seems to work`, `should work`, `acho que`, `não sei se`, `deve funcionar`, `espero que`, ..); whole phrases in English and Portuguese, not in docs or tests |
| `debug-print-leftover` | opt-in | `print!`/`println!`/`eprint!`/`eprintln!` whose whole string is `here`/`got here`, starts with `DEBUG:`/`debug:`/`XXX:` or `[DEBUG]`, or is only a Debug placeholder (`{x:?}`), or a `dbg!`; not tests, `examples/`, `benches/`, `>>> ` prompts, nor inside a function named `debug*` |
| `partial-cmp-unwrap` | opt-in | `partial_cmp(..).unwrap()`/`expect`/`unwrap_or(Equal)` inside a `sort_by`/`max_by`-style comparator; use `total_cmp` or `cmp` |

Groups: **comments** (`comment-without-why`, `redundant-*`, `commented-out-code`, `todo-marker`, `deferral-phrase`, `narrative-comment`; in docs only unambiguous phrases count, in strings only "not yet implemented" and "in a real implementation"), **async** (`blocking-*`, `unanalyzable-macro`, `unresolved-glob`, `select-*`, `http-no-timeout`, `ignored-task-result`; test code is ignored), **errors** (`generic-error-message`, `drop-call-result`, `result-to-default`, `swallowed-error`, `if-let-ok-without-else`, `log-without-cause`, `flattened-error`, `opaque-error-type`), **tests** (`test-*`, `smoke-test`, `sleep-in-test`, `tautological-assert`, `masked-test-failure`, `assert-in-detached-task`, `fixed-temp-path`, `cfg-test-in-production`), **security** (`secret-in-debug`, `sql-format`, `shell-format`, `hardcoded-secret`), **names** (`short-ident`, `magic-number`, `const-named-after-value`, `version-suffix-ident`, `unused-underscore-param`, `bool-literal-arg`, `blanket-expect`), **slop** (`silenced-dead-code`, `write-only-field`, `step-comment`, `duplicate-fn-body`, `duplicate-const`, `hedge-comment`, `debug-print-leftover`), **collections** (`partial-cmp-unwrap`).

## `lint-allow`

```rust
// lint-allow(swallowed-error): the socket is already closed, so there is nobody to tell
```

It covers exactly one line: its own when trailing code; otherwise the next line of code (for comment rules, the next non-blank line). Above an attribute (`#[test]`, `#[derive]`, ..) it covers down to the item's first line, so it reaches a finding reported on the item's name. The reason needs at least three words, two of them different from each other and from the words of the rule name. An allow with an unknown rule, a thin reason, or one that suppresses nothing is itself an error (`lint-allow`) and cannot be allowed. An allow for a rule that is switched off is ignored.

## Configuration: `deslopfy.toml` (workspace root; absent means defaults)

```toml
require-why-and-fix = true  # default; a custom rule with an empty `why` or `fix` is exit 2. `false` allows it

[rules]
magic-number = "on"          # opt-in rule on
narrative-comment = "off"    # default rule off
test-cannot-fail = { off = "our integration tests skip on purpose when the DB is absent" }  # core rule off, at your own risk; the reason may be ""

[paths]
exclude = ["benches/**", "src/generated/**"]   # globs (`*`, `**`, `?`); one that matches nothing is exit 2

[options.magic-number]
exempt-callees = ["Constraint", "mode"]        # literal arguments of these callees need no name

[options.secret-in-debug]
extra-field-words = ["sapisid"]                # more snake_case segments that mark a secret

[options.comment-without-why]
extra-why-words = ["perché", "giacché"]        # reason words of your language (English and Portuguese are built in)

[options.generic-error-message]
extra-generic-words = ["fehler", "fallo"]      # words of your language that never say what failed (English and Portuguese are built in)

[options.bool-literal-arg]
skip-tests = false                             # default true: test code is skipped

[options.sql-format]
trusted-wrappers = ["Sql"]                     # calls whose argument `format!` is trusted SQL (`AssertSqlSafe` always is), or that escape an interpolated value

[options.drop-call-result]
channel-sends = true                           # default false: also report a dropped `send`/`try_send`

[options.redundant-comment]
skip-tests = false                             # default true: test code is skipped

[options.blanket-expect]
skip-tests = true                              # default false: also leave test code alone

```

Unknown rules, tables or keys are exit 2 with the fix in the message, and so is a `[rules]` value other than `"on"`, `"off"` or `{ off = "<reason>" }`. A core rule takes only the last form (`"on"` is already its state, and a plain `"off"` is refused). The internal name lists (fallible names, deferral phrases) are deliberately not configurable: a list you can edit is a list you can empty. The `extra-*` and `exempt-*` lists only add; `skip-tests` and `channel-sends` are switches. The built-in word lists of the comment rules and `generic-error-message` cover English and Portuguese, and the `extra-*` options add to them without replacing any.

`require-why-and-fix` (top-level key, before any table; default `true`) makes every rule added through `run_with` carry a `why` and a `fix`: before linting, a custom rule whose `why` or `fix` is empty or blank stops the run with exit 2, naming the rule. With `false` the empty parts are allowed and left out of the output. Built-in rules always carry both.

## Baseline

`cargo deslopfy baseline` writes `deslopfy-baseline.toml` (generated, do not edit) with the finding count per file and rule. Afterwards `cargo deslopfy` stays quiet while a count is equal, reports every finding of a (file, rule) pair whose count grew, and fails with a request to regenerate when a count fell, so the debt can only shrink. A renamed file loses its entry and fails closed. Limit: swapping an old finding for a new one in the same file and rule passes.

## Using the rules well

The goal is better code, not zero findings. When a finding does not make sense where it lands, the right answer is `// lint-allow(rule): <the real reason>`, not a workaround that satisfies the linter and leaves the code worse.

What not to do:

- add an `enum` only to quiet `bool-literal-arg` when the name of the method or of the variable already says what the `bool` means;
- add a `const` with a made-up name (`const TWO: usize = 2;`) only to quiet `magic-number`;
- reword a useful comment only so that it stops matching `redundant-comment`.

The opinionated rules are opt-in on purpose: `magic-number`, `comment-without-why`, `short-ident`, `step-comment`, `hedge-comment`. Turn them on one at a time, after sizing each with `cargo deslopfy measure <rule>`.

A rule that is allowed more often than it is fixed does not fit the project (`measure` lists a rule's allows under its findings): switch that rule off in `deslopfy.toml` (see [Tiers](#tiers)) instead of spreading allows.

An AI agent that is only told to make deslopfy pass will write code for the linter, so tell it what to do with a finding that does not fit. An instruction to copy:

```text
Fix deslopfy findings by fixing the code. If a finding does not make sense where it is reported,
keep the code and add `// lint-allow(<rule>): <the real reason>` on that line. Never add an enum,
a constant, a wrapper or any other abstraction only to make a finding go away, and never reword a
comment only so that it stops matching a rule.
```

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

The extension API, with its exact signatures (`Check` methods with a body are optional and show their default):

```rust
pub trait Check: Sync {
    fn rules(&self) -> &'static [RuleInfo];
    fn check(&self, file: &SourceFile<'_>, out: &mut Findings<'_>);
    fn macro_arms(&self) -> MacroArms { MacroArms::Skip } // or MacroArms::Read
    fn exempts(&self, file: &SourceFile<'_>, finding: &Finding) -> bool { false }
}
impl<'a> SourceFile<'a> {
    pub fn path(&self) -> &'a str; // relative to the workspace root, `/`-separated, e.g. "src/lib.rs"
    pub fn text(&self) -> &'a str;
    pub fn tree(&self) -> &SyntaxNode;
    pub fn uses(&self) -> &Uses;
    pub fn crate_facts(&self) -> Option<&CrateFacts>;
    pub fn rust_version(&self) -> Option<&str>;
    pub fn options(&self) -> &Options;
    pub fn is_macro_arm(&self) -> bool;
}
impl Findings<'_> {
    // `at`: a `&SyntaxNode`, `&SyntaxToken`, `TextSize` or `usize` offset
    pub fn report(&mut self, at: impl Into<Offset>, rule: &'static str, msg: impl Into<String>);
    pub fn in_test(&self, node: &SyntaxNode) -> bool;
}
impl Finding {
    pub fn rule(&self) -> &'static str;
    pub fn token(&self, file: &SourceFile<'_>) -> Option<SyntaxToken>;
}
impl CrateFacts {
    pub fn function_returns_result(&self, name: &str, arity: usize) -> Option<bool>;
    pub fn method_returns_result(&self, name: &str, arity: usize) -> Option<bool>;
    pub fn functions_named(&self, name: &str) -> usize;
    pub fn diverges(&self, name: &str) -> bool;
    pub fn reads_clock(&self, name: &str) -> bool;
    pub fn calls_failing_helper(&self, qualifier: Option<&str>, name: &str) -> bool;
    pub fn defines_type(&self, name: &str) -> bool;
    pub fn defines_module(&self, name: &str) -> bool;
    pub fn owns(&self, path: &ast::Path, uses: &Uses, anchor: Option<&SyntaxNode>) -> Option<bool>;
}
impl Options {
    pub fn custom(&self, rule: &str) -> Option<&toml::Table>;
}
impl RuleInfo {
    pub const fn new(name: &'static str, tier: Tier, summary: &'static str, why: &'static str, fix: &'static str) -> Self;
    pub const fn on_comment(self) -> Self;
    pub const fn with_options(self, options: &'static [(&'static str, OptionKind)]) -> Self;
}
// free functions
deslopfy::cli::run_with(extra: Vec<Box<dyn Check>>) -> ExitCode;
deslopfy::flow::declared_type(name: &str, at: &SyntaxNode) -> Option<ast::Type>;
deslopfy::testing::check_fixtures(dir: &Path, checks: &[Box<dyn Check>]) -> Vec<String>;
deslopfy::testing::check_fixtures_with(dir: &Path, checks: &[Box<dyn Check>], explanations: Explanations) -> Vec<String>;
deslopfy::testing::check_fixtures_with_builtin(dir: &Path, checks: Vec<Box<dyn Check>>, explanations: Explanations) -> Vec<String>;
```

`SourceFile` exposes `path()`, `text()`, `tree()`, `uses()` (name resolution), `crate_facts()` and `options()`; `Findings::in_test` and the `attrs`/`flow` helpers cover test detection and dataflow.

- **Macro arms**: return `MacroArms::Read` from `Check::macro_arms` and `check` also runs on each `macro_rules!` arm rebuilt as a function body (`SourceFile::is_macro_arm()` tells which), with findings mapped into the macro; the built-in rules on errors, results, SQL, secrets, `select!` and tests use the same hook.
- **Crate facts**: `CrateFacts::function_returns_result(name, arity)`, `method_returns_result`, `functions_named`, `diverges`, `reads_clock`, `calls_failing_helper`, `defines_type`, `defines_module` and `owns` answer what the built-in rules ask about the rest of the crate.
- **Options**: an `[options.<your-rule>]` table in `deslopfy.toml` reaches your check as `file.options().custom("your-rule")`, a `toml::Table` (`deslopfy::toml` is the same version); a table for no declared rule is exit 2.
- **Declared options**: `RuleInfo::with_options(&[("allowed-files", OptionKind::Strings)])` declares the keys of that table (`OptionKind`: bool, integer, string, list of strings); an undeclared key or a wrong type is exit 2, and a rule that declares none takes no table.
- **Exemptions**: override `Check::exempts(&self, file, finding)` to say a finding of another rule is expected in your project (`finding.rule()`, `finding.token(file)` to look at the code); it is asked before `lint-allow` and never about core rules. `flow::declared_type(name, at)` gives the type a parameter or typed `let` was declared with, and `testing::check_fixtures_with_builtin` tests it next to the built-in rules. See `examples/exempt_rule.rs`.

A fixture file uses `//@ rules: a, b`, `//@ config: <toml line>`, `//@ rust-version: <x.y>`, `//@ publish: false` (the package is not published; without it, it is, as cargo's default), `//@ file: src/x.rs` (code before the first one is `src/lib.rs`) and `//~ rule` at the end of a line (`//~ rule: some words` also requires the message to contain `some words`); every rule needs a failing and a clean case. A `//@ name:` that is not one of these is an error. A failure reads `fixture.rs:4 (src/lib.rs:2): ..`: the line in the fixture, then the line in its `//@ file:` section. See `examples/custom_rule.rs`.

```rust
#[test]
fn println_in_lib_fixtures() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let problems = deslopfy::testing::check_fixtures(&dir, &[Box::new(NoPrintln)]);
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}
```

**The API is 0.x**: `deslopfy::syntax` re-exports a pinned `ra_ap_syntax`, which has no stable API, so updating it can break custom rules.

## Corpus

22 real projects, each pinned by commit in `corpus/projects.toml` (libraries, proc-macros, `no_std`, web and async, CLIs, large projects), so a result depends only on deslopfy. `scripts/corpus.sh` fetches only the pinned commit, lints each project twice with `--format json` (default rules, then every rule on) and compares with `corpus/expected/`: `<name>.txt` holds the default findings, `<name>.opt-in.txt` what the opt-in rules add, one `path:line [rule]` per line (no message, so rewording is not a diff). Needs bash, git, jq and cargo.

```bash
scripts/corpus.sh               # lint all, compare; exit 0 same, 1 differs, 2 a project failed
scripts/corpus.sh --bless       # same, then replace corpus/expected/
scripts/corpus.sh --shard 2/4   # lint a quarter of the projects (CI)
scripts/corpus.sh --compare     # compare an existing result with corpus/expected/
```

Environment: `DESLOPFY_BIN` (binary; default builds `target/release/cargo-deslopfy`), `CORPUS_DIR` (checkouts, `target/corpus/checkouts`), `CORPUS_OUT` (results, `target/corpus/actual`), `CORPUS_TOOLCHAIN` (`stable`), `CORPUS_DIFF_LIMIT` (lines listed per direction, 200).

The `corpus` workflow runs on every PR that touches the code or the corpus and fails on any difference, with the tables by rule and by project in the job summary. To approve an intended change, run `scripts/corpus.sh --bless` and commit `corpus/expected/` in the same PR, or download the `corpus-expected` artifact of the PR's run into `corpus/expected/`.

A rule change lands only with its corpus diff reviewed in the PR, and every finding that disappears must be a confirmed false positive, not a lost true finding. Swapping a project or bumping a `rev` is its own PR with the expected files regenerated.

## Limits

No type information: see [No type information (by design)](#no-type-information-by-design); `blocking-transitive` follows method calls on `self` only. Comment rules understand English and Portuguese, plus the reason words of a few other languages for `comment-without-why`; `step-comment` numbers and step labels work in several languages. Portuguese lists are measured on no corpus, so they are kept narrow. A `#[cfg(test)] mod x;` is found only at the top level of a file (`#[path]` not followed); `http-no-timeout` judges a builder only when its chain reaches `.build()`; `shell-format` takes any `-c` in the same function as the shell flag.

License: MIT OR Apache-2.0.
