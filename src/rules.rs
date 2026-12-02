//! The one table of built-in rules. Moving a rule between tiers, or adding one, is an edit here
//! and nowhere else: `rules`, the config checks and the `lint-allow` placement all read it.

/// How much a project may change whether a rule runs.
///
/// The tier is the rule's identity: the core rules are what the tool is for, so only an explicit
/// `{ off = "<reason>" }` in `deslopfy.toml` switches them off, and every run says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// On unless `deslopfy.toml` gives it `{ off = "<reason>" }`, which every run reports; a
    /// plain `"off"` is refused, and `// lint-allow` on one line works as for any rule.
    Core,
    /// On unless `deslopfy.toml` turns it off.
    Default,
    /// Off unless `deslopfy.toml` turns it on.
    OptIn,
}

impl Tier {
    /// The name `cargo deslopfy rules` prints, so output and docs use one spelling.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Default => "default",
            Self::OptIn => "opt-in",
        }
    }

    /// Whether the rule runs when `deslopfy.toml` says nothing about it.
    #[must_use]
    pub const fn on_by_default(self) -> bool {
        !matches!(self, Self::OptIn)
    }
}

/// The type a custom rule's option takes in `[options.<rule>]`, so a typo or a number where a
/// list belongs is an error instead of a rule that silently runs on its defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum OptionKind {
    /// `true` or `false`.
    Bool,
    /// A whole number.
    Integer,
    /// Text, such as a path or a name.
    String,
    /// An array of strings.
    Strings,
}

impl OptionKind {
    /// What the config error says was expected.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Bool => "a bool",
            Self::Integer => "an integer",
            Self::String => "a string",
            Self::Strings => "a list of strings",
        }
    }

    /// Whether `value` has this kind.
    pub(crate) fn accepts(self, value: &toml::Value) -> bool {
        match self {
            Self::Bool => value.is_bool(),
            Self::Integer => value.is_integer(),
            Self::String => value.is_str(),
            Self::Strings => value
                .as_array()
                .is_some_and(|items| items.iter().all(toml::Value::is_str)),
        }
    }
}

/// What the tool knows about one rule without running it; shared by built-in and custom rules
/// so `rules`, `measure`, the config and `lint-allow` treat both the same.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct RuleInfo {
    /// The name findings, `lint-allow` and `deslopfy.toml` refer to the rule by.
    pub name: &'static str,
    /// Whether a project may turn the rule off or on.
    pub tier: Tier,
    /// One line, shown by `cargo deslopfy rules`: what it catches, then how to fix it.
    pub summary: &'static str,
    /// One sentence on why a finding matters, so the reader learns the cost, not just the rule.
    pub why: &'static str,
    /// One sentence on how to fix a finding, so the reader needs not open the rule's code.
    pub fix: &'static str,
    /// True when findings land on a comment, because a `lint-allow` for such a rule has to sit
    /// above the comment instead of above the code below it.
    pub reports_on_comment: bool,
    /// The keys `[options.<name>]` accepts and their types; a rule that declares none takes no
    /// table.
    pub options: &'static [(&'static str, OptionKind)],
}

impl RuleInfo {
    /// A rule whose findings land on code. Const so a rule table can be a `static`.
    #[must_use]
    pub const fn new(
        name: &'static str,
        tier: Tier,
        summary: &'static str,
        why: &'static str,
        fix: &'static str,
    ) -> Self {
        Self {
            name,
            tier,
            summary,
            why,
            fix,
            reports_on_comment: false,
            options: &[],
        }
    }

    /// Marks the rule as reporting on comments; see [`RuleInfo::reports_on_comment`].
    #[must_use]
    pub const fn on_comment(mut self) -> Self {
        self.reports_on_comment = true;
        self
    }

    /// Declares the options of `[options.<name>]`; see [`RuleInfo::options`].
    #[must_use]
    pub const fn with_options(mut self, options: &'static [(&'static str, OptionKind)]) -> Self {
        self.options = options;
        self
    }

    /// The explanation fields that are empty or blank, in the order a message reads them.
    pub(crate) fn missing_explanation(&self) -> Vec<&'static str> {
        [("why", self.why), ("fix", self.fix)]
            .into_iter()
            .filter(|(_, text)| text.trim().is_empty())
            .map(|(field, _)| field)
            .collect()
    }
}

const fn rule(
    name: &'static str,
    tier: Tier,
    summary: &'static str,
    why: &'static str,
    fix: &'static str,
) -> RuleInfo {
    RuleInfo::new(name, tier, summary, why, fix)
}

/// Whether `name` is in [`RULES`]: built-in messages already carry why and fix, a custom rule's
/// message says only what, so the two are rendered differently.
pub fn is_builtin(name: &str) -> bool {
    RULES.iter().any(|spec| spec.name == name)
}

/// The owner-approved classification. Core catches real bugs or tests that cannot fail with high
/// precision and is on unless a project turns it off with `{ off = "<reason>" }`, which every run
/// reports; default is on but opinionated or costly to adopt, so a project may turn it off;
/// opt-in is noisy, tied to a language or a house style, so it starts off.
pub const RULES: [RuleInfo; 52] = [
    rule(
        "comment-without-why",
        Tier::OptIn,
        "a `//` comment that says what the code does, not why; delete it or keep only the reason",
        "a comment that restates the code goes stale and hides the reasons that matter",
        "delete it or keep only the reason",
    )
    .on_comment(),
    rule(
        "redundant-doc",
        Tier::Default,
        "a doc that only repeats the item's name or signature; delete it or state a reason, constraint or unit",
        "a doc that repeats the name adds noise and no information",
        "delete it or state a reason, constraint or unit",
    )
    .on_comment(),
    rule(
        "redundant-comment",
        Tier::Default,
        "a comment that restates the code line it annotates (not an argument name or the only content of a block); delete it or rename so the code explains itself",
        "a comment that restates the line goes stale and adds nothing",
        "delete it or rename so the code explains itself",
    )
    .on_comment(),
    rule(
        "commented-out-code",
        Tier::Default,
        "commented-out code; delete it, version control keeps it",
        "dead code in comments rots and hides what is live",
        "delete it, version control keeps it",
    )
    .on_comment(),
    rule(
        "todo-marker",
        Tier::Default,
        "`TODO`/`FIXME`/`XXX`/`HACK`, or a `FAZER:`/`PENDENTE:` label, in a comment without an issue reference; finish the work or delete the comment",
        "a marker without an issue number records work nobody tracks and is rarely done",
        "finish the work or delete the comment",
    )
    .on_comment(),
    rule(
        "blocking-in-async",
        Tier::Default,
        "a blocking call inside async code; use the async equivalent or `spawn_blocking` (closures given to `spawn_blocking`, `block_in_place`, `block` and `unblock` are exempt)",
        "a blocking call stalls the executor thread and every task on it",
        "use the async equivalent or `spawn_blocking`",
    ),
    rule(
        "blocking-fs-probe",
        Tier::Default,
        "a `Path` probe (`exists`, `is_dir`, `metadata` of a path, ..) in async code; use an async fs call or `spawn_blocking`",
        "a `Path` probe does a blocking syscall that stalls the executor",
        "use an async fs call or `spawn_blocking`",
    ),
    rule(
        "blocking-transitive",
        Tier::Default,
        "async code calling a crate function (not a same-named foreign type's) that blocks further down; break the chain at its first link",
        "a blocking call buried in a helper stalls the executor just the same",
        "break the chain at its first link with an async call or `spawn_blocking`",
    ),
    rule(
        "unanalyzable-macro",
        Tier::Core,
        "a `select!`/`join!` whose arms the linter cannot read; write arms as `pattern = future => handler`",
        "arms the linter cannot read are skipped by every async rule",
        "write arms as `pattern = future => handler`",
    ),
    rule(
        "flattened-error",
        Tier::Default,
        "a `map_err` that turns the error into a string, losing its source (a closure that only logs it is fine); keep the error and add context",
        "turning the error into a string loses its source and type",
        "keep the error and add context",
    ),
    rule(
        "opaque-error-type",
        Tier::OptIn,
        "`Box<dyn Error>` or `Result<_, String>`; use a typed error so callers can match on it",
        "an opaque error leaves callers unable to tell failures apart",
        "use a typed error so callers can match on it",
    ),
    rule(
        "unresolved-glob",
        Tier::Core,
        "a glob import of a std module the linter cannot resolve; import the names you use",
        "a glob hides which names are in scope, so the linter cannot resolve them",
        "import the names you use",
    ),
    rule(
        "short-ident",
        Tier::OptIn,
        "a one-letter binding; name it for what the value is",
        "a one-letter name says nothing about what the value is",
        "name it for what the value is",
    ),
    rule(
        "bool-literal-arg",
        Tier::Default,
        "`true`/`false` passed to a crate function, one finding per call; take an enum instead",
        "a bare bool at the call site does not say what it switches; a `/* name = */` comment, test code (by default) and std-named methods on non-crate receivers are left alone",
        "take an enum instead, or name the argument with a `/* name = */` comment",
    ),
    rule(
        "magic-number",
        Tier::OptIn,
        "a numeric literal with no name; extract a `const` named for its meaning",
        "a bare number does not say what it means or where else it must change",
        "extract a `const` named for its meaning",
    ),
    rule(
        "drop-call-result",
        Tier::Default,
        "a `Result` known to come from a call dropped on purpose (`drop(call)`, `let _ = call`); propagate, log or handle it. Channel sends are reported only with `channel-sends = true`",
        "a dropped `Result` hides a failure nobody sees",
        "propagate, log or handle it",
    ),
    rule(
        "swallowed-error",
        Tier::Default,
        "an error discarded without a log (`Err(_) => {}`, or `.ok()` keeping an `Option`); log it, propagate it or justify it",
        "a discarded error leaves no trace when the code misbehaves",
        "log it, propagate it or justify it",
    ),
    rule(
        "if-let-ok-without-else",
        Tier::OptIn,
        "`if let Ok(..) = call { .. }` with no `else` on a call that fails for an outside reason (I/O, a crate function returning a `Result`); handle or log the `Err`",
        "the `Err` vanishes without a trace when the pattern does not match",
        "add an `else` that logs or returns the error, or match the expected error",
    ),
    rule(
        "log-without-cause",
        Tier::OptIn,
        "an error branch that logs but whose pattern discards the error (`Err(_) => warn!(..)`); bind the error and log it",
        "a log that reports a failure without its cause cannot be diagnosed",
        "bind the error and log it",
    ),
    rule(
        "result-to-default",
        Tier::Core,
        "`.unwrap_or*`/`.map_or*` (also after `.ok()`) or a `match` with an `Err(_)` default turning a fallible call into a default in production code; handle the error. A fallback that uses the error, and `env::var` not parsed in the chain, are not reported",
        "turning a failure into a default makes it look like a valid value",
        "handle the error",
    ),
    rule(
        "test-without-assertion",
        Tier::Core,
        "a test with nothing that can fail (empty, literals, bindings, prints); assert on a result or delete it",
        "a test that cannot fail proves nothing and gives false confidence",
        "assert on a result, or delete the test",
    ),
    rule(
        "smoke-test",
        Tier::Default,
        "a test that runs code but fails only if that code panics; assert on the result, or mark a smoke test in a `lint-allow`",
        "a test that only fails on a panic lets wrong results pass",
        "assert on the result, or mark a smoke test in a `lint-allow`",
    ),
    rule(
        "deferral-phrase",
        Tier::Default,
        "wording that announces unfinished work (a stub or placeholder note, \"in production you would\", \"omitted for brevity\"); finish it or delete it",
        "wording that announces unfinished work leaves a gap nobody tracks",
        "finish it or delete it",
    )
    .on_comment(),
    rule(
        "narrative-comment",
        Tier::Default,
        "a comment narrating an edit (\"now uses\", \"previously\", \"Changed from\"); delete it, git has the history",
        "a comment that narrates an edit is history the code does not need",
        "delete it, git has the history",
    )
    .on_comment(),
    rule(
        "blanket-expect",
        Tier::Default,
        "`#![allow]` or an allow/expect of a whole lint group with no comment saying why; narrow it to the one lint on the item (`#[expect]` from Rust 1.81, else `#[allow]` with a comment)",
        "a blanket allow silences lints far beyond the code that needs it",
        "name the one lint on the item with `#[expect(lint, reason = ..)]`, or `#[allow(lint)]` with a comment when the MSRV is below 1.81; a crate-wide lint belongs in `[lints]` of `Cargo.toml`",
    ),
    rule(
        "version-suffix-ident",
        Tier::Default,
        "`foo_v2`/`foo_old` defined beside `foo`; keep one version (`_v4`/`_v6` are address families, not versions)",
        "two versions side by side leave callers guessing which is live",
        "keep one version",
    ),
    rule(
        "const-named-after-value",
        Tier::OptIn,
        "a const whose name spells its value (`PADDING_3`); name it for what it means",
        "a name that spells the value says nothing about its meaning",
        "name it for what it means",
    ),
    rule(
        "unused-underscore-param",
        Tier::Default,
        "a `_x` parameter of a free function or inherent method; remove it from the signature and callers",
        "an unused parameter misleads callers about what the function needs",
        "remove it from the signature and callers",
    ),
    rule(
        "test-cannot-fail",
        Tier::Core,
        "a test that can return before its asserts or assert only conditionally (an unconditional assert elsewhere, or a `skipping` notice before the return, excuses it); make every path assert or panic",
        "a path that skips the asserts lets the test pass without checking anything",
        "make every path assert or panic",
    ),
    rule(
        "tautological-assert",
        Tier::Core,
        "an assert comparing a value with itself, or whose condition is always true (`|| true`); compare with an independently known value",
        "an assert comparing a value with itself always passes",
        "compare with an independently known value",
    ),
    rule(
        "assert-in-detached-task",
        Tier::Core,
        "an assert in a spawned task whose handle is never joined; join it and assert in the test",
        "a panic in an unjoined task never fails the test",
        "join it and assert in the test",
    ),
    rule(
        "masked-test-failure",
        Tier::Core,
        "an assert where an `unwrap_or*` fallback equals the expected value; use `.expect(..)`",
        "the fallback equals the expected value, so a failure passes the assert",
        "use `.expect(..)`",
    ),
    rule(
        "cfg-test-in-production",
        Tier::Default,
        "`cfg!(test)` or `#[cfg(not(test))]` in production code; inject the difference instead",
        "production code that branches on test differs from what the tests run",
        "inject the difference instead",
    ),
    rule(
        "fixed-temp-path",
        Tier::Core,
        "a fixed temp path in a test; use a unique per-test directory",
        "a fixed path makes parallel tests and reruns collide",
        "use a unique per-test directory",
    ),
    rule(
        "sleep-in-test",
        Tier::OptIn,
        "`thread::sleep` or `tokio::time::sleep` in a test; wait for the event itself",
        "a fixed sleep is a guess at how long the code needs: slow when long, flaky when short",
        "wait for the event itself (a channel, a join handle, `tokio::time::pause`)",
    ),
    rule(
        "secret-in-debug",
        Tier::Default,
        "a secret-named field, or a secret-named tuple struct over text, under derived `Debug`; implement `Debug` by hand or use a secret type",
        "derived `Debug` prints the secret into logs and panics; a `token` counts only with a qualifier or a text type, and flag or count types do not",
        "implement `Debug` by hand, hide the field with `#[debug(skip)]`, or use a secret type",
    ),
    rule(
        "select-timer-reset",
        Tier::Default,
        "a timer built inside a `select!` arm in a loop restarts every pass, unless every other arm leaves the loop; create it before the loop",
        "the timer restarts on every pass, so it never fires while other arms are busy",
        "create it before the loop",
    ),
    rule(
        "select-cancel-unsafe",
        Tier::Core,
        "a non-cancel-safe read or write in a `select!` arm in a loop loses data when another arm wins; use a task or a cancel-safe call",
        "when another arm wins, the read or write is cancelled halfway and data is lost",
        "use a task or a cancel-safe call",
    ),
    rule(
        "http-no-timeout",
        Tier::OptIn,
        "an HTTP client built without a timeout (`reqwest::Client::new()`, `reqwest::get`, a builder chain with no `.timeout(..)`); set one",
        "a server that stops answering hangs the request, and the task waiting on it, forever",
        "build the client with `.timeout(..)`",
    ),
    rule(
        "ignored-task-result",
        Tier::OptIn,
        "a spawned task whose result is dropped (`spawn(async { .. ? })` as a statement, `let _ = handle.await`); handle it",
        "the task's error or panic is discarded, so a failure leaves no trace",
        "await the handle and handle its result, or log inside the task",
    ),
    rule(
        "sql-format",
        Tier::Default,
        "SQL built with `format!` interpolation, also a `WHERE`/`AND`/`SET` fragment with a quoted value; bind parameters instead",
        "interpolated values open the query to SQL injection; `AssertSqlSafe(..)` and trusted wrappers are skipped, and so are tests",
        "bind parameters instead",
    ),
    rule(
        "shell-format",
        Tier::OptIn,
        "a shell command line built with `format!` interpolation; run the program directly with `.arg(value)`",
        "an interpolated value becomes shell syntax, which allows command injection",
        "run the program directly with separate `.arg(value)` calls",
    ),
    rule(
        "hardcoded-secret",
        Tier::OptIn,
        "a string literal given to a secret-named `const`, `static`, `let` or field; read it from the environment or a secret store",
        "the secret ships in the binary and stays in the repository's history",
        "read it from the environment or a secret store",
    ),
    rule(
        "partial-cmp-unwrap",
        Tier::OptIn,
        "`partial_cmp(..)` with `unwrap` or a constant fallback in a sort, search or max/min comparator; use `total_cmp` or `cmp`",
        "unwrapping panics on NaN and a constant fallback is not a total order, so a sort may panic or misorder and a search or max may be arbitrary",
        "use `total_cmp` for floats (NaN goes to the ends and -0.0 < 0.0) or `cmp` if the type is `Ord`",
    ),
    rule(
        "silenced-dead-code",
        Tier::OptIn,
        "dead or unused code kept by `allow(dead_code)`, an `unused_*` allow, a one-build `cfg_attr` or a `_` name; wire it up or delete it",
        "silencing the warning keeps code nobody calls, and it rots unseen until a change breaks it",
        "wire the item up or delete it; if only tests use it, put `#[cfg(test)]` on it",
    ),
    rule(
        "write-only-field",
        Tier::Default,
        "a `pub` field of a library with `publish = false` that no crate of the workspace reads; read it or delete it",
        "rustc takes every `pub` field for API and never says it is unread, so a value is computed, stored and ignored",
        "read the field where it matters, or delete it and the code that fills it",
    ),
    rule(
        "step-comment",
        Tier::OptIn,
        "a function that narrates its steps in numbered comments (`// 1.`, `// 2)`, `// Step 3:`); extract each step into a named function",
        "numbered step comments go stale on the first edit and say what the code does, not why",
        "extract each step into a function with a name that says it",
    )
    .on_comment(),
    rule(
        "duplicate-fn-body",
        Tier::Default,
        "a function whose body is another's with the locals renamed; extract the shared code",
        "a fix made in one copy is missed in the other, and the copies drift apart",
        "extract the shared code into one function (or a generic or a macro for impls)",
    ),
    rule(
        "duplicate-const",
        Tier::Default,
        "a const of a module declared again with the same name, type and value in the same crate; keep one and import it",
        "a change made to one copy is missed in the other, and the copies drift apart",
        "keep one declaration and import it where the copies were",
    ),
    rule(
        "generic-error-message",
        Tier::OptIn,
        "an error message of only generic words (`an error occurred while processing the request`); say what failed. A floor: one specific word makes it pass",
        "a message that fits every failure leaves the reader unable to tell which one happened",
        "say what was being done and what went wrong: the file, the field, the cause",
    ),
    rule(
        "hedge-comment",
        Tier::OptIn,
        "a `//` comment that doubts its own code (`i think`, `hopefully`, `not sure`, `should work`); verify it and say what is known",
        "a hedge in a comment means the code shipped unchecked, and it tells the next reader to doubt it too",
        "verify the code, then state what is known or delete the comment",
    )
    .on_comment(),
    rule(
        "debug-print-leftover",
        Tier::OptIn,
        "a `println!`-style print that is a marker (`here`), a labelled debug line (`DEBUG: ..`) or only a Debug dump (`{x:?}`); remove it or log a real message",
        "debug output left in production prints on every run, and Debug output is not meant for users",
        "remove the print, or log a message that says what the value is",
    ),
];
