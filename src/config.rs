//! `deslopfy.toml`: which rules run, which files are skipped, and the few options a rule exposes.
//!
//! Every mistake is an error with the fix in the message, because a misspelt key that is ignored
//! reads as "the rule is configured" while doing nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;

use crate::error::Error;
use crate::rules::{RuleInfo, Tier, is_builtin};

/// The file name looked up at the workspace root.
pub const FILE_NAME: &str = "deslopfy.toml";

/// The only per-rule knobs. Lists of what a rule treats as fallible or as deferral language are
/// deliberately not here: a list a project can edit is a list a project can empty.
#[derive(Debug, Clone, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent rule option of deslopfy.toml, not a state"
)]
pub struct Options {
    /// `magic-number`: callee names (a function, method or path segment such as `Constraint`)
    /// whose literal arguments read as a table where they are written and need no name.
    pub exempt_callees: Vec<String>,
    /// `secret-in-debug`: extra `snake_case` field-name segments that mark a secret, for
    /// project-specific names such as a vendor's cookie.
    pub extra_field_words: Vec<String>,
    /// `comment-without-why`: words that state a reason in the project's language, added to the
    /// built-in English and Portuguese ones (`because`, `since`, `porque`, ..).
    pub extra_why_words: Vec<String>,
    /// `generic-error-message`: words of the project's language that never say what failed,
    /// added to the built-in English and Portuguese ones.
    pub extra_generic_words: Vec<String>,
    /// `bool-literal-arg`: whether calls in test code are left alone.
    pub bool_literal_skip_tests: bool,
    /// `sql-format`: names of functions or types of the project that take SQL text they build
    /// safely, added to the built-in ones.
    pub trusted_sql_wrappers: Vec<String>,
    /// `drop-call-result`: whether a dropped channel `send` is reported too.
    pub report_channel_sends: bool,
    /// `redundant-comment`: whether comments in test code are left alone, where most of them
    /// label test data.
    pub redundant_comment_skip_tests: bool,
    /// `blanket-expect`: whether attributes in test code are left alone.
    pub blanket_expect_skip_tests: bool,
    /// `[options.<rule>]` tables of the project's own rules, as written; the rule's check reads
    /// its table through [`Options::custom`] and decides what its keys mean.
    custom: BTreeMap<String, toml::Table>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            exempt_callees: Vec::new(),
            extra_field_words: Vec::new(),
            extra_why_words: Vec::new(),
            extra_generic_words: Vec::new(),
            bool_literal_skip_tests: true,
            trusted_sql_wrappers: Vec::new(),
            report_channel_sends: false,
            redundant_comment_skip_tests: true,
            blanket_expect_skip_tests: false,
            custom: BTreeMap::new(),
        }
    }
}

impl Options {
    /// The `[options.<rule>]` table of a custom rule, if `deslopfy.toml` has one. A built-in
    /// rule's options are the typed fields instead, checked when the file is read.
    #[must_use]
    pub fn custom(&self, rule: &str) -> Option<&toml::Table> {
        self.custom.get(rule)
    }
}

/// A parsed and validated `deslopfy.toml`.
#[derive(Debug, Clone, Default)]
pub struct Config {
    enabled: BTreeSet<&'static str>,
    /// Globs, relative to the workspace root, of files no rule looks at.
    pub exclude: Vec<String>,
    /// Rule options; read by the rules through [`crate::SourceFile::options`].
    pub options: Options,
    explanations_optional: bool,
    disabled_core: BTreeMap<&'static str, String>,
}

enum Switch {
    On,
    Off,
    OffBecause(String),
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Raw {
    rules: BTreeMap<String, toml::Value>,
    paths: RawPaths,
    options: RawOptions,
    #[serde(rename = "require-why-and-fix")]
    require_why_and_fix: Option<bool>,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct RawPaths {
    exclude: Vec<String>,
}

/// Not `deny_unknown_fields`: any other table is kept for a custom rule, and checked against
/// the rule list in [`Config::parse`] instead.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "kebab-case")]
struct RawOptions {
    magic_number: RawMagicNumber,
    secret_in_debug: RawSecretInDebug,
    comment_without_why: RawCommentWithoutWhy,
    generic_error_message: RawGenericErrorMessage,
    bool_literal_arg: RawSkipTests,
    sql_format: RawSqlFormat,
    drop_call_result: RawDropCallResult,
    redundant_comment: RawSkipTests,
    blanket_expect: RawBlanketExpect,
    #[serde(flatten)]
    custom: BTreeMap<String, toml::Table>,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct RawMagicNumber {
    exempt_callees: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct RawSecretInDebug {
    extra_field_words: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct RawCommentWithoutWhy {
    extra_why_words: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct RawGenericErrorMessage {
    extra_generic_words: Vec<String>,
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct RawSkipTests {
    skip_tests: bool,
}

impl Default for RawSkipTests {
    fn default() -> Self {
        Self { skip_tests: true }
    }
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct RawSqlFormat {
    trusted_wrappers: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct RawDropCallResult {
    channel_sends: bool,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct RawBlanketExpect {
    skip_tests: bool,
}

impl RawOptions {
    fn into_options(self) -> Options {
        Options {
            custom: self.custom,
            exempt_callees: self.magic_number.exempt_callees,
            extra_field_words: self.secret_in_debug.extra_field_words,
            extra_why_words: self.comment_without_why.extra_why_words,
            extra_generic_words: self
                .generic_error_message
                .extra_generic_words
                .iter()
                .map(|word| word.to_lowercase())
                .collect(),
            bool_literal_skip_tests: self.bool_literal_arg.skip_tests,
            trusted_sql_wrappers: self.sql_format.trusted_wrappers,
            report_channel_sends: self.drop_call_result.channel_sends,
            redundant_comment_skip_tests: self.redundant_comment.skip_tests,
            blanket_expect_skip_tests: self.blanket_expect.skip_tests,
        }
    }
}

fn classify(name: &str, value: &toml::Value) -> Result<Switch, Error> {
    if value.as_str() == Some("on") {
        return Ok(Switch::On);
    }
    if value.as_str() == Some("off") {
        return Ok(Switch::Off);
    }
    if let Some(table) = value.as_table()
        && table.len() == 1
        && let Some(reason) = table.get("off").and_then(toml::Value::as_str)
    {
        return Ok(Switch::OffBecause(reason.trim().to_owned()));
    }
    Err(Error::Setup(format!(
        "{FILE_NAME}: `{name}` in [rules] must be `\"on\"`, `\"off\"` or `{{ off = \"<why>\" }}`"
    )))
}

/// Every option table that is not a built-in rule's must name a rule of a custom check, and
/// hold only the keys that rule declares, with the types it declares, or a typo would silently
/// configure nothing.
fn check_custom_tables(options: &RawOptions, rules: &[RuleInfo]) -> Result<(), Error> {
    for (name, table) in &options.custom {
        let Some(rule) = rules
            .iter()
            .find(|rule| rule.name == name && !is_builtin(rule.name))
        else {
            return Err(Error::Setup(format!(
                "{FILE_NAME}: unknown option table [options.{name}]; built-in rules take only magic-number, secret-in-debug, comment-without-why, generic-error-message, bool-literal-arg, sql-format, drop-call-result, redundant-comment and blanket-expect options, and any other table must name a rule of your own checks"
            )));
        };
        check_custom_options(rule, table)?;
    }
    Ok(())
}

fn check_custom_options(rule: &RuleInfo, table: &toml::Table) -> Result<(), Error> {
    let name = rule.name;
    if rule.options.is_empty() {
        return Err(Error::Setup(format!(
            "{FILE_NAME}: [options.{name}] is not accepted; rule `{name}` declares no options, so remove the table or declare them with `RuleInfo::with_options`"
        )));
    }
    let accepted: Vec<String> = rule
        .options
        .iter()
        .map(|(key, kind)| format!("{key} ({})", kind.label()))
        .collect();
    for (key, value) in table {
        let Some((_, kind)) = rule.options.iter().find(|(declared, _)| declared == key) else {
            return Err(Error::Setup(format!(
                "{FILE_NAME}: unknown option `{key}` in [options.{name}]; rule `{name}` accepts: {}",
                accepted.join(", ")
            )));
        };
        if !kind.accepts(value) {
            return Err(Error::Setup(format!(
                "{FILE_NAME}: option `{key}` of [options.{name}] must be {}, found {}; rule `{name}` accepts: {}",
                kind.label(),
                value.type_str(),
                accepted.join(", ")
            )));
        }
    }
    Ok(())
}

impl Config {
    /// Every rule at its tier's default, no excludes, no options: what a project without a
    /// `deslopfy.toml` gets.
    #[must_use]
    pub fn defaults(rules: &[RuleInfo]) -> Self {
        Self {
            enabled: rules
                .iter()
                .filter(|rule| rule.tier.on_by_default())
                .map(|rule| rule.name)
                .collect(),
            ..Self::default()
        }
    }

    /// Reads `deslopfy.toml` from `root`; a missing file means the defaults.
    ///
    /// # Errors
    ///
    /// The file exists but cannot be read, or its contents fail [`Config::parse`].
    pub fn load(root: &Path, rules: &[RuleInfo]) -> Result<Self, Error> {
        match std::fs::read_to_string(root.join(FILE_NAME)) {
            Ok(text) => Self::parse(&text, rules),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::defaults(rules)),
            Err(source) => Err(Error::Io {
                what: FILE_NAME.to_owned(),
                source,
            }),
        }
    }

    /// Parses config text against the known rules.
    ///
    /// # Errors
    ///
    /// An unknown table, key, rule or option, a core rule given `"on"` or a plain `"off"`, or a
    /// `[rules]` value other than `"on"`, `"off"` or `{ off = "<reason>" }`; the message says what
    /// to change.
    pub fn parse(text: &str, rules: &[RuleInfo]) -> Result<Self, Error> {
        let raw: Raw = toml::from_str(text).map_err(Error::Config)?;
        let mut config = Self::defaults(rules);
        for (name, value) in &raw.rules {
            let rule = rules.iter().find(|rule| rule.name == name).ok_or_else(|| {
                let valid: Vec<&str> = rules.iter().map(|rule| rule.name).collect();
                Error::Setup(format!(
                    "{FILE_NAME}: unknown rule `{name}` in [rules]; use one of: {}",
                    valid.join(", ")
                ))
            })?;
            config.apply(rule, classify(name, value)?)?;
        }
        config.exclude = raw.paths.exclude;
        check_custom_tables(&raw.options, rules)?;
        config.options = raw.options.into_options();
        if config
            .options
            .extra_generic_words
            .iter()
            .any(|word| word.trim().is_empty() || word.contains(char::is_whitespace))
        {
            return Err(Error::Setup(format!(
                "{FILE_NAME}: `[options.generic-error-message] extra-generic-words` takes single words; remove the empty or multi-word entry"
            )));
        }
        config.explanations_optional = raw.require_why_and_fix == Some(false);
        Ok(config)
    }

    /// Fails when `require-why-and-fix` is on (the default) and a rule outside the built-in
    /// table lacks a `why` or `fix`, so a custom rule cannot ship a finding that only says what.
    ///
    /// # Errors
    ///
    /// The first such rule, named, with the fields to fill or the key to switch off.
    pub fn check_explanations(&self, rules: &[RuleInfo]) -> Result<(), Error> {
        if self.explanations_optional {
            return Ok(());
        }
        for spec in rules.iter().filter(|spec| !is_builtin(spec.name)) {
            let missing = spec.missing_explanation();
            if !missing.is_empty() {
                return Err(Error::Setup(format!(
                    "custom rule `{}` is missing {}; fill them in its `RuleInfo` (why it matters, how to fix), or set `require-why-and-fix = false` in {FILE_NAME}",
                    spec.name,
                    missing.join(" and "),
                )));
            }
        }
        Ok(())
    }

    /// Whether findings of `rule` are reported.
    #[must_use]
    pub fn is_enabled(&self, rule: &str) -> bool {
        self.enabled.contains(rule)
    }

    /// Turns a rule on whatever its tier says; `measure` uses it to size a rule that is still off.
    /// A core rule it turns on stops counting as disabled, since it is running.
    pub fn enable(&mut self, rule: &'static str) {
        self.enabled.extend([rule]);
        self.disabled_core.retain(|name, _| *name != rule);
    }

    /// The core rules `deslopfy.toml` turned off with `{ off = ".." }`, by rule name, each with
    /// its trimmed reason, so every command can say out loud what a run is not checking.
    pub fn disabled_core(&self) -> impl Iterator<Item = (&'static str, &str)> {
        self.disabled_core
            .iter()
            .map(|(rule, reason)| (*rule, reason.as_str()))
    }

    fn apply(&mut self, rule: &RuleInfo, switch: Switch) -> Result<(), Error> {
        let name = rule.name;
        let core = rule.tier == Tier::Core;
        match switch {
            Switch::On if core => {
                return Err(Error::Setup(format!(
                    "{FILE_NAME}: `{name}` is a core rule and already on; remove the line from [rules]"
                )));
            }
            Switch::Off if core => {
                return Err(Error::Setup(format!(
                    "{FILE_NAME}: `{name}` is a core rule, so `\"off\"` does not switch it off; to turn it off on your own account write `{name} = {{ off = \"<why>\" }}`, or suppress one line with `// lint-allow({name}): <reason>`"
                )));
            }
            Switch::On => self.enabled.extend([name]),
            Switch::Off => self.enabled.retain(|enabled| *enabled != name),
            Switch::OffBecause(reason) => {
                self.enabled.retain(|enabled| *enabled != name);
                if core {
                    self.disabled_core.extend([(name, reason)]);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Config;
    use crate::error::Error;
    use crate::rules::RULES;
    use crate::rules::{OptionKind, RuleInfo, Tier};

    const SYSTEMS: [(&str, OptionKind); 2] = [
        ("systems", OptionKind::Strings),
        ("allowed-files", OptionKind::Integer),
    ];

    #[test]
    fn a_custom_rule_option_must_be_declared_and_of_its_type() {
        let mut rules = RULES.to_vec();
        rules.push(
            RuleInfo::new("unwrap-in-system", Tier::Default, "s", "w", "f").with_options(&SYSTEMS),
        );
        rules.push(RuleInfo::new("plain-rule", Tier::Default, "s", "w", "f"));
        let message = |text: &str| Config::parse(text, &rules).expect_err(text).to_string();
        let typo = message("[options.unwrap-in-system]\nalowed-files = 3\n");
        assert!(
            typo.contains("alowed-files")
                && typo.contains("unwrap-in-system")
                && typo.contains("allowed-files"),
            "names the key, the rule and the accepted keys: {typo}"
        );
        let wrong = message("[options.unwrap-in-system]\nallowed-files = \"3\"\n");
        assert!(
            wrong.contains("an integer") && wrong.contains("string"),
            "says expected and found: {wrong}"
        );
        let list = message("[options.unwrap-in-system]\nsystems = [1]\n");
        assert!(list.contains("a list of strings"), "{list}");
        let none = message("[options.plain-rule]\nx = 1\n");
        assert!(none.contains("declares no options"), "{none}");
        assert!(
            Config::parse(
                "[options.unwrap-in-system]\nsystems = [\"a\"]\nallowed-files = 3\n",
                &rules
            )
            .is_ok(),
            "declared keys of the right type pass"
        );
    }

    #[test]
    fn a_custom_rule_gets_its_options_table_and_an_unknown_table_is_an_error() {
        let mut rules = RULES.to_vec();
        rules.push(
            RuleInfo::new("unwrap-in-system", Tier::Default, "s", "w", "f").with_options(&SYSTEMS),
        );
        let config = Config::parse(
            "[options.unwrap-in-system]\nsystems = [\"physics\"]\n",
            &rules,
        )
        .expect("a custom rule's table parses");
        let systems = config
            .options
            .custom("unwrap-in-system")
            .and_then(|table| table.get("systems"))
            .and_then(|value| value.as_array())
            .map(Vec::len);
        assert_eq!(systems, Some(1), "the table is handed over as written");
        let unknown = Config::parse("[options.not-a-rule]\nx = 1\n", &rules);
        assert!(
            matches!(&unknown, Err(Error::Setup(message)) if message.contains("[options.not-a-rule]")),
            "a table for no rule is rejected"
        );
        let builtin = Config::parse("[options.todo-marker]\nx = 1\n", &rules);
        assert!(
            builtin.is_err(),
            "a built-in rule without options takes no table"
        );
    }

    fn parse(text: &str) -> Result<Config, Error> {
        Config::parse(text, &RULES)
    }

    #[test]
    fn empty_config_is_the_tier_defaults() {
        let config = parse("").expect("empty config parses");
        assert!(config.is_enabled("blocking-in-async"), "core is on");
        assert!(config.is_enabled("todo-marker"), "default is on");
        assert!(!config.is_enabled("magic-number"), "opt-in is off");
    }

    #[test]
    fn switches_turn_defaults_off_and_opt_ins_on() {
        let config = parse("[rules]\nmagic-number = \"on\"\ntodo-marker = \"off\"\n")
            .expect("valid switches parse");
        assert!(config.is_enabled("magic-number"), "opt-in turned on");
        assert!(!config.is_enabled("todo-marker"), "default turned off");
    }

    #[test]
    fn a_core_rule_in_rules_is_an_error_naming_the_escape() {
        let off = parse("[rules]\ntest-cannot-fail = \"off\"\n")
            .expect_err("core is not switched off by a plain off")
            .to_string();
        assert!(off.contains("test-cannot-fail"), "names the rule: {off}");
        assert!(off.contains("{ off = "), "shows the explicit form: {off}");
        assert!(
            off.contains("lint-allow"),
            "shows the per-line escape: {off}"
        );
        let on = parse("[rules]\ntest-cannot-fail = \"on\"\n")
            .expect_err("a core rule is already on")
            .to_string();
        assert!(on.contains("test-cannot-fail"), "names the rule: {on}");
        assert!(on.contains("already on"), "says why: {on}");
    }

    #[test]
    fn off_with_a_reason_turns_a_core_rule_off_and_records_it() {
        let mut config = parse(
            "[rules]\ntest-cannot-fail = { off = \"  skipped on purpose \" }\nresult-to-default = { off = \"\" }\n",
        )
        .expect("the explicit form parses");
        assert!(!config.is_enabled("test-cannot-fail"), "turned off");
        let disabled: Vec<(&str, &str)> = config.disabled_core().collect();
        assert_eq!(
            disabled,
            [
                ("result-to-default", ""),
                ("test-cannot-fail", "skipped on purpose"),
            ],
            "ordered by rule name, reason trimmed"
        );
        config.enable("test-cannot-fail");
        assert!(config.is_enabled("test-cannot-fail"), "enable turns it on");
        assert_eq!(
            config.disabled_core().count(),
            1,
            "enable removes it from the record"
        );
    }

    #[test]
    fn off_with_a_reason_on_a_non_core_rule_is_not_recorded_as_disabled_core() {
        let config =
            parse("[rules]\ntodo-marker = { off = \"legacy\" }\nmagic-number = { off = \"\" }\n")
                .expect("the explicit form parses on any tier");
        assert!(!config.is_enabled("todo-marker"), "default turned off");
        assert!(!config.is_enabled("magic-number"), "opt-in stays off");
        assert_eq!(config.disabled_core().count(), 0, "none is core");
    }

    #[test]
    fn a_custom_core_rule_follows_the_same_mechanism() {
        let mut rules = RULES.to_vec();
        rules.push(RuleInfo::new("core-probe", Tier::Core, "s", "w", "f"));
        let config = Config::parse("[rules]\ncore-probe = { off = \"why\" }\n", &rules)
            .expect("the explicit form parses");
        assert!(!config.is_enabled("core-probe"), "turned off");
        assert_eq!(
            config.disabled_core().collect::<Vec<_>>(),
            [("core-probe", "why")],
            "recorded"
        );
        let plain = Config::parse("[rules]\ncore-probe = \"off\"\n", &rules)
            .expect_err("a plain off is refused")
            .to_string();
        assert!(plain.contains("core-probe"), "names the rule: {plain}");
    }

    #[test]
    fn a_malformed_switch_is_an_error_naming_the_rule_and_the_forms() {
        for value in [
            "\"maybe\"",
            "true",
            "{ of = \"\" }",
            "{ off = 1 }",
            "{ off = \"\", extra = 1 }",
            "{ on = \"\" }",
        ] {
            let error = parse(&format!("[rules]\nshort-ident = {value}\n"))
                .expect_err(value)
                .to_string();
            assert!(error.contains("short-ident"), "names the rule: {error}");
            assert!(
                error.contains("\"on\"") && error.contains("{ off = "),
                "lists the accepted forms: {error}"
            );
        }
    }

    #[test]
    fn generic_words_are_read_lowercased_and_must_be_single_words() {
        let config = parse("[options.generic-error-message]\nextra-generic-words = [\"Falhou\"]\n")
            .expect("valid words parse");
        assert_eq!(config.options.extra_generic_words, ["falhou"], "words");
        let error =
            parse("[options.generic-error-message]\nextra-generic-words = [\"deu ruim\"]\n")
                .expect_err("a phrase is not a word")
                .to_string();
        assert!(
            error.contains("extra-generic-words"),
            "names the key: {error}"
        );
    }

    #[test]
    fn unknown_rule_option_and_key_are_errors() {
        let unknown_rule = parse("[rules]\nno-such = \"on\"\n")
            .expect_err("unknown rule")
            .to_string();
        assert!(
            unknown_rule.contains("magic-number"),
            "lists valid rules: {unknown_rule}"
        );
        let unknown_option = parse("[options.magic-number]\nexempt = []\n")
            .expect_err("unknown option")
            .to_string();
        assert!(
            unknown_option.contains("exempt-callees"),
            "lists valid keys: {unknown_option}"
        );
        assert!(parse("[wat]\n").is_err(), "unknown table");
        assert!(
            parse("[rules]\nshort-ident = \"maybe\"\n").is_err(),
            "unknown switch"
        );
    }

    #[test]
    fn options_and_excludes_are_read() {
        let config = parse(
            "[paths]\nexclude = [\"a/**\"]\n[options.magic-number]\nexempt-callees = [\"mode\"]\n[options.secret-in-debug]\nextra-field-words = [\"sapisid\"]\n[options.comment-without-why]\nextra-why-words = [\"porque\"]\n",
        )
        .expect("options parse");
        assert_eq!(config.exclude, ["a/**"], "exclude globs");
        assert_eq!(config.options.exempt_callees, ["mode"], "callees");
        assert_eq!(config.options.extra_field_words, ["sapisid"], "words");
        assert_eq!(config.options.extra_why_words, ["porque"], "why words");
    }

    #[test]
    fn new_option_tables_parse_with_their_defaults() {
        let defaults = parse("").expect("empty config parses");
        assert!(defaults.options.bool_literal_skip_tests, "skips tests");
        assert!(
            defaults.options.trusted_sql_wrappers.is_empty(),
            "no wrappers"
        );
        assert!(!defaults.options.report_channel_sends, "sends not reported");
        assert!(
            defaults.options.redundant_comment_skip_tests,
            "comments in tests skipped"
        );
        assert!(
            !defaults.options.blanket_expect_skip_tests,
            "allows in tests reported"
        );
        assert_eq!(
            defaults.options,
            super::Options::default(),
            "same as default"
        );
        let config = parse(
            "[options.bool-literal-arg]\nskip-tests = false\n[options.sql-format]\ntrusted-wrappers = [\"Sql\"]\n[options.drop-call-result]\nchannel-sends = true\n[options.redundant-comment]\nskip-tests = false\n[options.blanket-expect]\nskip-tests = true\n",
        )
        .expect("each key parses");
        assert!(!config.options.bool_literal_skip_tests, "skip-tests");
        assert_eq!(config.options.trusted_sql_wrappers, ["Sql"], "wrappers");
        assert!(config.options.report_channel_sends, "channel-sends");
        assert!(
            !config.options.redundant_comment_skip_tests,
            "comment skip-tests"
        );
        assert!(config.options.blanket_expect_skip_tests, "allow skip-tests");
    }

    #[test]
    fn new_option_tables_reject_unknown_keys_and_wrong_types() {
        for text in [
            "[options.bool-literal-arg]\nskip = true\n",
            "[options.sql-format]\nwrappers = []\n",
            "[options.drop-call-result]\nsends = true\n",
            "[options.bool-literal-arg]\nskip-tests = \"yes\"\n",
            "[options.sql-format]\ntrusted-wrappers = \"Sql\"\n",
            "[options.drop-call-result]\nchannel-sends = 1\n",
        ] {
            assert!(parse(text).is_err(), "rejected: {text}");
        }
    }
}
