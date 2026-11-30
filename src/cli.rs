//! The command line behind `cargo deslopfy`. Exit codes are the contract CI relies on: 0 clean,
//! 1 findings, 2 a usage or configuration error, so a broken setup never reads as a clean run.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use crate::baseline;
use crate::check::{Check, SourceFile};
use crate::config::{Config, FILE_NAME};
use crate::diff::Changed;
use crate::error::Error;
use crate::lint::{self, Diag, LINT_ALLOW, Project, Rules, SourceRef};
use crate::rules::RuleInfo;
use crate::workspace::{self, File};

const EXIT_FINDINGS: u8 = 1;
const EXIT_USAGE: u8 = 2;

const USAGE: &str = "usage: cargo deslopfy [lint] [--format text|json|github] [--changed-since <git rev>] | cargo deslopfy measure <rule> | cargo deslopfy rules | cargo deslopfy baseline | cargo deslopfy --version";

/// How `lint` prints its findings: one line each for people, one JSON document for tools, or
/// one workflow command each for GitHub pull-request annotations.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Text,
    Json,
    Github,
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
    Version,
}

type Outcome = Result<ExitCode, Error>;

/// Runs the command line with the built-in rules plus `extra`.
///
/// The extra checks count as built in for `rules`, `measure`, `deslopfy.toml` and `lint-allow`.
/// This is how a project ships its own rules: a binary whose `main` is
/// `run_with(vec![Box::new(MyRules)])`.
#[must_use]
pub fn run_with(extra: Vec<Box<dyn Check>>) -> ExitCode {
    let mut invocation = std::env::args();
    let program = Program::from_argv0(invocation.next().as_deref());
    let args: Vec<String> = invocation.collect();
    let mut checks = vec![lint::builtin()];
    checks.extend(extra);
    match run(&program, &args, &checks) {
        Ok(code) => code,
        Err(error) => fail(&program, &error),
    }
}

/// How the binary was invoked, so a project's own `cargo-mylint` works as `cargo mylint`
/// and its messages name that command instead of `cargo deslopfy`.
struct Program {
    /// The subcommand cargo passes as the first argument: the binary name without `cargo-`.
    subcommand: String,
    /// What the user types: `cargo mylint`, or the bare binary name when it is no cargo
    /// subcommand.
    invoked: String,
}

impl Program {
    fn from_argv0(argv0: Option<&str>) -> Self {
        let stem = argv0
            .map(Path::new)
            .and_then(Path::file_stem)
            .and_then(|stem| stem.to_str())
            .unwrap_or("cargo-deslopfy");
        stem.strip_prefix("cargo-").map_or_else(
            || Self {
                subcommand: stem.to_owned(),
                invoked: stem.to_owned(),
            },
            |subcommand| Self {
                subcommand: subcommand.to_owned(),
                invoked: format!("cargo {subcommand}"),
            },
        )
    }

    /// `text` with the built-in command name replaced by this one.
    fn named(&self, text: &str) -> String {
        text.replace("cargo deslopfy", &self.invoked)
    }

    /// The crate version, under the name the binary goes by.
    fn version(&self) -> String {
        let version = env!("CARGO_PKG_VERSION");
        if self.subcommand == "deslopfy" {
            format!("deslopfy {version}")
        } else {
            format!("{} (deslopfy {version})", self.subcommand)
        }
    }
}

fn fail(program: &Program, error: &Error) -> ExitCode {
    // a closed stderr leaves nobody to tell, so the exit code is all that is left
    writeln!(
        std::io::stderr(),
        "{}: {}",
        program.subcommand,
        program.named(&error.to_string())
    )
    .unwrap_or(());
    ExitCode::from(EXIT_USAGE)
}

fn parse_args(args: &[String]) -> Result<Command, Error> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["measure", rule] => Ok(Command::Measure((*rule).to_owned())),
        ["rules"] => Ok(Command::Rules),
        ["baseline"] => Ok(Command::Baseline),
        ["help" | "--help" | "-h"] => Ok(Command::Help),
        ["--version" | "-V"] => Ok(Command::Version),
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
            ("--format", Some(&"github")) => parsed.format = Format::Github,
            ("--changed-since", Some(rev)) => parsed.changed_since = Some((*rev).to_owned()),
            _ => return Err(Error::Setup(USAGE.to_owned())),
        }
    }
    Ok(parsed)
}

/// Terminal output holds these; in a file that also fails to parse they say it is not source.
const ESCAPE: char = '\u{1b}';

fn run(program: &Program, args: &[String], checks: &[Box<dyn Check>]) -> Outcome {
    // cargo hands the subcommand name to the binary as its first argument, so `cargo deslopfy
    // rules` arrives as `deslopfy rules` and `cargo mylint rules` as `mylint rules`
    let args = args
        .strip_prefix(std::slice::from_ref(&program.subcommand))
        .unwrap_or(args);
    let command = parse_args(args)?;
    let infos = Rules::collect(checks)?;
    check_measure_rule(&command, &infos)?;
    if matches!(command, Command::Help) {
        writeln!(std::io::stdout(), "{}", program.named(USAGE))?;
        return Ok(ExitCode::SUCCESS);
    }
    if matches!(command, Command::Version) {
        writeln!(std::io::stdout(), "{}", program.version())?;
        return Ok(ExitCode::SUCCESS);
    }
    let mut workspace = workspace::load(Path::new("."))?;
    let mut config = Config::load(&workspace.root, &infos)?;
    config.check_explanations(&infos)?;
    enable_measured(&command, &infos, &mut config);
    warn_disabled_core(program, &config)?;
    let rules = Rules::new(infos, &config);
    if matches!(command, Command::Rules) {
        return list_rules(&rules, &config);
    }
    workspace.exclude(&config.exclude)?;
    warn_unreadable(program, &workspace.unreadable)?;
    let files = workspace.files;
    let (found, broken, skipped) = diagnostics(&files, &config, &rules, checks)?;
    warn_syntax_errors(program, &broken)?;
    warn_not_rust(program, &skipped)?;
    match command {
        Command::Measure(rule) => measure(&files, &found, &rules, &rule),
        Command::Baseline => write_baseline(program, &workspace.root, &found),
        Command::Lint(lint_args) => {
            let kept = baseline::apply(found, &baseline::load(&workspace.root)?);
            let kept = narrow(&workspace.root, &lint_args, kept)?;
            let report = Report {
                program,
                rules: &rules,
                found: &kept.reported,
                shrunk: &kept.shrunk,
                file_count: files.len(),
                disabled: config.disabled_core().collect(),
            };
            report.print(lint_args.format)
        }
        Command::Rules | Command::Help | Command::Version => Ok(ExitCode::SUCCESS),
    }
}

fn check_measure_rule(command: &Command, infos: &[RuleInfo]) -> Result<(), Error> {
    if let Command::Measure(rule) = command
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
    Ok(())
}

/// A core rule turned off in the config is the user's risk to take, so every run says so, or a
/// clean result would pass for full coverage.
fn warn_disabled_core(program: &Program, config: &Config) -> Result<(), Error> {
    let mut err = std::io::stderr().lock();
    for (rule, reason) in config.disabled_core() {
        writeln!(
            err,
            "{}: warning: {}",
            program.subcommand,
            disabled_message(rule, reason)
        )?;
    }
    Ok(())
}

fn disabled_message(rule: &str, reason: &str) -> String {
    let reason = if reason.is_empty() {
        "(no reason given)"
    } else {
        reason
    };
    format!("core rule {rule} is off ({FILE_NAME}): {reason}")
}

/// Sizing a rule is how one decides to turn it on, so it must run while still off.
fn enable_measured(command: &Command, infos: &[RuleInfo], config: &mut Config) {
    if let Command::Measure(rule) = command
        && let Some(spec) = infos.iter().find(|spec| spec.name == rule)
    {
        config.enable(spec.name);
    }
}

/// A file the parser could not read whole is still linted, so say which, or its missing
/// findings would pass for a clean file.
fn warn_syntax_errors(program: &Program, broken: &[SyntaxError]) -> Result<(), Error> {
    let mut err = std::io::stderr().lock();
    for (path, line, error) in broken {
        writeln!(
            err,
            "{}: warning: {path}:{line}: syntax error ({error}); the file is linted as far as it parses, so findings after it may be missing",
            program.subcommand
        )?;
    }
    Ok(())
}

/// A file full of terminal escapes or broken on its first line is not Rust, so it yields no
/// findings; say so, or it would pass for a clean file.
fn warn_not_rust(program: &Program, skipped: &[String]) -> Result<(), Error> {
    let mut err = std::io::stderr().lock();
    for path in skipped {
        writeln!(
            err,
            "{}: warning: {path}: skipped because it is not Rust source",
            program.subcommand
        )?;
    }
    Ok(())
}

/// A file that is not UTF-8 cannot be parsed, so say which is skipped, or its missing findings
/// would pass for a clean file.
fn warn_unreadable(program: &Program, unreadable: &[String]) -> Result<(), Error> {
    let mut err = std::io::stderr().lock();
    for path in unreadable {
        writeln!(
            err,
            "{}: warning: {path}: not valid UTF-8, so the file is skipped and its findings are missing; convert it to UTF-8 or list it in paths.exclude",
            program.subcommand
        )?;
    }
    Ok(())
}

/// Every finding by path, the files that did not parse whole, and the files skipped as not Rust.
type Linted = (Vec<(String, Diag)>, Vec<SyntaxError>, Vec<String>);

/// Path, line and message of the first syntax error of a file.
type SyntaxError = (String, usize, String);

/// Not Rust when it fails to parse from its first line, or fails anywhere and holds an escape
/// code; a file that parses whole is Rust even with an escape code in a literal.
fn not_rust(text: &str, first_error: Option<&(usize, String)>) -> bool {
    first_error.is_some_and(|(line, _)| *line == 1 || text.contains(ESCAPE))
}

fn diagnostics(
    files: &[File],
    config: &Config,
    rules: &Rules<'_>,
    checks: &[Box<dyn Check>],
) -> Result<Linted, Error> {
    let refs: Vec<SourceRef<'_>> = files
        .iter()
        .map(|file| SourceRef {
            path: &file.path,
            text: &file.text,
            location: &file.location,
            rust_version: file.rust_version.as_deref(),
        })
        .collect();
    let project = Project::build(&refs);
    let lint_one = |source: &SourceRef<'_>| {
        let file = SourceFile::new(source, &project, &config.options);
        let first_error = project
            .parse_of(source.path)
            .and_then(|parsed| lint::first_syntax_error(parsed, source.text));
        if not_rust(source.text, first_error.as_ref()) {
            return (Ok(Vec::new()), None, Some(source.path.to_owned()));
        }
        let found: Result<Vec<(String, Diag)>, Error> =
            lint::lint_file(&file, checks, rules).map(|diags| {
                diags
                    .into_iter()
                    .map(|diag| (source.path.to_owned(), diag))
                    .collect()
            });
        let broken = first_error.map(|(line, error)| (source.path.to_owned(), line, error));
        (found, broken, None)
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
        let mut skipped = Vec::new();
        for handle in handles {
            // re-raised because a panic outside a check is the engine's, and it must not pass
            // for a file that found nothing
            let part = handle
                .join()
                .unwrap_or_else(|panicked| std::panic::resume_unwind(panicked));
            for (file_found, file_broken, file_skipped) in part {
                found.extend(file_found?);
                broken.extend(file_broken);
                skipped.extend(file_skipped);
            }
        }
        Ok((found, broken, skipped))
    })
}

/// Narrows the findings to changed lines when `--changed-since` asks for it.
fn narrow(
    root: &Path,
    lint_args: &LintArgs,
    kept: baseline::Outcome,
) -> Result<baseline::Outcome, Error> {
    let Some(rev) = &lint_args.changed_since else {
        return Ok(kept);
    };
    let changed = Changed::since(root, rev)?;
    Ok(baseline::Outcome {
        reported: kept
            .reported
            .into_iter()
            .filter(|(path, diag)| changed.contains(path, diag.line))
            .collect(),
        ..kept
    })
}

/// What `lint` found, after the baseline and `--changed-since`.
struct Report<'a> {
    program: &'a Program,
    rules: &'a Rules<'a>,
    found: &'a [(String, Diag)],
    shrunk: &'a [(String, String, usize, usize)],
    file_count: usize,
    /// Core rules the config turned off, with their reasons, because a clean report from a run
    /// that skipped them would otherwise read as a pass.
    disabled: Vec<(&'a str, &'a str)>,
}

#[derive(serde::Serialize)]
struct JsonFinding<'a> {
    path: &'a str,
    line: usize,
    column: usize,
    rule: &'a str,
    message: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    why: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    fix: &'a str,
}

#[derive(serde::Serialize)]
struct JsonStale<'a> {
    path: &'a str,
    rule: &'a str,
    baseline: usize,
    now: usize,
}

#[derive(serde::Serialize)]
struct JsonDisabled<'a> {
    rule: &'a str,
    reason: &'a str,
}

#[derive(serde::Serialize)]
struct JsonReport<'a> {
    findings: Vec<JsonFinding<'a>>,
    stale_baseline: Vec<JsonStale<'a>>,
    files: usize,
    disabled_core: Vec<JsonDisabled<'a>>,
}

impl Report<'_> {
    fn print(&self, format: Format) -> Outcome {
        match format {
            Format::Text => self.text(),
            Format::Json => self.json(),
            Format::Github => self.github(),
        }
    }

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
                "{path}: [{rule}] fell from {was} to {now} finding(s), so the baseline is stale and would let it grow back; run `{} baseline` to shrink it",
                self.program.invoked
            )?;
        }
        writeln!(out, "{}", self.summary())?;
        Ok(self.exit_code())
    }

    /// One JSON document on stdout, so editors and CI annotations need not parse the text.
    fn json(&self) -> Outcome {
        let document = JsonReport {
            findings: self
                .found
                .iter()
                .map(|(path, diag)| {
                    let entry = self.rules.find(diag.rule);
                    JsonFinding {
                        path,
                        line: diag.line,
                        column: diag.column,
                        rule: diag.rule,
                        message: &diag.msg,
                        why: entry.map_or("", |entry| entry.why),
                        fix: entry.map_or("", |entry| entry.fix),
                    }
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
            disabled_core: self
                .disabled
                .iter()
                .map(|(rule, reason)| JsonDisabled { rule, reason })
                .collect(),
        };
        let mut out = std::io::stdout().lock();
        serde_json::to_writer_pretty(&mut out, &document).map_err(std::io::Error::from)?;
        writeln!(out)?;
        Ok(self.exit_code())
    }

    /// One workflow command per finding, which GitHub shows as an annotation on the pull request.
    fn github(&self) -> Outcome {
        let mut out = std::io::stdout().lock();
        for (rule, reason) in &self.disabled {
            writeln!(
                out,
                "::warning::{}",
                escape(&disabled_message(rule, reason), Escaped::Message)
            )?;
        }
        for (path, diag) in self.found {
            writeln!(
                out,
                "::error file={},line={},col={},title={}::{}",
                escape(path, Escaped::Property),
                diag.line,
                diag.column,
                escape(diag.rule, Escaped::Property),
                escape(&diag.msg, Escaped::Message)
            )?;
        }
        for (path, rule, was, now) in self.shrunk {
            let message = format!(
                "fell from {was} to {now} finding(s), so the baseline is stale and would let it grow back; run `{} baseline` to shrink it",
                self.program.invoked
            );
            writeln!(
                out,
                "::error file={},title={}::{}",
                escape(path, Escaped::Property),
                escape(rule, Escaped::Property),
                escape(&message, Escaped::Message)
            )?;
        }
        writeln!(out, "{}", self.summary())?;
        Ok(self.exit_code())
    }

    fn summary(&self) -> String {
        let with_findings: BTreeSet<&str> =
            self.found.iter().map(|(path, _)| path.as_str()).collect();
        format!(
            "{}: {} violation(s) in {} of {} file(s)",
            self.program.subcommand,
            self.found.len() + self.shrunk.len(),
            with_findings.len(),
            self.file_count
        )
    }
}

/// Where escaped text lands in a workflow command; a property also ends at `:` and `,`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Escaped {
    Message,
    Property,
}

fn escape(text: &str, place: Escaped) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\r' => out.push_str("%0D"),
            '\n' => out.push_str("%0A"),
            ':' if place == Escaped::Property => out.push_str("%3A"),
            ',' if place == Escaped::Property => out.push_str("%2C"),
            other => out.push(other),
        }
    }
    out
}

fn write_baseline(program: &Program, root: &Path, found: &[(String, Diag)]) -> Outcome {
    let counts = baseline::count(found);
    baseline::write(root, &counts)?;
    let total: usize = counts.values().flat_map(BTreeMap::values).sum();
    writeln!(
        std::io::stdout(),
        "{}: wrote {} with {total} finding(s) in {} file(s)",
        program.subcommand,
        baseline::FILE_NAME,
        counts.len()
    )?;
    Ok(ExitCode::SUCCESS)
}

fn list_rules(rules: &Rules<'_>, config: &Config) -> Outcome {
    let width = rules
        .infos()
        .iter()
        .map(|spec| spec.name.len())
        .max()
        .unwrap_or_default();
    let mut out = std::io::stdout().lock();
    for spec in rules.infos() {
        let state = rule_state(rules, config, spec.name);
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

const OFF_CONFIGURED: &str = "off (configured)";

/// A core rule the config turned off says so in its own words, so the listing never reads as if
/// the tool itself had dropped it.
fn rule_state(rules: &Rules<'_>, config: &Config, name: &str) -> &'static str {
    if rules.is_enabled(name) {
        "on"
    } else if config.disabled_core().any(|(rule, _)| rule == name) {
        OFF_CONFIGURED
    } else {
        "off"
    }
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
