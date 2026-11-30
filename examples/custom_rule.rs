//! A project's own rule, shipped as its own binary: forbids `println!` in `src/lib.rs`, since a
//! library that prints cannot be silenced by the program using it.
//!
//! Run it in a workspace with `cargo run --example custom_rule -- rules`; the rule shows up in
//! `rules`, `measure`, `deslopfy.toml` and `lint-allow` next to the built-in ones.

use std::process::ExitCode;

use deslopfy::syntax::ast::{self, AstNode as _};
use deslopfy::{Check, Findings, MacroArms, RuleInfo, SourceFile, Tier};

const RULE: &str = "println-in-lib";

static RULES: [RuleInfo; 1] = [RuleInfo::new(
    RULE,
    Tier::Default,
    "`println!` in `src/lib.rs`; return the text or log it so the caller decides",
    "a library that prints writes to the caller's stdout, which it cannot silence",
    "return the text or log it so the caller decides",
)];

struct NoPrintlnInLib;

impl Check for NoPrintlnInLib {
    fn rules(&self) -> &'static [RuleInfo] {
        &RULES
    }

    /// A `println!` written by a `macro_rules!` of the library prints just the same.
    fn macro_arms(&self) -> MacroArms {
        MacroArms::Read
    }

    fn check(&self, file: &SourceFile<'_>, out: &mut Findings<'_>) {
        if file.path() != "src/lib.rs" {
            return;
        }
        for mac in file.tree().descendants().filter_map(ast::MacroCall::cast) {
            let name = mac
                .path()
                .and_then(|path| path.segment())
                .and_then(|segment| segment.name_ref());
            if name.is_some_and(|name| name.text() == "println") {
                out.report(mac.syntax(), RULE, "`println!` in a library");
            }
        }
    }
}

fn main() -> ExitCode {
    deslopfy::cli::run_with(vec![Box::new(NoPrintlnInLib)])
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::NoPrintlnInLib;

    #[test]
    fn the_rule_fails_on_println_in_lib_and_stays_quiet_in_main() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/fixtures/custom_rule");
        let problems = deslopfy::testing::check_fixtures(&dir, &[Box::new(NoPrintlnInLib)]);
        assert!(problems.is_empty(), "\n{}", problems.join("\n"));
    }
}
