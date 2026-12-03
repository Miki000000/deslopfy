//! The extension point: every rule, built in or not, is a [`Check`], so there is one way to write
//! a rule and the project's own rules cannot drift from what users can write.

use ra_ap_syntax::{SyntaxNode, SyntaxToken, TextSize};

use crate::config::Options;
use crate::lint::{CrateFacts, FileFacts, Findings, Project, SourceRef, Uses};
use crate::rules::RuleInfo;

/// A group of rules that inspect one file at a time.
///
/// The linter calls [`Check::check`] once per file, after reading the whole project, so a rule
/// can ask about other files through [`SourceFile::crate_facts`] without parsing them itself.
/// Files are linted on several threads at once, hence `Sync`.
pub trait Check: Sync {
    /// Every rule this check can report. Static so the rule list is known without running
    /// anything: `rules`, config validation and `lint-allow` all need it first.
    fn rules(&self) -> &'static [RuleInfo];

    /// Reports through `out` only rules named in [`Check::rules`]; reporting another name is an
    /// error, since nothing could switch that finding off or allow it.
    fn check(&self, file: &SourceFile<'_>, out: &mut Findings<'_>);

    /// Whether [`Check::check`] also runs on each arm of the file's `macro_rules!`, rebuilt as a
    /// function body (see [`SourceFile::is_macro_arm`]); findings there point into the macro.
    /// Off by default because a rule about whole files or names would misread an arm, whose
    /// metavariables (`$x`) become plain names.
    fn macro_arms(&self) -> MacroArms {
        MacroArms::Skip
    }

    /// Whether `finding`, reported by any check on `file`, is expected here and so is no finding.
    /// This is how a project says what only it knows (its own types whose failures are normal)
    /// without the core carrying exemptions. Asked before `lint-allow` is applied, so an allow
    /// on an exempted line suppresses nothing and is reported; never asked for core-tier rules
    /// or `lint-allow`, whose only escape is a per-line allow. `file` is the view the finding
    /// was reported in, the same as [`Check::check`] saw.
    fn exempts(&self, _file: &SourceFile<'_>, _finding: &Finding) -> bool {
        false
    }
}

/// A finding as [`Check::exempts`] sees it: the rule and where, in the tree of the view it was
/// reported in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Finding {
    rule: &'static str,
    at: TextSize,
}

impl Finding {
    pub(crate) const fn new(rule: &'static str, at: TextSize) -> Self {
        Self { rule, at }
    }

    /// The rule that reported it.
    #[must_use]
    pub const fn rule(&self) -> &'static str {
        self.rule
    }

    /// The token at the reported position, to walk up from through its parents.
    #[must_use]
    pub fn token(&self, file: &SourceFile<'_>) -> Option<SyntaxToken> {
        file.tree().token_at_offset(self.at).right_biased()
    }
}

/// Whether a [`Check`] reads the code `macro_rules!` arms write, which the parser sees only as
/// tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacroArms {
    /// Only the file itself.
    Skip,
    /// The file, then each arm on its own.
    Read,
}

/// Read-only view of one file and what the linter knows around it.
#[derive(Debug)]
pub struct SourceFile<'a> {
    path: &'a str,
    text: &'a str,
    tree: SyntaxNode,
    uses: Uses,
    facts: FileFacts<'a>,
    options: &'a Options,
    rust_version: Option<&'a str>,
    macro_arm: bool,
}

impl<'a> SourceFile<'a> {
    pub(crate) fn new(source: &SourceRef<'a>, project: &'a Project, options: &'a Options) -> Self {
        let tree = project.parse_of(source.path).map_or_else(
            || crate::lint::parse(source.text),
            ra_ap_syntax::Parse::syntax_node,
        );
        let uses = Uses::new(&tree);
        Self {
            path: source.path,
            text: source.text,
            tree,
            uses,
            facts: project.file(source),
            options,
            rust_version: source.rust_version,
            macro_arm: false,
        }
    }

    /// The same file seen through one rebuilt `macro_rules!` arm: `text` and `tree` are the
    /// arm's, names resolve through the `use` items copied into it.
    pub(crate) fn macro_arm(&self, text: &'a str, tree: SyntaxNode) -> Self {
        Self {
            path: self.path,
            text,
            uses: Uses::new(&tree),
            tree,
            facts: FileFacts {
                facts: self.facts.facts,
                workspace: self.facts.workspace,
                origin: self.facts.origin.clone(),
                is_test_file: self.facts.is_test_file,
                gates: self.facts.gates.clone(),
            },
            options: self.options,
            rust_version: self.rust_version,
            macro_arm: true,
        }
    }

    /// Whether this is a `macro_rules!` arm rather than the file: [`SourceFile::text`] and
    /// [`SourceFile::tree`] are then the arm rebuilt as `fn _macro_arm() { .. }`, and offsets
    /// reported against them are mapped back into the macro.
    #[must_use]
    pub const fn is_macro_arm(&self) -> bool {
        self.macro_arm
    }

    /// Path relative to the workspace root, with `/` separators, as findings print it.
    #[must_use]
    pub const fn path(&self) -> &'a str {
        self.path
    }

    /// The file's contents, which byte offsets in `tree` index into (the rebuilt arm's text in a
    /// [`SourceFile::is_macro_arm`] view).
    #[must_use]
    pub const fn text(&self) -> &'a str {
        self.text
    }

    /// The syntax tree, parsed as edition 2024 whatever the package says, so results do not
    /// change with the manifest.
    #[must_use]
    pub const fn tree(&self) -> &SyntaxNode {
        &self.tree
    }

    /// Name resolution through the file's `use` items; there are no types, so a name no `use`
    /// explains resolves to itself.
    #[must_use]
    pub const fn uses(&self) -> &Uses {
        &self.uses
    }

    /// Facts about the crate this file belongs to; `None` only for a file outside the project.
    #[must_use]
    pub const fn crate_facts(&self) -> Option<&CrateFacts> {
        self.facts.facts
    }

    /// The package's declared minimum Rust version (`rust-version` in `Cargo.toml`, e.g.
    /// `"1.56"`), or `None` when it declares none.
    #[must_use]
    pub const fn rust_version(&self) -> Option<&str> {
        self.rust_version
    }

    /// The options of `deslopfy.toml`, for rules that expose some.
    #[must_use]
    pub const fn options(&self) -> &Options {
        self.options
    }

    pub(crate) const fn file_facts(&self) -> &FileFacts<'a> {
        &self.facts
    }
}
