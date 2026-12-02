//! The fixture harness, public so a project's own rules are tested the way deslopfy's are.
//!
//! A fixture is a `.rs` file in one directory:
//! - `//@ rules: a, b` once: only these rules are compared, and they are switched on whatever
//!   their tier, so other rules' findings in the snippets do not make the fixture brittle.
//! - `//@ config: <toml line>` any number of times: lines of a `deslopfy.toml`, e.g.
//!   `//@ config: options.magic-number.exempt-callees = ["Constraint"]`.
//! - `//@ rust-version: 1.56` once: the package's declared minimum Rust version, for every file
//!   of the fixture; without it files have none.
//! - `//@ publish: false` once: the package is not published, as with `publish = false` in
//!   `Cargo.toml`; without it the package is published, as cargo's default.
//! - `//@ file: src/x.rs` starts a source file; all files of a fixture form one project, and
//!   the path decides which crate and module the file is in. Code before the first `//@ file:`
//!   is `src/lib.rs`, so a fixture of one file needs no header.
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

/// Where code before any `//@ file:` goes: dropping it would let a fixture test nothing.
const DEFAULT_PATH: &str = "src/lib.rs";

struct Section {
    path: String,
    text: String,
    expected: Expected,
    /// Text a finding's message must contain, by the `(line, rule)` it was written for.
    needles: BTreeMap<(usize, String), String>,
    /// The fixture file's line of each line of `text`, since header lines can sit anywhere.
    origin: Vec<usize>,
}

struct Fixture {
    name: String,
    rules: Vec<String>,
    config: String,
    rust_version: Option<String>,
    published: bool,
    sections: Vec<Section>,
    problems: Vec<String>,
}

impl Section {
    fn new(path: &str) -> Self {
        Self {
            path: path.to_owned(),
            text: String::new(),
            expected: Expected::new(),
            needles: BTreeMap::new(),
            origin: Vec::new(),
        }
    }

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

    /// `name:fixture line (path:section line)`, so both the file to open and the line to look at
    /// are on screen.
    fn place(&self, name: &str, line: usize) -> String {
        let fixture_line = line
            .checked_sub(1)
            .and_then(|index| self.origin.get(index))
            .copied()
            .unwrap_or(line);
        format!("{name}:{fixture_line} ({}:{line})", self.path)
    }
}

/// Directives a `//@` line may start with.
const DIRECTIVES: [&str; 5] = ["rules", "rust-version", "publish", "config", "file"];

fn is_unknown_directive(line: &str) -> bool {
    line.strip_prefix("//@").is_some_and(|directive| {
        let word = directive.split([':', ' ']).find(|part| !part.is_empty());
        !word.is_some_and(|word| DIRECTIVES.contains(&word))
    })
}

fn unknown_directive(name: &str, index: usize, line: &str) -> String {
    format!(
        "{name}:{}: unknown directive `{}`; use one of //@ rules:, //@ config:, //@ rust-version:, //@ publish: or //@ file:",
        index + 1,
        line.trim_end()
    )
}

/// Applies `raw` to the fixture when it is a known `//@` directive, and says whether it was one.
fn apply_directive(fixture: &mut Fixture, raw: &str) -> bool {
    if let Some(rules) = raw.strip_prefix("//@ rules:") {
        fixture.rules = rules
            .split(',')
            .map(|rule| rule.trim().to_owned())
            .collect();
    } else if let Some(version) = raw.strip_prefix("//@ rust-version:") {
        fixture.rust_version = Some(version.trim().to_owned());
    } else if let Some(value) = raw.strip_prefix("//@ publish:") {
        fixture.published = value.trim() != "false";
    } else if let Some(line) = raw.strip_prefix("//@ config:") {
        fixture.config.push_str(line.trim());
        fixture.config.push('\n');
    } else if let Some(path) = raw.strip_prefix("//@ file:") {
        fixture.sections.push(Section::new(path.trim()));
    } else {
        return false;
    }
    true
}

fn parse_fixture(name: String, source: &str) -> Fixture {
    let mut fixture = Fixture {
        name,
        rules: Vec::new(),
        config: String::new(),
        rust_version: None,
        published: true,
        sections: Vec::new(),
        problems: Vec::new(),
    };
    for (index, raw) in source.lines().enumerate() {
        if is_unknown_directive(raw) {
            fixture
                .problems
                .push(unknown_directive(&fixture.name, index, raw));
            continue;
        }
        if apply_directive(&mut fixture, raw) {
            continue;
        }
        if fixture.sections.is_empty() && !raw.trim().is_empty() {
            fixture.sections.push(Section::new(DEFAULT_PATH));
        }
        let Some(section) = fixture.sections.last_mut() else {
            continue;
        };
        let line = section.text.lines().count() + 1;
        let (code, marker) = raw.rsplit_once("//~").unwrap_or((raw, ""));
        section.expect(line, marker);
        section.origin.push(index + 1);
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
    let mut problems = fixture.problems.clone();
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
            rust_version: fixture.rust_version.as_deref(),
            published: fixture.published,
        })
        .collect();
    let project = Project::build(&refs);
    let mut problems = Vec::new();
    for (section, source) in fixture.sections.iter().zip(&refs) {
        let file = SourceFile::new(source, &project, &config.options);
        let diags: Vec<lint::Diag> = match lint::lint_file(&file, checks, rules) {
            Ok(diags) => diags
                .into_iter()
                .filter(|diag| fixture.rules.iter().any(|rule| rule == diag.rule))
                .collect(),
            Err(error) => {
                problems.push(format!("{name}: {error}"));
                continue;
            }
        };
        problems.extend(compare_section(name, section, &diags));
    }
    problems
}

/// What one file of a fixture found against what its `//~` markers expect.
fn compare_section(name: &str, section: &Section, diags: &[lint::Diag]) -> Vec<String> {
    let mut problems = Vec::new();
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
                "{}: {rule} found, but its message lacks `{needle}`",
                section.place(name, *line)
            ));
        }
    }
    for (line, rule) in actual.difference(&section.expected) {
        problems.push(format!("{}: unexpected {rule}", section.place(name, *line)));
    }
    for (line, rule) in section.expected.difference(&actual) {
        problems.push(format!("{}: missing {rule}", section.place(name, *line)));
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
    verify(dir, checks, &own_rules(checks), explanations)
}

/// [`check_fixtures`] with the built-in rules running next to `checks`.
///
/// For testing a check whose [`Check::exempts`] changes what a built-in rule reports. Only the
/// rules of `checks` need a failing and a clean case; the built-in ones are not the project's to
/// prove.
#[must_use]
pub fn check_fixtures_with_builtin(
    dir: &Path,
    checks: Vec<Box<dyn Check>>,
    explanations: Explanations,
) -> Vec<String> {
    let own = own_rules(&checks);
    let all: Vec<Box<dyn Check>> = std::iter::once(lint::builtin()).chain(checks).collect();
    verify(dir, &all, &own, explanations)
}

fn own_rules(checks: &[Box<dyn Check>]) -> Vec<&'static str> {
    checks
        .iter()
        .flat_map(|check| check.rules())
        .map(|spec| spec.name)
        .collect()
}

/// Runs the fixtures against `checks`; `own` are the rules that must also have both cases.
fn verify(
    dir: &Path,
    checks: &[Box<dyn Check>],
    own: &[&str],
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
    for spec in infos.iter().filter(|spec| own.contains(&spec.name)) {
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

#[cfg(test)]
mod tests {
    use super::{parse_fixture, run_fixture};
    use crate::check::{Check, Finding, SourceFile};
    use crate::lint::Findings;
    use crate::rules::{RuleInfo, Tier};

    /// A custom check named `name` that does `act` on every file.
    struct Probe {
        rules: &'static [RuleInfo],
        act: fn(&SourceFile<'_>, &mut Findings<'_>),
    }

    impl Check for Probe {
        fn rules(&self) -> &'static [RuleInfo] {
            self.rules
        }

        fn check(&self, file: &SourceFile<'_>, out: &mut Findings<'_>) {
            (self.act)(file, out);
        }
    }

    static GOOD: [RuleInfo; 1] = [RuleInfo::new("probe-rule", Tier::Default, "s", "w", "f")];
    static BAD_NAME: [RuleInfo; 1] = [RuleInfo::new("Bad Name)", Tier::Default, "s", "w", "f")];
    static RESERVED: [RuleInfo; 1] = [RuleInfo::new("lint-allow", Tier::Default, "s", "w", "f")];
    static EMPTY: [RuleInfo; 1] = [RuleInfo::new("", Tier::Default, "s", "w", "f")];

    fn problems_of(
        rules: &'static [RuleInfo],
        act: fn(&SourceFile<'_>, &mut Findings<'_>),
    ) -> Vec<String> {
        let fixture = parse_fixture(
            "probe.rs".to_owned(),
            "//@ rules: probe-rule\npub fn first() {}\n",
        );
        let check: Box<dyn Check> = Box::new(Probe { rules, act });
        run_fixture(&fixture, &[crate::lint::builtin(), check])
    }

    #[test]
    fn rule_names_must_be_kebab_case_and_not_reserved() {
        for (rules, why) in [
            (&BAD_NAME, "not kebab-case"),
            (&RESERVED, "reserved"),
            (&EMPTY, "is empty"),
        ] {
            let problems = problems_of(rules, |_, _| {});
            assert!(
                problems.iter().any(|problem| problem.contains(why)),
                "{why}: {problems:?}"
            );
        }
    }

    #[test]
    fn reporting_an_undeclared_rule_is_an_error() {
        let problems = problems_of(&GOOD, |file, out| {
            out.report(file.tree(), "not-declared", "x");
        });
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("`not-declared`") && problem.contains("declares")),
            "{problems:?}"
        );
    }

    #[test]
    fn a_panicking_check_names_its_rules_and_the_file() {
        let problems = problems_of(&GOOD, |_, _| panic!("boom"));
        assert!(
            problems.iter().any(|problem| problem.contains("probe-rule")
                && problem.contains("src/lib.rs")
                && problem.contains("boom")),
            "{problems:?}"
        );
    }

    #[test]
    fn an_offset_past_the_end_stays_on_the_last_line() {
        let fixture = parse_fixture(
            "offset.rs".to_owned(),
            "//@ rules: probe-rule\npub fn first() {} //~ probe-rule\n",
        );
        let check: Box<dyn Check> = Box::new(Probe {
            rules: &GOOD,
            act: |file, out| out.report(file.text().len() + 500, "probe-rule", "x"),
        });
        let problems = run_fixture(&fixture, &[crate::lint::builtin(), check]);
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn code_before_any_file_header_is_src_lib_and_still_checked() {
        let fixture = parse_fixture(
            "headerless.rs".to_owned(),
            "//@ rules: todo-marker\npub fn wrong() -> i32 { 1 } //~ todo-marker\n",
        );
        let problems = run_fixture(&fixture, &[crate::lint::builtin()]);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("(src/lib.rs:1): missing todo-marker")),
            "a wrong expectation without `//@ file:` is reported: {problems:?}"
        );
    }

    static CORE: [RuleInfo; 1] = [RuleInfo::new("core-probe", Tier::Core, "s", "w", "f")];

    /// Reports each of `rules` on the first token and exempts what `when` accepts.
    struct Exempting {
        rules: &'static [RuleInfo],
        when: fn(&Finding) -> bool,
    }

    impl Check for Exempting {
        fn rules(&self) -> &'static [RuleInfo] {
            self.rules
        }

        fn check(&self, file: &SourceFile<'_>, out: &mut Findings<'_>) {
            for spec in self.rules {
                if let Some(first) = file.tree().first_token() {
                    out.report(&first, spec.name, "x");
                }
            }
        }

        fn exempts(&self, _file: &SourceFile<'_>, finding: &Finding) -> bool {
            (self.when)(finding)
        }
    }

    fn exempting(
        source: &str,
        rules: &'static [RuleInfo],
        when: fn(&Finding) -> bool,
    ) -> Vec<String> {
        let fixture = parse_fixture("exempt.rs".to_owned(), source);
        let check: Box<dyn Check> = Box::new(Exempting { rules, when });
        run_fixture(&fixture, &[crate::lint::builtin(), check])
    }

    #[test]
    fn an_exempted_finding_does_not_exist() {
        let problems = exempting(
            "//@ rules: probe-rule\npub fn first() {}\n",
            &GOOD,
            |finding| finding.rule() == "probe-rule",
        );
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn an_allow_on_an_exempted_finding_is_reported_as_useless() {
        let problems = exempting(
            "//@ rules: probe-rule, lint-allow\npub fn first() {} // lint-allow(probe-rule): exempt anyway here //~ lint-allow\n",
            &GOOD,
            |_| true,
        );
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn core_findings_are_never_offered_for_exemption() {
        let problems = exempting(
            "//@ rules: core-probe\npub fn first() {} //~ core-probe\n",
            &CORE,
            |_| true,
        );
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn a_panic_in_the_hook_names_the_rules_and_the_file() {
        let problems = exempting("//@ rules: probe-rule\npub fn first() {}\n", &GOOD, |_| {
            panic!("hook boom")
        });
        assert!(
            problems.iter().any(|problem| problem.contains("probe-rule")
                && problem.contains("src/lib.rs")
                && problem.contains("hook boom")),
            "{problems:?}"
        );
    }
}

#[cfg(test)]
mod line_tests {
    use super::{parse_fixture, run_fixture};

    #[test]
    fn a_problem_shows_the_fixture_line_and_the_section_line() {
        let fixture = parse_fixture(
            "nohdr.rs".to_owned(),
            "//@ rules: todo-marker\n\npub fn a() {}\npub fn wrong() -> i32 { 1 } //~ todo-marker\n",
        );
        let problems = run_fixture(&fixture, &[crate::lint::builtin()]);
        assert!(
            problems.iter().any(
                |problem| problem.starts_with("nohdr.rs:4 (src/lib.rs:2): missing todo-marker")
            ),
            "{problems:?}"
        );
    }

    #[test]
    fn an_unknown_directive_is_a_problem_naming_it() {
        let fixture = parse_fixture(
            "typo.rs".to_owned(),
            "//@ rules: todo-marker\n//@ confg: options.x = 1\npub fn a() {}\n",
        );
        let problems = run_fixture(&fixture, &[crate::lint::builtin()]);
        assert!(
            problems
                .iter()
                .any(|problem| problem.starts_with("typo.rs:2:") && problem.contains("//@ confg:")),
            "{problems:?}"
        );
    }
}
