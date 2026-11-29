//! The one table of built-in rules. Moving a rule between tiers, or adding one, is an edit here
//! and nowhere else: `rules`, the config checks and the `lint-allow` placement all read it.

/// How much a project may change whether a rule runs. The tier is the rule's identity: the core
/// rules are what the tool is for, so a config file cannot quietly switch them off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// Always on. `deslopfy.toml` cannot disable it; only `// lint-allow` on one line can.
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
    /// True when findings land on a comment, because a `lint-allow` for such a rule has to sit
    /// above the comment instead of above the code below it.
    pub reports_on_comment: bool,
}

impl RuleInfo {
    /// A rule whose findings land on code. Const so a rule table can be a `static`.
    #[must_use]
    pub const fn new(name: &'static str, tier: Tier, summary: &'static str) -> Self {
        Self {
            name,
            tier,
            summary,
            reports_on_comment: false,
        }
    }

    /// Marks the rule as reporting on comments; see [`RuleInfo::reports_on_comment`].
    #[must_use]
    pub const fn on_comment(mut self) -> Self {
        self.reports_on_comment = true;
        self
    }
}

const fn rule(name: &'static str, tier: Tier, summary: &'static str) -> RuleInfo {
    RuleInfo::new(name, tier, summary)
}

/// The owner-approved classification. Core catches real bugs or tests that cannot fail with high
/// precision and cannot be configured away; default is on but opinionated or costly to adopt, so
/// a project may turn it off; opt-in is noisy, English-only or a house style, so it starts off.
pub const RULES: [RuleInfo; 35] = [
    rule(
        "comment-without-why",
        Tier::OptIn,
        "a `//` comment that says what the code does, not why; delete it or keep only the reason",
    )
    .on_comment(),
    rule(
        "redundant-doc",
        Tier::Default,
        "a doc that only repeats the item's name or signature; delete it or state a reason, constraint or unit",
    )
    .on_comment(),
    rule(
        "redundant-comment",
        Tier::Default,
        "a comment that restates the code line it annotates; delete it or rename so the code explains itself",
    )
    .on_comment(),
    rule(
        "commented-out-code",
        Tier::Default,
        "commented-out code; delete it, version control keeps it",
    )
    .on_comment(),
    rule(
        "todo-marker",
        Tier::Default,
        "`TODO`/`FIXME`/`XXX`/`HACK` in a comment; finish the work or delete the comment",
    )
    .on_comment(),
    rule(
        "blocking-in-async",
        Tier::Core,
        "a blocking call inside async code; use the async equivalent or `spawn_blocking`",
    ),
    rule(
        "blocking-fs-probe",
        Tier::Default,
        "a `Path` probe (`exists`, `is_dir`, ..) in async code; use an async fs call or `spawn_blocking`",
    ),
    rule(
        "blocking-transitive",
        Tier::Core,
        "async code calling a crate function that blocks further down; break the chain at its first link",
    ),
    rule(
        "unanalyzable-macro",
        Tier::Core,
        "a `select!`/`join!` whose arms the linter cannot read; write arms as `pattern = future => handler`",
    ),
    rule(
        "flattened-error",
        Tier::Default,
        "a `map_err` that turns the error into a string, losing its source; keep the error and add context",
    ),
    rule(
        "opaque-error-type",
        Tier::OptIn,
        "`Box<dyn Error>` or `Result<_, String>`; use a typed error so callers can match on it",
    ),
    rule(
        "unresolved-glob",
        Tier::Core,
        "a glob import of a std module the linter cannot resolve; import the names you use",
    ),
    rule(
        "short-ident",
        Tier::OptIn,
        "a one-letter binding; name it for what the value is",
    ),
    rule(
        "bool-literal-arg",
        Tier::Default,
        "`true`/`false` passed to a crate function; take an enum instead",
    ),
    rule(
        "magic-number",
        Tier::OptIn,
        "a numeric literal with no name; extract a `const` named for its meaning",
    ),
    rule(
        "drop-call-result",
        Tier::Core,
        "a `Result` dropped on purpose (`drop(call)`, `let _ = call`); propagate, log or handle it",
    ),
    rule(
        "swallowed-error",
        Tier::Core,
        "an error discarded without a log (`Err(_) => {}`); log it, propagate it or justify it",
    ),
    rule(
        "result-to-default",
        Tier::Core,
        "`.ok()`/`.unwrap_or_default()` on a fallible call in production code; handle the error",
    ),
    rule(
        "test-without-assertion",
        Tier::Core,
        "a test with no point where it can fail; assert something or delete it",
    ),
    rule(
        "deferral-phrase",
        Tier::Default,
        "wording that announces unfinished work (a stub or placeholder note); finish it or delete it",
    )
    .on_comment(),
    rule(
        "narrative-comment",
        Tier::Default,
        "a comment narrating an edit (\"now uses\", \"previously\"); delete it, git has the history",
    )
    .on_comment(),
    rule(
        "blanket-expect",
        Tier::Default,
        "`#![allow]` or an allow/expect of a whole lint group; use `#[expect(lint, reason = ..)]` on the item",
    ),
    rule(
        "version-suffix-ident",
        Tier::Default,
        "`foo_v2`/`foo_old` defined beside `foo`; keep one version",
    ),
    rule(
        "const-named-after-value",
        Tier::OptIn,
        "a const whose name spells its value (`PADDING_3`); name it for what it means",
    ),
    rule(
        "unused-underscore-param",
        Tier::Default,
        "a `_x` parameter of a free function or inherent method; remove it from the signature and callers",
    ),
    rule(
        "test-cannot-fail",
        Tier::Core,
        "a test that can return before its asserts or assert only conditionally; make every path assert or panic",
    ),
    rule(
        "tautological-assert",
        Tier::Core,
        "an assert comparing a value with itself; compare with an independently known value",
    ),
    rule(
        "assert-in-detached-task",
        Tier::Core,
        "an assert in a spawned task whose handle is never joined; join it and assert in the test",
    ),
    rule(
        "masked-test-failure",
        Tier::Core,
        "an assert where an `unwrap_or*` fallback equals the expected value; use `.expect(..)`",
    ),
    rule(
        "cfg-test-in-production",
        Tier::Default,
        "`cfg!(test)` or `#[cfg(not(test))]` in production code; inject the difference instead",
    ),
    rule(
        "fixed-temp-path",
        Tier::Core,
        "a fixed temp path in a test; use a unique per-test directory",
    ),
    rule(
        "secret-in-debug",
        Tier::Default,
        "a secret-named field under derived `Debug`; implement `Debug` by hand or use a secret type",
    ),
    rule(
        "select-timer-reset",
        Tier::Default,
        "a timer built inside a `select!` arm in a loop restarts every pass; create it before the loop",
    ),
    rule(
        "select-cancel-unsafe",
        Tier::Core,
        "a non-cancel-safe read or write in a `select!` arm in a loop loses data when another arm wins; use a task or a cancel-safe call",
    ),
    rule(
        "sql-format",
        Tier::Default,
        "SQL built with `format!` interpolation; bind parameters instead",
    ),
];
