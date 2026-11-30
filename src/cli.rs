//! The command line behind `cargo deslopfy`. Exit codes are the contract CI relies on: 0 clean,
//! 1 findings, 2 a usage or configuration error, so a broken setup never reads as a clean run.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use crate::baseline;
use crate::check::{Check, SourceFile};
use crate::config::Config;
use crate::diff::Changed;
use crate::error::Error;
use crate::lint::{self, Diag, LINT_ALLOW, Project, Rules, SourceRef};
use crate::workspace::{self, File};

const EXIT_FINDINGS: u8 = 1;
const EXIT_USAGE: u8 = 2;

const USAGE: &str = "usage: cargo deslopfy [lint] [--format text|json] [--changed-since <git rev>] | cargo deslopfy measure <rule> | cargo deslopfy rules | cargo deslopfy baseline";

/// How `lint` prints its findings: one line each for people, or one JSON document for tools.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Text,
    Json,
}

struct LintArgs {
    format: Format,
    /// Report only findings on lines changed since this git revision.
    changed_since: Option<String>,
}

enum Command {
    Lint(LintArgs),
    Measure(String),
    Rules,
    Baseline,
    Help,
}

type Outcome = Result<ExitCode, Error>;

/// Runs the command line with the built-in rules plus `extra`.
///
/// The extra checks count as built in for `rules`, `measure`, `deslopfy.toml` and `lint-allow`.
/// This is how a project ships its own rules: a binary whose `main` is
/// `run_with(vec![Box::new(MyRules)])`.
#[must_use]
pub fn run_with(extra: Vec<Box<dyn Check>>) -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut checks = vec![lint::builtin()];
    checks.extend(extra);
    match run(&args, &checks) {
        Ok(code) => code,
        Err(error) => fail(&error),
    }
}

fn fail(error: &Error) -> ExitCode {
    // a closed stderr leaves nobody to tell, so the exit code is all that is left
    writeln!(std::io::stderr(), "deslopfy: {error}").unwrap_or(());
    ExitCode::from(EXIT_USAGE)
}

fn parse_args(args: &[String]) -> Result<Command, Error> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["measure", rule] => Ok(Command::Measure((*rule).to_owned())),
        ["rules"] => Ok(Command::Rules),
        ["baseline"] => Ok(Command::Baseline),
        ["help" | "--help" | "-h"] => Ok(Command::Help),
        ["lint", flags @ ..] | flags => lint_args(flags).map(Command::Lint),
    }
}

fn lint_args(flags: &[&str]) -> Result<LintArgs, Error> {
    let mut parsed = LintArgs {
        format: Format::Text,
        changed_since: None,
    };
    let mut rest = flags.iter();
    while let Some(flag) = rest.next() {
        match (*flag, rest.next()) {
            ("--format", Some(&"text")) => parsed.format = Format::Text,
            ("--format", Some(&"json")) => parsed.format = Format::Json,
            ("--changed-since", Some(rev)) => parsed.changed_since = Some((*rev).to_owned()),
            _ => return Err(Error::Setup(USAGE.to_owned())),
        }
    }
    Ok(parsed)
}

fn run(args: &[String], checks: &[Box<dyn Check>]) -> Outcome {
    // cargo hands the subcommand name to the binary as its first argument, so `cargo deslopfy
    // rules` arrives as `deslopfy rules`
    let args = args.strip_prefix(&["deslopfy".to_owned()]).unwrap_or(args);
    let command = parse_args(args)?;
    let infos = Rules::collect(checks)?;
    if let Command::Measure(rule) = &command
        && rule != LINT_ALLOW
        && !infos.iter().any(|spec| spec.name == rule)
    {
        let valid: Vec<&str> = infos
            .iter()
            .map(|spec| spec.name)
            .chain([LINT_ALLOW])
            .collect();
        return Err(Error::Setup(format!(
            "unknown rule `{rule}`\nrules: {}",
            valid.join(", ")
        )));
    }
    if matches!(command, Command::Help) {
        writeln!(std::io::stdout(), "{USAGE}")?;
        return Ok(ExitCode::SUCCESS);
    }
    let workspace = workspace::load(Path::new("."))?;
    let mut config = Config::load(&workspace.root, &infos)?;
    config.check_explanations(&infos)?;
    if let Command::Measure(rule) = &command
        && let Some(spec) = infos.iter().find(|spec| spec.name == rule)
    {
        // sizing a rule is how one decides to turn it on, so it must run while still off
        config.enable(spec.name);
    }
    let rules = Rules::new(infos, &config);
    if matches!(command, Command::Rules) {
        return list_rules(&rules);
    }
    let files = workspace::exclude(workspace.files, &config.exclude)?;
    let (found, broken) = diagnostics(&files, &config, &rules, checks);
    warn_syntax_errors(&broken)?;
    match command {
        Command::Measure(rule) => measure(&files, &found, &rules, &rule),
        Command::Baseline => write_baseline(&workspace.root, &found),
        Command::Lint(lint_args) => {
            let kept = baseline::apply(found, &baseline::load(&workspace.root)?);
            lint_report(&workspace.root, &lint_args, kept, files.len())
        }
        Command::Rules | Command::Help => Ok(ExitCode::SUCCESS),
    }
}

/// A file the parser could not read whole is still linted, so say which, or its missing
/// findings would pass for a clean file.
fn warn_syntax_errors(broken: &[SyntaxError]) -> Result<(), Error> {
    let mut err = std::io::stderr().lock();
    for (path, line, error) in broken {
        writeln!(
            err,
            "deslopfy: warning: {path}:{line}: syntax error ({error}); the file is linted as far as it parses, so findings after it may be missing"
        )?;
    }
    Ok(())
}

/// Path, line and message of the first syntax error of a file.
type SyntaxError = (String, usize, String);

fn diagnostics(
    files: &[File],
    config: &Config,
    rules: &Rules<'_>,
    checks: &[Box<dyn Check>],
) -> (Vec<(String, Diag)>, Vec<SyntaxError>) {
    let refs: Vec<SourceRef<'_>> = files
        .iter()
        .map(|file| SourceRef {
            path: &file.path,
            text: &file.text,
            location: &file.location,
        })
        .collect();
    let project = Project::build(&refs);
    let lint_one = |source: &SourceRef<'_>| {
        let file = SourceFile::new(source, &project, &config.options);
        let found: Vec<(String, Diag)> = lint::lint_file(&file, checks, rules)
            .into_iter()
            .map(|diag| (source.path.to_owned(), diag))
            .collect();
        let broken = lint::first_syntax_error(source.text)
            .map(|(line, error)| (source.path.to_owned(), line, error));
        (found, broken)
    };
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let chunk = refs.len().div_ceil(workers).max(1);
    std::thread::scope(|scope| {
        let handles: Vec<_> = refs
            .chunks(chunk)
            .map(|part| scope.spawn(move || part.iter().map(lint_one).collect::<Vec<_>>()))
            .collect();
        let mut found = Vec::new();
        let mut broken = Vec::new();
        for handle in handles {
            // re-raised because a check that panicked must not pass for one that found nothing
            let part = handle
                .join()
                .unwrap_or_else(|panicked| std::panic::resume_unwind(panicked));
            for (file_found, file_broken) in part {
                found.extend(file_found);
                broken.extend(file_broken);
            }
        }
        (found, broken)
    })
}

/// Prints what is left after the baseline, narrowed to changed lines by `--changed-since`.
fn lint_report(
    root: &Path,
    lint_args: &LintArgs,
    kept: baseline::Outcome,
    file_count: usize,
) -> Outcome {
    let reported = match &lint_args.changed_since {
        Some(rev) => {
            let changed = Changed::since(root, rev)?;
            kept.reported
                .into_iter()
                .filter(|(path, diag)| changed.contains(path, diag.line))
                .collect()
        }
        None => kept.reported,
    };
    let report = Report {
        found: &reported,
        shrunk: &kept.shrunk,
        file_count,
    };
    match lint_args.format {
        Format::Text => report.text(),
        Format::Json => report.json(),
    }
}

/// What `lint` found, after the baseline and `--changed-since`.
struct Report<'a> {
    found: &'a [(String, Diag)],
    shrunk: &'a [(String, String, usize, usize)],
    file_count: usize,
}

#[derive(serde::Serialize)]
struct JsonFinding<'a> {
    path: &'a str,
    line: usize,
    column: usize,
    rule: &'a str,
    message: &'a str,
}

#[derive(serde::Serialize)]
struct JsonStale<'a> {
    path: &'a str,
    rule: &'a str,
    baseline: usize,
    now: usize,
}

#[derive(serde::Serialize)]
struct JsonReport<'a> {
    findings: Vec<JsonFinding<'a>>,
    stale_baseline: Vec<JsonStale<'a>>,
    files: usize,
}

impl Report<'_> {
    fn exit_code(&self) -> ExitCode {
        if self.found.is_empty() && self.shrunk.is_empty() {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(EXIT_FINDINGS)
        }
    }

    fn text(&self) -> Outcome {
        let mut out = std::io::stdout().lock();
        for (path, diag) in self.found {
            writeln!(
                out,
                "{path}:{}:{}: [{}] {}",
                diag.line, diag.column, diag.rule, diag.msg
            )?;
        }
        for (path, rule, was, now) in self.shrunk {
            writeln!(
                out,
                "{path}: [{rule}] fell from {was} to {now} finding(s), so the baseline is stale and would let it grow back; run `cargo deslopfy baseline` to shrink it"
            )?;
        }
        writeln!(
            out,
            "deslopfy: {} violation(s) in {} file(s)",
            self.found.len() + self.shrunk.len(),
            self.file_count
        )?;
        Ok(self.exit_code())
    }

    /// One JSON document on stdout, so editors and CI annotations need not parse the text.
    fn json(&self) -> Outcome {
        let document = JsonReport {
            findings: self
                .found
                .iter()
                .map(|(path, diag)| JsonFinding {
                    path,
                    line: diag.line,
                    column: diag.column,
                    rule: diag.rule,
                    message: &diag.msg,
                })
                .collect(),
            stale_baseline: self
                .shrunk
                .iter()
                .map(|(path, rule, was, now)| JsonStale {
                    path,
                    rule,
                    baseline: *was,
                    now: *now,
                })
                .collect(),
            files: self.file_count,
        };
        let mut out = std::io::stdout().lock();
        serde_json::to_writer_pretty(&mut out, &document).map_err(Error::Json)?;
        writeln!(out)?;
        Ok(self.exit_code())
    }
}

fn write_baseline(root: &Path, found: &[(String, Diag)]) -> Outcome {
    let counts = baseline::count(found);
    baseline::write(root, &counts)?;
    let total: usize = counts.values().flat_map(BTreeMap::values).sum();
    writeln!(
        std::io::stdout(),
        "deslopfy: wrote {} with {total} finding(s) in {} file(s)",
        baseline::FILE_NAME,
        counts.len()
    )?;
    Ok(ExitCode::SUCCESS)
}

fn list_rules(rules: &Rules<'_>) -> Outcome {
    let width = rules
        .infos()
        .iter()
        .map(|spec| spec.name.len())
        .max()
        .unwrap_or_default();
    let mut out = std::io::stdout().lock();
    for spec in rules.infos() {
        let state = if rules.is_enabled(spec.name) {
            "on"
        } else {
            "off"
        };
        writeln!(
            out,
            "{:<width$}  {:<7}  {state:<3}  {}",
            spec.name,
            spec.tier.label(),
            spec.summary
        )?;
        for (label, text) in [("why", spec.why), ("fix", spec.fix)] {
            if !text.trim().is_empty() {
                writeln!(out, "{:<width$}  {label}: {}", "", text.trim())?;
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Counts one rule's findings by file and by message, to size a rule before relying on it, then
/// lists the `lint-allow`s for it, since a rule that is mostly allowed is not really enforced.
fn measure(files: &[File], found: &[(String, Diag)], rules: &Rules<'_>, rule: &str) -> Outcome {
    let mut by_file: BTreeMap<&str, usize> = BTreeMap::new();
    let mut by_msg: BTreeMap<&str, usize> = BTreeMap::new();
    for (path, diag) in found.iter().filter(|(_, diag)| diag.rule == rule) {
        *by_file.entry(path).or_default() += 1;
        *by_msg.entry(&diag.msg).or_default() += 1;
    }
    let mut out = std::io::stdout().lock();
    writeln!(
        out,
        "{rule}: {} finding(s)",
        by_file.values().sum::<usize>()
    )?;
    for (path, count) in &by_file {
        writeln!(out, "  {count:>4}  {path}")?;
    }
    let mut ranked: Vec<(&&str, &usize)> = by_msg.iter().collect();
    ranked.sort_by(|left, right| right.1.cmp(left.1).then(left.0.cmp(right.0)));
    for (msg, count) in ranked {
        writeln!(out, "  {count:>4}  {msg}")?;
    }
    let allows: Vec<(&str, lint::Allow)> = files
        .iter()
        .flat_map(|file| {
            lint::allows(&file.text, rules)
                .into_iter()
                .map(|allow| (file.path.as_str(), allow))
        })
        .filter(|(_, allow)| allow.rule == rule)
        .collect();
    writeln!(out, "lint-allow({rule}): {} allow(s)", allows.len())?;
    for (path, allow) in allows {
        writeln!(out, "  {path}:{}: {}", allow.line, allow.reason)?;
    }
    Ok(ExitCode::SUCCESS)
}
