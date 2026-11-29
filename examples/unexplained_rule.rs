//! A custom rule with no `why` and no `fix`, for `tests/cli.rs`: it reports every file, so the
//! tests can see how `require-why-and-fix` treats a rule that only says what.

use std::process::ExitCode;

use deslopfy::{Check, Findings, RuleInfo, SourceFile, Tier};

const RULE: &str = "every-file";

static RULES: [RuleInfo; 1] = [RuleInfo::new(
    RULE,
    Tier::Default,
    "reports every file",
    "",
    "",
)];

struct EveryFile;

impl Check for EveryFile {
    fn rules(&self) -> &'static [RuleInfo] {
        &RULES
    }

    fn check(&self, file: &SourceFile<'_>, out: &mut Findings<'_>) {
        out.report(file.tree(), RULE, "a file");
    }
}

fn main() -> ExitCode {
    deslopfy::cli::run_with(vec![Box::new(EveryFile)])
}
