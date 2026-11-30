//! A deterministic linter for the AI slop and bug-prone choices that rustc and clippy do not
//! catch: comments that narrate, tests that cannot fail, errors that vanish, blocking calls in
//! async code. It parses with `ra_ap_syntax` and resolves names through `use` items only, so it
//! knows no types and every finding is reproducible.
//!
//! Most users want the `cargo deslopfy` binary. This library is for projects that add rules of
//! their own: implement [`Check`], hand it to [`cli::run_with`], and test it with
//! [`testing::check_fixtures`]. The API is 0.x: [`syntax`] re-exports a pinned `ra_ap_syntax`,
//! which has no stable API, so updating it can break custom rules.

mod baseline;
mod check;
pub mod cli;
pub mod config;
mod diff;
mod error;
mod glob;
mod lint;
mod rules;
pub mod testing;
mod workspace;

pub use check::{Check, Finding, MacroArms, SourceFile};
pub use error::Error;
pub use lint::{CrateFacts, Findings, Offset, Uses, attrs, builtin, flow};
pub use ra_ap_syntax as syntax;
pub use rules::{OptionKind, RuleInfo, Tier};
pub use toml;
