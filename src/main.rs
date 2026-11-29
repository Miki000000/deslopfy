//! `cargo deslopfy`: the linter with only the built-in rules.

use std::process::ExitCode;

fn main() -> ExitCode {
    deslopfy::cli::run_with(Vec::new())
}
