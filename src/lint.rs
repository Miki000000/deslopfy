//! The engine: runs checks over a file, then turns `lint-allow` comments and the config into
//! the findings that are finally reported.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::Once;

use ra_ap_syntax::ast::{self, AstNode as _};
use ra_ap_syntax::{Edition, Parse, SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken, TextSize};

use crate::check::{Check, Finding, MacroArms, SourceFile};
use crate::config::Config;
use crate::error::Error;
use crate::rules::{RULES, RuleInfo, Tier, is_builtin};

pub mod attrs;
mod blocking;
mod collections;
mod comments;
mod dead;
mod dupes;
pub mod flow;
mod hygiene;
mod macros;
mod magic;
mod naming;
mod paths;
mod policy;
mod project;
mod results;
mod security;
mod select_timer;
mod test_rules;
mod types;

pub use paths::Uses;
pub use project::{CrateFacts, FileFacts, Location, Project, SourceRef};

/// A reason shorter than this is a label, not a justification.
const MIN_REASON_WORDS: usize = 3;
/// Distinct words of a reason that are not the rule's own name.
const MIN_OWN_WORDS: usize = 2;

/// Not in the rule table because it reports on allows themselves, so no allow may name it.
pub const LINT_ALLOW: &str = "lint-allow";

/// The rules a run knows and which of them are on.
#[derive(Debug)]
pub struct Rules<'c> {
    infos: Vec<RuleInfo>,
    config: &'c Config,
}

impl<'c> Rules<'c> {
    /// The rules of every check, or the name two checks both claim, since a finding could not
    /// then say whose rule it is.
    pub fn collect(checks: &[Box<dyn Check>]) -> Result<Vec<RuleInfo>, Error> {
        let mut infos: Vec<RuleInfo> = Vec::new();
        for spec in checks.iter().flat_map(|check| check.rules()) {
            if let Some(problem) = bad_rule_name(spec.name) {
                return Err(Error::Setup(format!(
                    "rule name `{}` {problem}; a rule is named in `lint-allow(..)` and `deslopfy.toml`, so use lowercase words joined by `-` (`unwrap-in-system`)",
                    spec.name
                )));
            }
            if infos.iter().any(|known| known.name == spec.name) {
                return Err(Error::Setup(format!(
                    "rule `{}` is defined by two checks; rename the custom rule",
                    spec.name
                )));
            }
            infos.push(*spec);
        }
        Ok(infos)
    }

    /// Pairs the rule list with the config that switches them.
    pub const fn new(infos: Vec<RuleInfo>, config: &'c Config) -> Self {
        Self { infos, config }
    }

    /// Every known rule, in the order the checks declared them.
    pub fn infos(&self) -> &[RuleInfo] {
        &self.infos
    }

    /// The rule called `name`, if any check defines it.
    pub fn find(&self, name: &str) -> Option<&RuleInfo> {
        self.infos.iter().find(|spec| spec.name == name)
    }

    /// Whether `name` may appear in `// lint-allow(..)` or on the command line.
    pub fn is_known(&self, name: &str) -> bool {
        name == LINT_ALLOW || self.find(name).is_some()
    }

    /// Whether the config lets findings of `name` through.
    pub fn is_enabled(&self, name: &str) -> bool {
        self.config.is_enabled(name)
    }
}

/// One finding, positioned for `file:line:column: [rule] message`.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Diag {
    pub line: usize,
    pub column: usize,
    pub rule: &'static str,
    pub msg: String,
}

/// Pinned rather than `Edition::CURRENT` so a `ra_ap_syntax` bump cannot change results. A
/// file that only parses as 2021 (`mod gen;`, a keyword since 2024) is read as 2021, so code of
/// an older edition is linted whole instead of cut at the first new keyword.
pub fn parse(text: &str) -> SyntaxNode {
    parse_any_edition(text).syntax_node()
}

/// [`parse`] keeping the errors, so a file is parsed once for its tree and its warning.
pub fn parse_any_edition(text: &str) -> Parse<ra_ap_syntax::SourceFile> {
    let current = ra_ap_syntax::SourceFile::parse(text, Edition::Edition2024);
    if current.errors().is_empty() {
        return current;
    }
    let older = ra_ap_syntax::SourceFile::parse(text, Edition::Edition2021);
    if older.errors().is_empty() {
        older
    } else {
        current
    }
}

/// The 1-based line and message of the first syntax error of `parsed`, which is the parse of
/// `text`: the parser recovers and the rules still run, but on a tree that may have lost the
/// code after it.
#[must_use]
pub fn first_syntax_error(
    parsed: &Parse<ra_ap_syntax::SourceFile>,
    text: &str,
) -> Option<(usize, String)> {
    let error = parsed
        .errors()
        .into_iter()
        .min_by_key(|error| error.range().start())?;
    let offset: usize = error.range().start().into();
    let line = text
        .get(..offset)
        .map_or(0, |before| before.matches('\n').count())
        + 1;
    Some((line, error.to_string()))
}

/// A well-formed `lint-allow`, as `cargo deslopfy measure` lists them.
pub struct Allow {
    pub line: usize,
    pub rule: String,
    pub reason: String,
}

pub fn allows(text: &str, rules: &Rules<'_>) -> Vec<Allow> {
    let findings = Findings::new(text, rules);
    comment_tokens(&parse(text))
        .filter_map(|tok| {
            let (rule, reason) = split_allow(tok.text())?;
            rules.is_known(rule).then(|| Allow {
                line: findings.line_of(tok.text_range().start().into()),
                rule: rule.to_owned(),
                reason: reason.to_owned(),
            })
        })
        .collect()
}

fn comment_tokens(root: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> {
    root.descendants_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .filter(|tok| tok.kind() == SyntaxKind::COMMENT)
}

pub fn is_allow(comment: &str) -> bool {
    split_allow(comment).is_some()
}

/// `(rule, reason)` of a `// lint-allow(rule): reason` comment, however malformed the parts.
fn split_allow(comment: &str) -> Option<(&str, &str)> {
    let spec = comment
        .strip_prefix("//")?
        .trim_start()
        .strip_prefix("lint-allow(")?;
    let rule = spec.split(')').next().unwrap_or_default();
    let reason = spec.split_once("):").map_or("", |(_, rest)| rest.trim());
    Some((rule, reason))
}

/// Whether a workspace-relative path is in a package's `tests/` directory.
/// shortcut: a package whose own directory is called `tests` is taken for test code, rename it.
pub fn is_test_path(path: &str) -> bool {
    path.starts_with("tests/") || path.contains("/tests/")
}

/// Runs every check on one file and returns the findings that survive `lint-allow` and the config.
pub fn lint_file(
    file: &SourceFile<'_>,
    checks: &[Box<dyn Check>],
    rules: &Rules<'_>,
) -> Result<Vec<Diag>, Error> {
    let mut findings = Findings::new(file.text(), rules);
    findings.test_file = file.file_facts().is_test_file;
    findings.collect_allows(file.tree());
    for check in checks {
        run_check(check.as_ref(), file, &mut findings)?;
    }
    apply_exemptions(file, checks, &mut findings)?;
    let arm_readers: Vec<&dyn Check> = checks
        .iter()
        .map(AsRef::as_ref)
        .filter(|check| check.macro_arms() == MacroArms::Read)
        .collect();
    if !arm_readers.is_empty() {
        for definition in file.tree().descendants().filter_map(ast::MacroRules::cast) {
            // skipped because macros of test code are test code, which these rules leave alone
            if findings.in_test(definition.syntax()) {
                continue;
            }
            for arm in macros::macro_arms(&definition) {
                let text = arm.root.to_string();
                let view = file.macro_arm(&text, arm.root.clone());
                findings.remap = Some(arm.offsets());
                for check in &arm_readers {
                    run_check(*check, &view, &mut findings)?;
                }
                apply_exemptions(&view, checks, &mut findings)?;
                findings.remap = None;
            }
        }
    }
    if let Some(rule) = findings.undeclared.first() {
        return Err(Error::Setup(format!(
            "a check reported rule `{rule}` on {}, but no check declares it in `rules()`; declare it there so it can be switched off and allowed",
            file.path()
        )));
    }
    Ok(findings.finish())
}

thread_local! {
    /// How many checks this thread is inside of; the panic hook is quiet only while it is above 0.
    static CHECKS_RUNNING: Cell<usize> = const { Cell::new(0) };
    /// Where the last panic of a check happened, for the message the payload cannot give.
    static PANIC_AT: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Installs once a hook that keeps a check's panic off stderr, since [`run_check`] turns it into
/// an error. Files are linted on several threads and other code in the process may panic, so
/// the hook decides per thread and passes everything else to the previous one.
fn silence_check_panics() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic_info| {
            if CHECKS_RUNNING.with(Cell::get) == 0 {
                previous(panic_info);
                return;
            }
            let at = panic_info
                .location()
                .map(|place| format!("{}:{}", place.file(), place.line()));
            PANIC_AT.with(|slot| *slot.borrow_mut() = at);
            if std::env::var_os("RUST_BACKTRACE").is_some_and(|value| value != "0") {
                previous(panic_info);
            }
        }));
    });
}

/// Exemptions of the findings the checks just reported on `view`, which must be the view they
/// reported in. Core-tier rules and `lint-allow` are never asked about: a check cannot exempt
/// them, so only a per-line allow or the config's `{ off = ".." }` silences a core rule.
fn apply_exemptions(
    view: &SourceFile<'_>,
    checks: &[Box<dyn Check>],
    findings: &mut Findings<'_>,
) -> Result<(), Error> {
    let mut exempted = BTreeSet::new();
    for (index, finding) in std::mem::take(&mut findings.pending) {
        let core = findings
            .rules
            .find(finding.rule())
            .is_some_and(|spec| matches!(spec.tier, Tier::Core));
        if core || finding.rule() == LINT_ALLOW {
            continue;
        }
        for check in checks {
            if guarded(check.as_ref(), view, || check.exempts(view, &finding))? {
                let _ = exempted.insert(index);
                break;
            }
        }
    }
    let mut index = 0;
    findings.diags.retain(|_| {
        let keep = !exempted.contains(&index);
        index += 1;
        keep
    });
    Ok(())
}

fn run_check(
    check: &dyn Check,
    file: &SourceFile<'_>,
    findings: &mut Findings<'_>,
) -> Result<(), Error> {
    guarded(check, file, || check.check(file, findings))
}

/// Runs `run`, one call of `check` on `file`; a panic becomes an error naming the check's rules
/// and the file instead of ending the run with an unexplained exit code.
fn guarded<T>(
    check: &dyn Check,
    file: &SourceFile<'_>,
    run: impl FnOnce() -> T,
) -> Result<T, Error> {
    silence_check_panics();
    CHECKS_RUNNING.with(|running| running.set(running.get() + 1));
    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    CHECKS_RUNNING.with(|running| running.set(running.get().saturating_sub(1)));
    ran.map_err(|panicked| {
        let names: Vec<&str> = check.rules().iter().map(|spec| spec.name).collect();
        let at = PANIC_AT
            .with(|slot| slot.borrow_mut().take())
            .map_or_else(String::new, |place| format!(" (at {place})"));
        Error::Setup(format!(
            "the check of rule(s) {} panicked on {}: {}{at}; this is a bug in that check, not in the linted code",
            names.join(", "),
            file.path(),
            panic_message(panicked.as_ref())
        ))
    })
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message")
}

impl Builtin {
    /// The rules on errors, results, SQL, secrets, `select!` and tests. Rules on comments, names
    /// and whole items already see the macro's tokens or would read metavariables as names.
    fn check_macro_arm(file: &SourceFile<'_>, out: &mut Findings<'_>) {
        let (root, uses, options) = (file.tree(), file.uses(), file.options());
        results::check(out, file);
        results::generic_error_messages(out, root, &options.extra_generic_words);
        security::check(out, file);
        select_timer::check(out, root, uses, file.file_facts().facts);
        test_rules::check(out, root, uses, file.file_facts());
    }
}

/// Why `name` cannot name a rule, if it cannot: it must survive `lint-allow(name): ..` and a
/// TOML key, and `lint-allow` is the engine's own.
fn bad_rule_name(name: &str) -> Option<&'static str> {
    let kebab = !name.is_empty()
        && name
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--");
    if name == LINT_ALLOW {
        Some("is reserved for the engine's own findings")
    } else if kebab {
        None
    } else if name.is_empty() {
        Some("is empty")
    } else {
        Some("is not kebab-case")
    }
}

/// The rules shipped with deslopfy, as a [`Check`] so they use the same interface as custom ones.
#[derive(Debug, Clone, Copy)]
struct Builtin;

/// The built-in rules, to pass to `cli::run_with`'s test harness or to run next to custom ones.
#[must_use]
pub fn builtin() -> Box<dyn Check> {
    Box::new(Builtin)
}

impl Check for Builtin {
    fn rules(&self) -> &'static [RuleInfo] {
        &RULES
    }

    /// The code a `macro_rules!` writes is invisible to the parser, so the rules that judge
    /// expressions also read each arm; see [`Builtin::check_macro_arm`] for which.
    fn macro_arms(&self) -> MacroArms {
        MacroArms::Read
    }

    fn check(&self, file: &SourceFile<'_>, out: &mut Findings<'_>) {
        if file.is_macro_arm() {
            Self::check_macro_arm(file, out);
            return;
        }
        let (root, uses, options) = (file.tree(), file.uses(), file.options());
        let stem = Path::new(file.path())
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        comments::check(out, root, stem, options);
        blocking::check(out, root, uses, file.file_facts(), file.path());
        policy::check(out, root, uses);
        naming::check(out, file);
        magic::check(out, root, uses, &options.exempt_callees);
        results::check(out, file);
        results::generic_error_messages(out, root, &options.extra_generic_words);
        security::check(out, file);
        select_timer::check(out, root, uses, file.file_facts().facts);
        hygiene::check(out, file);
        test_rules::assertions(out, root, file.file_facts().facts);
        dead::check(out, root, file.file_facts());
        dupes::check(out, root, file.path(), file.file_facts());
        test_rules::check(out, root, uses, file.file_facts());
        collections::check(out, root);
    }
}

/// A place in a file, for [`Findings::report`]: a byte offset, or the start of a node or token.
#[derive(Debug, Clone, Copy)]
pub struct Offset(usize);

impl From<usize> for Offset {
    fn from(offset: usize) -> Self {
        Self(offset)
    }
}

impl From<TextSize> for Offset {
    fn from(offset: TextSize) -> Self {
        Self(offset.into())
    }
}

impl From<&SyntaxNode> for Offset {
    fn from(node: &SyntaxNode) -> Self {
        node.text_range().start().into()
    }
}

impl From<&SyntaxToken> for Offset {
    fn from(token: &SyntaxToken) -> Self {
        token.text_range().start().into()
    }
}

/// Where checks put what they find in one file. It also owns `lint-allow` and the config, so a
/// custom rule gets suppression and switching for free by reporting here.
#[derive(Debug)]
pub struct Findings<'a> {
    text: &'a str,
    line_starts: Vec<usize>,
    diags: Vec<Diag>,
    allows: BTreeSet<(usize, &'static str, bool)>,
    test_file: bool,
    rules: &'a Rules<'a>,
    /// Set while rules read a rebuilt macro body, whose offsets are not the file's.
    remap: Option<macros::OffsetMap>,
    /// Rules reported that no check declares, so nothing could switch them off or allow them.
    undeclared: Vec<&'static str>,
    /// Where each finding of the current view was reported, by index in `diags`, for
    /// [`Check::exempts`]; emptied after every view since the offsets belong to its tree.
    pending: Vec<(usize, Finding)>,
}

impl<'a> Findings<'a> {
    pub(crate) fn new(text: &'a str, rules: &'a Rules<'a>) -> Self {
        let line_starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(offset, _)| offset + 1))
            .collect();
        Self {
            text,
            line_starts,
            diags: Vec::new(),
            allows: BTreeSet::new(),
            test_file: false,
            rules,
            remap: None,
            undeclared: Vec::new(),
            pending: Vec::new(),
        }
    }

    /// Reports `msg` for `rule` at `at`. The message should say what is wrong, why it matters and
    /// how to fix it, in one line, so the reader needs not open the rule's code.
    pub fn report(&mut self, at: impl Into<Offset>, rule: &'static str, msg: impl Into<String>) {
        self.at(at.into().0, rule, msg.into());
    }

    /// Whether `node` is test code: inside an item marked as a test, or anywhere in a file under
    /// a `tests/` directory, whose helpers have no attribute to say so.
    #[must_use]
    pub fn in_test(&self, node: &SyntaxNode) -> bool {
        self.test_file || attrs::in_test(node)
    }

    /// [`Findings::in_test`] for a byte offset, for findings that carry a position, not a node.
    pub(crate) fn in_test_at(&self, root: &SyntaxNode, offset: usize) -> bool {
        self.test_file
            || u32::try_from(offset)
                .ok()
                .and_then(|at| root.token_at_offset(TextSize::from(at)).right_biased())
                .and_then(|tok| tok.parent())
                .is_some_and(|parent| attrs::in_test(&parent))
    }

    pub(crate) const fn is_test_file(&self) -> bool {
        self.test_file
    }

    pub(crate) fn line_of(&self, offset: usize) -> usize {
        self.line_starts.partition_point(|&start| start <= offset)
    }

    pub(crate) fn line_text(&self, line: usize) -> &'a str {
        let start = self
            .line_starts
            .get(line - 1)
            .copied()
            .unwrap_or(self.text.len());
        let end = self
            .line_starts
            .get(line)
            .copied()
            .unwrap_or(self.text.len());
        self.text.get(start..end).unwrap_or_default()
    }

    pub(crate) fn source_before(&self, offset: usize) -> &'a str {
        self.text.get(..offset).unwrap_or_default()
    }

    /// A finding for a whole line, placed at its first non-blank character.
    pub(crate) fn diag(&mut self, line: usize, rule: &'static str, msg: String) {
        let text = self.line_text(line);
        let indent = text.len() - text.trim_start().len();
        self.diags.push(Diag {
            line,
            column: indent + 1,
            rule,
            msg,
        });
    }

    pub(crate) fn at(&mut self, offset: usize, rule: &'static str, msg: String) {
        if rule != LINT_ALLOW && self.rules.find(rule).is_none() {
            self.undeclared.push(rule);
            return;
        }
        if let Ok(at) = u32::try_from(offset) {
            self.pending
                .push((self.diags.len(), Finding::new(rule, TextSize::from(at))));
        }
        // clamped, since an offset past the end would name a line the file does not have
        let offset = self
            .remap
            .as_ref()
            .map_or(offset, |offsets| offsets.map(offset))
            .min(self.text.len().saturating_sub(1));
        let line = self.line_of(offset);
        let start = self.line_starts.get(line - 1).copied().unwrap_or_default();
        let column = self
            .text
            .get(start..offset)
            .map_or(1, |before| before.chars().count() + 1);
        self.diags.push(Diag {
            line,
            column,
            rule,
            msg,
        });
    }

    fn collect_allows(&mut self, root: &SyntaxNode) {
        for tok in comment_tokens(root).filter(|tok| is_allow(tok.text())) {
            let offset: usize = tok.text_range().start().into();
            let trailing = self
                .source_before(offset)
                .rsplit('\n')
                .next()
                .is_some_and(|before| !before.trim().is_empty());
            self.allow(self.line_of(offset), tok.text(), trailing);
        }
    }

    /// `trailing` is true when code precedes the comment on its line.
    fn allow(&mut self, line: usize, comment: &str, trailing: bool) {
        let (rule, reason) = split_allow(comment).unwrap_or_default();
        let named = self.rules.find(rule).map(|spec| spec.name);
        match named {
            Some(name) if reason_is_real(rule, reason) => {
                self.allows.extend([(line, name, trailing)]);
            }
            _ => self.diag(
                line,
                LINT_ALLOW,
                format!(
                    "expected `// lint-allow(<known rule>): <reason of at least {MIN_REASON_WORDS} words that is not the rule name>`; an allow with no real reason hides a finding unexplained"
                ),
            ),
        }
    }

    /// The lines an allow covers: its own when trailing; otherwise the next non-blank line for
    /// rules that report on comments, else the next line of code, skipping blank and comment
    /// lines so an allow stacked over other comments still reaches the statement. When that
    /// line starts an attribute, down to the item's first line, since rules report on the name.
    fn covered_lines(&self, line: usize, rule: &str, trailing: bool) -> RangeInclusive<usize> {
        let wants_comment = self
            .rules
            .find(rule)
            .is_some_and(|spec| spec.reports_on_comment);
        let below = |text: &str| {
            !text.is_empty()
                && (wants_comment || !text.starts_with("//") && !text.starts_with("/*"))
        };
        if trailing {
            return line..=line;
        }
        let first = (line + 1..=self.line_starts.len())
            .find(|&next| below(self.line_text(next).trim()))
            .unwrap_or(line);
        if wants_comment || !self.line_text(first).trim().starts_with("#[") {
            return first..=first;
        }
        first..=self.item_line_after_attributes(first)
    }

    /// The first line at or after `from` that is not an attribute (however many lines it spans),
    /// a comment or blank.
    fn item_line_after_attributes(&self, from: usize) -> usize {
        let mut open_brackets = 0_i32;
        for next in from..=self.line_starts.len() {
            let text = self.line_text(next).trim();
            if open_brackets > 0 || text.starts_with("#[") {
                open_brackets += text
                    .chars()
                    .map(|ch| match ch {
                        '[' => 1,
                        ']' => -1,
                        _ => 0,
                    })
                    .sum::<i32>();
            } else if !text.is_empty() && !text.starts_with("//") && !text.starts_with("/*") {
                return next;
            }
        }
        from
    }

    /// Findings of a rule the config turned off are dropped, and so are allows for it: an allow
    /// that suppresses nothing is an error, but a rule that is off has nothing to suppress. A
    /// rule no check declared is never dropped, so a misnamed custom rule is loud, not silent.
    pub(crate) fn finish(mut self) -> Vec<Diag> {
        let rules = self.rules;
        let on = |rule: &str| rules.is_enabled(rule) || rules.find(rule).is_none();
        let allows: Vec<(usize, RangeInclusive<usize>, &str)> = std::mem::take(&mut self.allows)
            .into_iter()
            .filter(|(_, rule, _)| on(rule))
            .map(|(line, rule, trailing)| (line, self.covered_lines(line, rule, trailing), rule))
            .collect();
        let covers = |(_, target, rule): &(usize, RangeInclusive<usize>, &str), diag: &Diag| {
            diag.rule == *rule && target.contains(&diag.line)
        };
        self.diags
            .retain(|diag| diag.rule == LINT_ALLOW || on(diag.rule));
        for allow in &allows {
            if !self.diags.iter().any(|diag| covers(allow, diag)) {
                self.diag(
                    allow.0,
                    LINT_ALLOW,
                    format!("`lint-allow({})` suppresses nothing, so it would silently hide a future finding; remove it", allow.2),
                );
            }
        }
        self.diags.retain(|diag| {
            diag.rule == LINT_ALLOW || !allows.iter().any(|allow| covers(allow, diag))
        });
        for diag in &mut self.diags {
            if let Some(spec) = rules.find(diag.rule).filter(|spec| !is_builtin(spec.name)) {
                diag.msg = explained(&diag.msg, spec);
            }
        }
        self.diags.sort();
        self.diags.dedup();
        self.diags
    }
}

/// At least [`MIN_REASON_WORDS`] words, of which at least [`MIN_OWN_WORDS`] differ from each
/// other and from the words of the rule's name: `drop-call-result drop-call-result
/// drop-call-result` repeats the label three times and explains nothing.
fn reason_is_real(rule: &str, reason: &str) -> bool {
    let lower = reason.to_ascii_lowercase();
    let words: Vec<&str> = lower
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let own: BTreeSet<&str> = words
        .iter()
        .copied()
        .filter(|word| !rule.split('-').any(|part| part == *word))
        .collect();
    reason.split_whitespace().count() >= MIN_REASON_WORDS && own.len() >= MIN_OWN_WORDS
}

/// `what; why; fix` on one line, leaving out the parts a rule left blank under
/// `require-why-and-fix = false`.
fn explained(what: &str, spec: &RuleInfo) -> String {
    [what, spec.why, spec.fix]
        .map(str::trim)
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("; ")
}
