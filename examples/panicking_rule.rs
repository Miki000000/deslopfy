//! A custom rule whose check panics, for `tests/panicking_rule.rs`: the run must end with the
//! clean message and nothing of the default panic hook.

use std::process::ExitCode;

use deslopfy::{Check, Findings, RuleInfo, SourceFile, Tier};

static RULES: [RuleInfo; 1] = [RuleInfo::new(
    "always-panics",
    Tier::Default,
    "panics on every file",
    "a test double for a broken check",
    "none, it is meant to panic",
)];

struct AlwaysPanics;

impl Check for AlwaysPanics {
    fn rules(&self) -> &'static [RuleInfo] {
        &RULES
    }

    #[expect(clippy::panic, reason = "the example exists to show a panicking check")]
    fn check(&self, _file: &SourceFile<'_>, _out: &mut Findings<'_>) {
        panic!("the check is broken");
    }
}

fn main() -> ExitCode {
    deslopfy::cli::run_with(vec![Box::new(AlwaysPanics)])
}
