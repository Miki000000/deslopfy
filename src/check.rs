//! The extension point: every rule, built in or not, is a [`Check`], so there is one way to write
//! a rule and the project's own rules cannot drift from what users can write.

use ra_ap_syntax::SyntaxNode;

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

    /// Reports through `out` only rules named in [`Check::rules`].
    fn check(&self, file: &SourceFile<'_>, out: &mut Findings<'_>);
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
}

impl<'a> SourceFile<'a> {
    pub(crate) fn new(source: &SourceRef<'a>, project: &'a Project, options: &'a Options) -> Self {
        let tree = crate::lint::parse(source.text);
        let uses = Uses::new(&tree);
        Self {
            path: source.path,
            text: source.text,
            tree,
            uses,
            facts: project.file(source.location),
            options,
        }
    }

    /// Path relative to the workspace root, with `/` separators, as findings print it.
    #[must_use]
    pub const fn path(&self) -> &'a str {
        self.path
    }

    /// The file's contents, which byte offsets in `tree` index into.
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

    /// The options of `deslopfy.toml`, for rules that expose some.
    #[must_use]
    pub const fn options(&self) -> &Options {
        self.options
    }

    pub(crate) const fn file_facts(&self) -> &FileFacts<'a> {
        &self.facts
    }
}
