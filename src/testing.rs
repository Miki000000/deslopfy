//! The fixture harness, public so a project's own rules are tested the way deslopfy's are.
//!
//! A fixture is a `.rs` file in one directory:
//! - `//@ rules: a, b` once: only these rules are compared, and they are switched on whatever
//!   their tier, so other rules' findings in the snippets do not make the fixture brittle.
//! - `//@ config: <toml line>` any number of times: lines of a `deslopfy.toml`, e.g.
//!   `//@ config: options.magic-number.exempt-callees = ["Constraint"]`.
//! - `//@ file: src/x.rs` starts a source file; all files of a fixture form one project, and
//!   the path decides which crate and module the file is in.
//! - `//~ rule[, rule]` at the end of a line expects exactly those findings on that line; the
//!   marker is cut before linting, so it never shows up as a comment.
//! - `//~ rule: some words` additionally requires the finding's message to contain `some words`,
//!   for a rule that words its message differently by case; the text after the first `:` is the
//!   needle, so a line with a needle names a single rule.
//!
//! Every rule of the checks needs a case that fails and a case that stays quiet, because a rule
//! seen only on its failing case could be one that fires on everything.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::check::{Check, SourceFile};
use crate::config::Config;
use crate::error::Error;
use crate::lint::{self, LINT_ALLOW, Location, Project, Rules, SourceRef};

type Expected = BTreeSet<(usize, String)>;

struct Section {
    path: String,
    text: String,
    expected: Expected,
    /// Text a finding's message must contain, by the `(line, rule)` it was written for.
    needles: BTreeMap<(usize, String), String>,
}

struct Fixture {
    name: String,
    rules: Vec<String>,
    config: String,
    sections: Vec<Section>,
}

impl Section {
    /// Records what a `//~` marker expects on `line`: rules, or one rule with a message needle.
    fn expect(&mut self, line: usize, marker: &str) {
        if let Some((rule, needle)) = marker.split_once(':') {
            let rule = rule.trim().to_owned();
            self.needles
                .extend([((line, rule.clone()), needle.trim().to_owned())]);
            self.expected.extend([(line, rule)]);
        } else {
            self.expected.extend(
                marker
                    .split(',')
                    .map(str::trim)
                    .filter(|rule| !rule.is_empty())
                    .map(|rule| (line, rule.to_owned())),
            );
        }
    }
}

fn parse_fixture(name: String, source: &str) -> Fixture {
    let mut fixture = Fixture {
        name,
        rules: Vec::new(),
        config: String::new(),
        sections: Vec::new(),
    };
    for raw in source.lines() {
        if let Some(rules) = raw.strip_prefix("//@ rules:") {
            fixture.rules = rules
                .split(',')
                .map(|rule| rule.trim().to_owned())
                .collect();
            continue;
        }
        if let Some(line) = raw.strip_prefix("//@ config:") {
            fixture.config.push_str(line.trim());
            fixture.config.push('\n');
            continue;
        }
        if let Some(path) = raw.strip_prefix("//@ file:") {
            fixture.sections.push(Section {
                path: path.trim().to_owned(),
                text: String::new(),
                expected: Expected::new(),
                needles: BTreeMap::new(),
            });
            continue;
        }
        let Some(section) = fixture.sections.last_mut() else {
            continue;
        };
        let line = section.text.lines().count() + 1;
        let (code, marker) = raw.rsplit_once("//~").unwrap_or((raw, ""));
        section.expect(line, marker);
        section.text.push_str(code.trim_end());
        section.text.push('\n');
    }
    fixture
}

fn read_fixtures(dir: &Path) -> Result<Vec<Fixture>, Error> {
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(Error::at(dir))? {
        let path = entry.map_err(Error::at(dir))?.path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            paths.push(path);
        }
    }
    paths.sort();
    paths
        .iter()
        .map(|path| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let text = std::fs::read_to_string(path).map_err(Error::at(path))?;
            Ok(parse_fixture(name, &text))
        })
        .collect()
}

/// Mismatches of one fixture, as readable lines.
fn run_fixture(fixture: &Fixture, checks: &[Box<dyn Check>]) -> Vec<String> {
    let name = &fixture.name;
    let infos = match Rules::collect(checks) {
        Ok(infos) => infos,
        Err(error) => return vec![error.to_string()],
    };
    let mut config = match Config::parse(&fixture.config, &infos) {
        Ok(config) => config,
        Err(error) => return vec![format!("{name}: {error}")],
    };
    let mut problems = Vec::new();
    for compared in &fixture.rules {
        match infos.iter().find(|spec| spec.name == compared) {
            Some(spec) => config.enable(spec.name),
            None if compared == LINT_ALLOW => {}
            None => problems.push(format!(
                "{name}: `//@ rules:` names unknown rule `{compared}`"
            )),
        }
    }
    let rules = Rules::new(infos, &config);
    problems.extend(compare_sections(fixture, checks, &rules, &config));
    problems
}

fn compare_sections(
    fixture: &Fixture,
    checks: &[Box<dyn Check>],
    rules: &Rules<'_>,
    config: &Config,
) -> Vec<String> {
    let name = &fixture.name;
    let locations: Vec<Location> = fixture
        .sections
        .iter()
        .map(|section| Location::in_package("fixture", &section.path))
        .collect();
    let refs: Vec<SourceRef<'_>> = fixture
        .sections
        .iter()
        .zip(&locations)
        .map(|(section, location)| SourceRef {
            path: &section.path,
            text: &section.text,
            location,
        })
        .collect();
    let project = Project::build(&refs);
    let mut problems = Vec::new();
    for (section, source) in fixture.sections.iter().zip(&refs) {
        let file = SourceFile::new(source, &project, &config.options);
        let diags: Vec<lint::Diag> = lint::lint_file(&file, checks, rules)
            .into_iter()
            .filter(|diag| fixture.rules.iter().any(|rule| rule == diag.rule))
            .collect();
        let actual: Expected = diags
            .iter()
            .map(|diag| (diag.line, diag.rule.to_owned()))
            .collect();
        for ((line, rule), needle) in &section.needles {
            let worded = diags
                .iter()
                .filter(|diag| diag.line == *line && diag.rule == rule)
                .any(|diag| diag.msg.contains(needle.as_str()));
            if actual.contains(&(*line, rule.clone())) && !worded {
                problems.push(format!(
                    "{name} {}:{line}: {rule} found, but its message lacks `{needle}`",
                    section.path
                ));
            }
        }
        for (line, rule) in actual.difference(&section.expected) {
            problems.push(format!("{name} {}:{line}: unexpected {rule}", section.path));
        }
        for (line, rule) in section.expected.difference(&actual) {
            problems.push(format!("{name} {}:{line}: missing {rule}", section.path));
        }
    }
    problems
}

fn failing_case_missing(fixtures: &[Fixture], rule: &str) -> bool {
    !fixtures
        .iter()
        .flat_map(|fixture| &fixture.sections)
        .flat_map(|section| &section.expected)
        .any(|(_, expected)| expected == rule)
}

/// A non-blank file, compared against the rule, where it stays quiet.
fn clean_case_missing(fixtures: &[Fixture], rule: &str) -> bool {
    !fixtures
        .iter()
        .filter(|fixture| fixture.rules.iter().any(|compared| compared == rule))
        .flat_map(|fixture| &fixture.sections)
        .any(|section| {
            !section.text.trim().is_empty()
                && !section
                    .expected
                    .iter()
                    .any(|(_, expected)| expected == rule)
        })
}

/// Whether the harness demands a `why` and a `fix` on every rule it tests; mirrors
/// `require-why-and-fix` in `deslopfy.toml`, so a project that turned that off says so here too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Explanations {
    /// An empty `why` or `fix` is a problem; the default of [`check_fixtures`].
    Required,
    /// Empty `why` and `fix` are allowed.
    Optional,
}

/// Runs every fixture in `dir` against `checks` and returns the problems, empty when all pass.
///
/// Problems are findings that were not expected, expected findings that did not come, rules
/// of `checks` that lack a failing or a clean case, and rules with an empty `why` or `fix`. A
/// test asserts the result is empty, so the report lists everything wrong at once. Use
/// [`check_fixtures_with`] with [`Explanations::Optional`] when the project sets
/// `require-why-and-fix = false`.
#[must_use]
pub fn check_fixtures(dir: &Path, checks: &[Box<dyn Check>]) -> Vec<String> {
    check_fixtures_with(dir, checks, Explanations::Required)
}

/// [`check_fixtures`] with the explanation requirement chosen by the caller.
#[must_use]
pub fn check_fixtures_with(
    dir: &Path,
    checks: &[Box<dyn Check>],
    explanations: Explanations,
) -> Vec<String> {
    let fixtures = match read_fixtures(dir) {
        Ok(fixtures) if fixtures.is_empty() => {
            return vec![format!("no fixtures found in {}", dir.display())];
        }
        Ok(fixtures) => fixtures,
        Err(error) => return vec![error.to_string()],
    };
    let mut problems: Vec<String> = fixtures
        .iter()
        .flat_map(|fixture| run_fixture(fixture, checks))
        .collect();
    let infos = match Rules::collect(checks) {
        Ok(infos) => infos,
        Err(error) => return vec![error.to_string()],
    };
    for spec in &infos {
        let missing = spec.missing_explanation();
        if explanations == Explanations::Required && !missing.is_empty() {
            problems.push(format!(
                "rule `{}` is missing {}: fill them in its `RuleInfo` (why it matters, how to fix)",
                spec.name,
                missing.join(" and ")
            ));
        }
        if failing_case_missing(&fixtures, spec.name) {
            problems.push(format!(
                "rule `{}` has no failing case: add a `//~ {}` line",
                spec.name, spec.name
            ));
        }
        if clean_case_missing(&fixtures, spec.name) {
            problems.push(format!("rule `{}` has no clean case: add a file that `//@ rules:` compares and expects nothing from", spec.name));
        }
    }
    problems
}
