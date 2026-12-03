//! Runs the built `cargo-deslopfy` binary in a throwaway cargo project per test, since exit codes
//! and output are the contract `cargo deslopfy` offers CI.

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};

    /// What `git commit` exports to its hooks to locate the repository: inherited by a test's
    /// git or by `--changed-since`, it would point them at the repository being committed.
    const GIT_REPO_VARS: [&str; 4] = [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
    ];

    fn without_git_repo(command: &mut Command) -> &mut Command {
        GIT_REPO_VARS
            .iter()
            .fold(command, |command, var| command.env_remove(var))
    }

    /// A cargo package in a temp directory only this test uses, removed on drop.
    struct Project {
        dir: PathBuf,
    }

    impl Project {
        fn new(name: &str, files: &[(&str, &str)]) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "{}-{name}-{}",
                module_path!().replace("::", "-"),
                std::process::id()
            ));
            let project = Self { dir };
            project.write(
                "Cargo.toml",
                &format!("[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n"),
            );
            for (path, text) in files {
                project.write(path, text);
            }
            project
        }

        fn write(&self, path: &str, text: &str) {
            let file = self.dir.join(path);
            std::fs::create_dir_all(file.parent().expect("test paths have a parent"))
                .expect("project directory is writable");
            std::fs::write(file, text).expect("project file is writable");
        }

        fn git(&self, args: &[&str]) {
            let status = without_git_repo(&mut Command::new("git"))
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .current_dir(&self.dir)
                .status()
                .expect("git runs");
            assert!(status.success(), "git {args:?}");
        }

        fn run(&self, args: &[&str]) -> Output {
            without_git_repo(&mut Command::new(env!("CARGO_BIN_EXE_cargo-deslopfy")))
                .args(args)
                .current_dir(&self.dir)
                .output()
                .expect("cargo-deslopfy runs")
        }

        /// Runs an example, which is `cargo-deslopfy` plus one custom check. `cargo test` builds
        /// a `test = true` example only as a test harness, so `cargo run` builds the binary.
        fn run_example(&self, example: &str, args: &[&str]) -> Output {
            Command::new(env!("CARGO"))
                .args(["run", "--quiet", "--locked", "--manifest-path"])
                .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
                .args(["--example", example, "--"])
                .args(args)
                .current_dir(&self.dir)
                .output()
                .expect("the example runs")
        }
    }

    impl Drop for Project {
        fn drop(&mut self) {
            if let Err(error) = std::fs::remove_dir_all(&self.dir) {
                eprintln!("cannot remove {}: {error}", self.dir.display());
            }
        }
    }

    fn stdout(output: &Output) -> String {
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn stderr(output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }

    const SHORT_NAME: &str = "pub fn first() {\n    // TODO: finish it\n}\n";

    #[test]
    fn a_silent_fallback_is_reported_and_one_that_uses_the_error_is_not() {
        let project = Project::new(
            "default_messages",
            &[(
                "src/lib.rs",
                "pub fn silent(p: &str) -> Vec<u8> { std::fs::read(p).unwrap_or_default() }\n\
                 pub fn logged(p: &str) -> Vec<u8> { std::fs::read(p).unwrap_or_else(|e| { eprintln!(\"{e}\"); Vec::new() }) }\n",
            )],
        );
        let output = project.run(&[]);
        let text = stdout(&output);
        let lines: Vec<&str> = text
            .lines()
            .filter(|line| line.contains("[result-to-default]"))
            .collect();
        assert_eq!(lines.len(), 1, "only the silent one: {text}");
        assert!(
            lines.iter().any(|line| line.contains("with no trace")),
            "silent: {text}"
        );
        assert!(
            lines.iter().all(|line| line.contains("src/lib.rs:1:")),
            "the fallback that prints its error is not a made-up default: {text}"
        );
    }

    #[test]
    fn a_clean_project_exits_0() {
        let project = Project::new("clean_project", &[("src/lib.rs", "pub fn first() {}\n")]);
        let output = project.run(&[]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "clean exits 0: {}",
            stdout(&output)
        );
        assert!(
            stdout(&output).contains("deslopfy: 0 violation(s) in 0 of 1 file(s)"),
            "summary"
        );
    }

    #[test]
    fn a_finding_exits_1_and_is_printed_with_line_and_column() {
        let project = Project::new("finding", &[("src/lib.rs", SHORT_NAME)]);
        let output = project.run(&["lint"]);
        assert_eq!(output.status.code(), Some(1), "finding exits 1");
        assert!(
            stdout(&output).contains("src/lib.rs:2:5: [todo-marker]"),
            "file:line:column: [rule]: {}",
            stdout(&output)
        );
    }

    #[test]
    fn cargo_passes_its_subcommand_name_as_the_first_argument() {
        let project = Project::new("cargo_arg", &[("src/lib.rs", SHORT_NAME)]);
        assert_eq!(
            project.run(&["deslopfy"]).status.code(),
            Some(1),
            "bare subcommand lints"
        );
        let rules = project.run(&["deslopfy", "rules"]);
        assert_eq!(rules.status.code(), Some(0), "subcommand then rules");
        assert!(stdout(&rules).contains("blocking-in-async"), "lists rules");
    }

    #[test]
    fn tests_benches_and_examples_are_linted_with_workspace_relative_paths() {
        let project = Project::new(
            "all_targets",
            &[
                ("src/lib.rs", "pub fn first() {}\n"),
                ("tests/it.rs", SHORT_NAME),
                ("examples/demo.rs", SHORT_NAME),
            ],
        );
        let output = stdout(&project.run(&[]));
        assert!(
            output.contains("tests/it.rs:2:5"),
            "tests are linted: {output}"
        );
        assert!(
            output.contains("examples/demo.rs:2:5"),
            "examples are linted: {output}"
        );
    }

    #[test]
    fn target_directories_are_skipped() {
        let project = Project::new(
            "skips_target",
            &[
                ("src/lib.rs", "pub fn first() {}\n"),
                ("src/target/gen.rs", SHORT_NAME),
            ],
        );
        let output = project.run(&[]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "target/ is skipped: {}",
            stdout(&output)
        );
    }

    #[test]
    fn measure_rejects_an_unknown_rule_and_lists_the_valid_ones() {
        let project = Project::new("measure_unknown", &[("src/lib.rs", "")]);
        let output = project.run(&["measure", "no-such-rule"]);
        assert_eq!(
            output.status.code(),
            Some(2),
            "unknown rule exits 2: {}",
            stderr(&output)
        );
        assert!(
            stderr(&output).contains("magic-number"),
            "lists valid rules: {}",
            stderr(&output)
        );
    }

    #[test]
    fn measure_without_a_rule_exits_2() {
        let project = Project::new("measure_bare", &[("src/lib.rs", "")]);
        assert_eq!(
            project.run(&["measure"]).status.code(),
            Some(2),
            "rule is required"
        );
    }

    #[test]
    fn measure_counts_findings_and_sizes_a_rule_that_is_off() {
        let project = Project::new(
            "measure_opt_in",
            &[("src/lib.rs", "pub fn first() -> u32 {\n    42\n}\n")],
        );
        assert_eq!(
            project.run(&[]).status.code(),
            Some(0),
            "magic-number is off by default"
        );
        let output = project.run(&["measure", "magic-number"]);
        assert_eq!(output.status.code(), Some(0), "measure always exits 0");
        assert!(
            stdout(&output).contains("magic-number: 1 finding(s)"),
            "{}",
            stdout(&output)
        );
    }

    #[test]
    fn an_unknown_command_exits_2_with_usage() {
        let project = Project::new("unknown_command", &[("src/lib.rs", "")]);
        let output = project.run(&["frobnicate"]);
        assert_eq!(output.status.code(), Some(2), "usage error");
        assert!(stderr(&output).contains("usage:"), "{}", stderr(&output));
    }

    #[test]
    fn outside_a_cargo_workspace_it_exits_2() {
        let dir = std::env::temp_dir().join(format!(
            "{}-no_cargo-{}",
            module_path!().replace("::", "-"),
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("temp directory is writable");
        let output = Command::new(env!("CARGO_BIN_EXE_cargo-deslopfy"))
            .current_dir(&dir)
            .output()
            .expect("cargo-deslopfy runs");
        let removed = std::fs::remove_dir_all(&dir);
        assert_eq!(
            output.status.code(),
            Some(2),
            "no workspace is a usage error"
        );
        assert!(removed.is_ok(), "temp directory is removed");
    }

    #[test]
    fn a_plain_off_on_a_core_rule_exits_2_and_shows_the_explicit_form() {
        let project = Project::new(
            "core_in_config",
            &[
                ("src/lib.rs", ""),
                ("deslopfy.toml", "[rules]\ntest-cannot-fail = \"off\"\n"),
            ],
        );
        let output = project.run(&[]);
        assert_eq!(
            output.status.code(),
            Some(2),
            "a plain off on a core rule is refused"
        );
        assert!(
            stderr(&output).contains("{ off = ") && stderr(&output).contains("lint-allow"),
            "shows the explicit form and the per-line escape: {}",
            stderr(&output)
        );
    }

    #[test]
    fn unknown_rules_options_and_keys_in_the_config_exit_2() {
        for (name, config) in [
            ("unknown_rule", "[rules]\nno-such = \"on\"\n"),
            ("unknown_option", "[options.magic-number]\nno-such = []\n"),
            ("unknown_table", "[nope]\n"),
        ] {
            let project = Project::new(name, &[("src/lib.rs", ""), ("deslopfy.toml", config)]);
            assert_eq!(
                project.run(&[]).status.code(),
                Some(2),
                "{name} is a config error"
            );
        }
    }

    #[test]
    fn an_exclude_glob_that_matches_nothing_exits_2() {
        let project = Project::new(
            "dead_exclude",
            &[
                ("src/lib.rs", ""),
                ("deslopfy.toml", "[paths]\nexclude = [\"nothing/**\"]\n"),
            ],
        );
        let output = project.run(&[]);
        assert_eq!(output.status.code(), Some(2), "a dead glob is an error");
        assert!(
            stderr(&output).contains("nothing/**"),
            "names the glob: {}",
            stderr(&output)
        );
    }

    #[test]
    fn an_exclude_glob_removes_the_files_it_matches() {
        let project = Project::new(
            "live_exclude",
            &[
                ("src/lib.rs", "pub fn first() {}\n"),
                ("benches/slow.rs", SHORT_NAME),
                ("deslopfy.toml", "[paths]\nexclude = [\"benches/**\"]\n"),
            ],
        );
        let output = project.run(&[]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "excluded file is not linted: {}",
            stdout(&output)
        );
    }

    #[test]
    fn rules_lists_tier_and_state_and_follows_the_config() {
        let project = Project::new(
            "rules_listing",
            &[
                ("src/lib.rs", ""),
                (
                    "deslopfy.toml",
                    "[rules]\nmagic-number = \"on\"\ntodo-marker = \"off\"\n",
                ),
            ],
        );
        let output = project.run(&["rules"]);
        let listing = stdout(&output);
        let row = |rule: &str| {
            listing
                .lines()
                .find(|line| line.starts_with(rule))
                .map(|line| line.split_whitespace().take(3).collect::<Vec<_>>())
                .unwrap_or_default()
        };
        assert_eq!(output.status.code(), Some(0), "rules exits 0");
        assert_eq!(
            row("test-cannot-fail"),
            ["test-cannot-fail", "core", "on"],
            "core is on"
        );
        assert_eq!(
            row("magic-number"),
            ["magic-number", "opt-in", "on"],
            "opt-in turned on"
        );
        assert_eq!(
            row("todo-marker"),
            ["todo-marker", "default", "off"],
            "default turned off"
        );
    }

    #[test]
    fn an_allow_for_a_rule_that_is_off_is_not_an_error() {
        let project = Project::new(
            "allow_when_off",
            &[
                (
                    "src/lib.rs",
                    "pub fn first() -> u8 {\n    // lint-allow(short-ident): the name is a loop convention here\n    let a = 1;\n    a\n}\n",
                ),
                ("deslopfy.toml", "[rules]\nshort-ident = \"off\"\n"),
            ],
        );
        let output = project.run(&[]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "nothing to suppress is fine: {}",
            stdout(&output)
        );
    }

    #[test]
    fn options_extend_secret_words_and_opaque_errors_suggest_neutrally() {
        let source = "#[derive(Debug)]\npub struct Login {\n    sapisid: String,\n}\n\npub fn run() -> Result<(), Box<dyn std::error::Error>> {\n    Ok(())\n}\n";
        let plain = Project::new(
            "options_default",
            &[
                ("src/lib.rs", source),
                ("deslopfy.toml", "[rules]\nopaque-error-type = \"on\"\n"),
            ],
        );
        let plain_output = stdout(&plain.run(&[]));
        assert!(
            plain_output.contains("your crate's error-report type"),
            "neutral suggestion: {plain_output}"
        );
        assert!(
            !plain_output.contains("[secret-in-debug]"),
            "sapisid is not a secret word by default: {plain_output}"
        );
        let configured = Project::new(
            "options_set",
            &[
                ("src/lib.rs", source),
                (
                    "deslopfy.toml",
                    "[options.secret-in-debug]\nextra-field-words = [\"sapisid\"]\n",
                ),
            ],
        );
        let output = stdout(&configured.run(&[]));
        assert!(
            output.contains("[secret-in-debug]"),
            "extra word is a secret: {output}"
        );
    }

    #[test]
    fn the_baseline_ratchets_equal_passes_growth_fails_shrinking_asks_to_regenerate() {
        let project = Project::new("ratchet", &[("src/lib.rs", SHORT_NAME)]);
        let written = project.run(&["baseline"]);
        assert_eq!(
            written.status.code(),
            Some(0),
            "baseline exits 0: {}",
            stderr(&written)
        );
        assert_eq!(
            project.run(&[]).status.code(),
            Some(0),
            "equal to the baseline passes"
        );
        project.write(
            "src/lib.rs",
            "pub fn first() {\n    // TODO: finish it\n    // TODO: and this\n}\n",
        );
        let grown = project.run(&[]);
        assert_eq!(grown.status.code(), Some(1), "growth fails");
        assert!(
            stdout(&grown).contains("[todo-marker]"),
            "reports the findings: {}",
            stdout(&grown)
        );
        project.write("src/lib.rs", "pub fn first() {}\n");
        let shrunk = project.run(&[]);
        assert_eq!(
            shrunk.status.code(),
            Some(1),
            "shrinking fails until regenerated"
        );
        assert!(
            stdout(&shrunk).contains("cargo deslopfy baseline"),
            "asks to regenerate: {}",
            stdout(&shrunk)
        );
        assert_eq!(
            project.run(&["baseline"]).status.code(),
            Some(0),
            "regenerates"
        );
        assert_eq!(
            project.run(&[]).status.code(),
            Some(0),
            "clean after regenerating"
        );
    }

    #[test]
    fn a_custom_rule_without_why_and_fix_exits_2_naming_the_rule_and_the_key() {
        let project = Project::new("unexplained", &[("src/lib.rs", "pub fn first() {}\n")]);
        let output = project.run_example("unexplained_rule", &[]);
        assert_eq!(output.status.code(), Some(2), "setup error");
        let message = stderr(&output);
        assert!(
            message.contains("`every-file` is missing why and fix")
                && message.contains("require-why-and-fix = false"),
            "names the rule, the fields and the switch: {message}"
        );
    }

    #[test]
    fn require_why_and_fix_false_lets_a_bare_rule_run_and_omits_the_empty_parts() {
        let project = Project::new(
            "unexplained_optional",
            &[
                ("src/lib.rs", "pub fn first() {}\n"),
                ("deslopfy.toml", "require-why-and-fix = false\n"),
            ],
        );
        let output = project.run_example("unexplained_rule", &[]);
        assert_eq!(output.status.code(), Some(1), "the finding is reported");
        assert!(
            stdout(&output).contains("src/lib.rs:1:1: [every-file] a file\n"),
            "only the what: {}",
            stdout(&output)
        );
    }

    #[test]
    fn json_format_prints_one_document_with_each_finding() {
        let project = Project::new("json", &[("src/lib.rs", SHORT_NAME)]);
        let output = project.run(&["--format", "json"]);
        assert_eq!(output.status.code(), Some(1), "findings still fail the run");
        let document: serde_json::Value =
            serde_json::from_str(&stdout(&output)).expect("stdout is one JSON document");
        let at = |pointer: &str| document.pointer(pointer).cloned();
        assert_eq!(
            at("/findings/0/path"),
            Some("src/lib.rs".into()),
            "path: {document}"
        );
        assert_eq!(at("/findings/0/line"), Some(2.into()), "line: {document}");
        assert_eq!(
            at("/findings/0/rule"),
            Some("todo-marker".into()),
            "rule: {document}"
        );
        assert_eq!(at("/files"), Some(1.into()), "file count: {document}");
    }

    #[test]
    fn an_unknown_format_is_a_usage_error() {
        let project = Project::new("format_typo", &[("src/lib.rs", "")]);
        let output = project.run(&["lint", "--format", "xml"]);
        assert_eq!(output.status.code(), Some(2), "usage error");
    }

    #[test]
    fn github_format_prints_one_workflow_command_per_finding() {
        let project = Project::new("github", &[("src/lib.rs", SHORT_NAME)]);
        let output = project.run(&["--format", "github"]);
        assert_eq!(output.status.code(), Some(1), "findings still fail the run");
        let printed = stdout(&output);
        let first = printed.lines().next().unwrap_or_default();
        assert!(
            first.starts_with("::error file=src/lib.rs,line=2,col=")
                && first.contains(",title=todo-marker::"),
            "annotation: {printed}"
        );
        assert!(
            printed.contains("deslopfy: 1 violation(s) in 1 of 1 file(s)"),
            "summary: {printed}"
        );
    }

    /// Only `test-cannot-fail` reports this: the early `return` before the assert.
    const CORE_FINDING: &str = "#[cfg(test)]\nmod tests {\n    #[test]\n    fn early_return() {\n        if skip() {\n            return;\n        }\n        assert!(run(), \"runs\");\n    }\n}\n";

    const CORE_OFF_REASON: &str = "our tests skip on purpose";

    fn core_off_config() -> String {
        format!("[rules]\ntest-cannot-fail = {{ off = \"  {CORE_OFF_REASON} \" }}\n")
    }

    #[test]
    fn a_core_rule_off_with_a_reason_passes_and_every_run_says_so() {
        let project = Project::new("core_off_reason", &[("src/lib.rs", CORE_FINDING)]);
        let without = project.run(&[]);
        assert_eq!(
            without.status.code(),
            Some(1),
            "the core finding fails without config: {}",
            stdout(&without)
        );
        assert!(
            stdout(&without).contains("[test-cannot-fail]"),
            "it is that rule: {}",
            stdout(&without)
        );
        project.write("deslopfy.toml", &core_off_config());
        let with = project.run(&[]);
        assert_eq!(
            with.status.code(),
            Some(0),
            "the warning does not change a clean exit: {}",
            stdout(&with)
        );
        let expected = format!(
            "deslopfy: warning: core rule test-cannot-fail is off (deslopfy.toml): {CORE_OFF_REASON}\n"
        );
        assert!(
            stderr(&with).contains(&expected),
            "warning line: {}",
            stderr(&with)
        );
    }

    #[test]
    fn a_core_rule_off_without_a_reason_says_no_reason_given() {
        let project = Project::new(
            "core_off_empty",
            &[
                ("src/lib.rs", ""),
                (
                    "deslopfy.toml",
                    "[rules]\nresult-to-default = { off = \"\" }\n",
                ),
            ],
        );
        let output = project.run(&[]);
        assert_eq!(output.status.code(), Some(0), "still clean");
        assert!(
            stderr(&output).contains(
                "deslopfy: warning: core rule result-to-default is off (deslopfy.toml): (no reason given)\n"
            ),
            "warning line: {}",
            stderr(&output)
        );
    }

    #[test]
    fn another_finding_still_exits_1_beside_a_disabled_core_rule() {
        let source = format!("{CORE_FINDING}{SHORT_NAME}");
        let config = core_off_config();
        let project = Project::new(
            "core_off_other",
            &[
                ("src/lib.rs", source.as_str()),
                ("deslopfy.toml", config.as_str()),
            ],
        );
        let output = project.run(&[]);
        let printed = stdout(&output);
        assert_eq!(output.status.code(), Some(1), "the todo still fails");
        assert!(
            printed.contains("[todo-marker]") && !printed.contains("[test-cannot-fail]"),
            "only the other rule reports: {printed}"
        );
        assert!(
            stderr(&output).contains("core rule test-cannot-fail is off"),
            "the warning is still printed: {}",
            stderr(&output)
        );
    }

    #[test]
    fn json_carries_the_disabled_core_rules_and_an_empty_array_without_config() {
        let project = Project::new("core_off_json", &[("src/lib.rs", "")]);
        let document = || -> serde_json::Value {
            serde_json::from_str(&stdout(&project.run(&["--format", "json"])))
                .expect("stdout is one JSON document")
        };
        assert_eq!(
            document().get("disabled_core"),
            Some(&serde_json::json!([])),
            "an empty array when nothing is off"
        );
        project.write("deslopfy.toml", &core_off_config());
        let disabled = document();
        assert_eq!(
            disabled.get("disabled_core"),
            Some(&serde_json::json!([
                { "rule": "test-cannot-fail", "reason": CORE_OFF_REASON }
            ])),
            "rule and trimmed reason: {disabled}"
        );
    }

    #[test]
    fn github_format_prints_a_warning_command_per_disabled_core_rule() {
        let project = Project::new(
            "core_off_github",
            &[
                ("src/lib.rs", ""),
                (
                    "deslopfy.toml",
                    "[rules]\nresult-to-default = { off = \"\" }\n",
                ),
            ],
        );
        let output = project.run(&["--format", "github"]);
        assert_eq!(output.status.code(), Some(0), "a warning is not a failure");
        assert_eq!(
            stdout(&output).lines().next(),
            Some(
                "::warning::core rule result-to-default is off (deslopfy.toml): (no reason given)"
            ),
            "annotation first: {}",
            stdout(&output)
        );
    }

    #[test]
    fn rules_shows_a_disabled_core_rule_as_off_configured() {
        let config = core_off_config();
        let project = Project::new(
            "core_off_rules",
            &[("src/lib.rs", ""), ("deslopfy.toml", config.as_str())],
        );
        let output = project.run(&["rules"]);
        let listing = stdout(&output);
        let row = listing
            .lines()
            .find(|line| line.starts_with("test-cannot-fail"))
            .map(|line| line.split_whitespace().take(3).collect::<Vec<_>>())
            .unwrap_or_default();
        assert_eq!(row, ["test-cannot-fail", "core", "off"], "core and off");
        assert!(listing.contains("off (configured)"), "{listing}");
        assert!(
            stderr(&output).contains("core rule test-cannot-fail is off"),
            "rules warns too: {}",
            stderr(&output)
        );
    }

    #[test]
    fn json_findings_carry_why_and_fix() {
        let project = Project::new("json_why", &[("src/lib.rs", SHORT_NAME)]);
        let document: serde_json::Value =
            serde_json::from_str(&stdout(&project.run(&["--format", "json"])))
                .expect("stdout is one JSON document");
        for key in ["why", "fix"] {
            let text = document.pointer(&format!("/findings/0/{key}"));
            assert!(
                text.and_then(serde_json::Value::as_str)
                    .is_some_and(|text| !text.is_empty()),
                "{key}: {document}"
            );
        }
    }

    #[test]
    fn version_prints_the_crate_version() {
        let project = Project::new("version", &[("src/lib.rs", "")]);
        for flag in ["--version", "-V"] {
            let output = project.run(&[flag]);
            assert_eq!(output.status.code(), Some(0), "{flag}");
            assert_eq!(
                stdout(&output),
                format!("deslopfy {}\n", env!("CARGO_PKG_VERSION"))
            );
        }
    }

    #[test]
    fn a_baseline_that_does_not_parse_says_to_regenerate_it() {
        let project = Project::new(
            "bad_baseline",
            &[("src/lib.rs", ""), ("deslopfy-baseline.toml", "oops = [")],
        );
        let output = project.run(&[]);
        assert_eq!(output.status.code(), Some(2), "a setup error");
        assert!(
            stderr(&output).contains("deslopfy-baseline.toml")
                && stderr(&output).contains("cargo deslopfy baseline")
                && !stderr(&output).contains("deslopfy.toml:"),
            "{}",
            stderr(&output)
        );
    }

    /// A project with one finding in `src/lib.rs` and a Latin-1 file that is not valid UTF-8.
    fn with_latin1(name: &str, config: &str) -> Project {
        let project = Project::new(name, &[("src/lib.rs", SHORT_NAME)]);
        std::fs::write(project.dir.join("src/latin1.rs"), b"// caf\xe9\n")
            .expect("project file is writable");
        if !config.is_empty() {
            project.write("deslopfy.toml", config);
        }
        project
    }

    #[test]
    fn a_file_that_is_not_utf8_is_skipped_with_a_warning() {
        let output = with_latin1("latin1", "").run(&[]);
        assert_eq!(output.status.code(), Some(1), "the other file is linted");
        assert!(
            stdout(&output).contains("src/lib.rs:2:"),
            "{}",
            stdout(&output)
        );
        assert!(
            stderr(&output).contains("warning: src/latin1.rs: not valid UTF-8"),
            "{}",
            stderr(&output)
        );
    }

    #[test]
    fn an_excluded_file_that_is_not_utf8_gives_no_warning() {
        let config = "[paths]\nexclude = [\"src/latin1.rs\"]\n";
        let output = with_latin1("latin1_excluded", config).run(&[]);
        assert_eq!(output.status.code(), Some(1), "the other file is linted");
        assert!(
            !stderr(&output).contains("UTF-8"),
            "no warning: {}",
            stderr(&output)
        );
    }

    #[test]
    fn changed_since_compares_against_the_merge_base() {
        let project = Project::new(
            "merge_base",
            &[("src/lib.rs", "pub fn first() {\n    // TODO: old\n}\n")],
        );
        project.git(&["init", "--quiet"]);
        project.git(&["checkout", "--quiet", "-b", "main"]);
        project.git(&["add", "."]);
        project.git(&["commit", "--quiet", "-m", "base"]);
        project.git(&["checkout", "--quiet", "-b", "feature"]);
        project.git(&["checkout", "--quiet", "main"]);
        project.write(
            "src/lib.rs",
            "pub fn first() {\n    // TODO: edited on main\n}\n",
        );
        project.git(&["commit", "--quiet", "-am", "main moves on"]);
        project.git(&["checkout", "--quiet", "feature"]);
        let output = project.run(&["--changed-since", "main"]);
        assert!(
            !stdout(&output).contains("src/lib.rs:2:"),
            "a line only main changed is not the branch's: {}",
            stdout(&output)
        );
    }

    /// A committed project with one finding-free file, and a `git` that runs in it.
    fn committed(name: &str, config: &[&str]) -> Project {
        let project = Project::new(name, &[("src/lib.rs", "pub fn first() {}\n")]);
        project.git(&["init", "--quiet"]);
        for setting in config {
            project.git(&["config", setting, "true"]);
        }
        project.git(&["add", "."]);
        project.git(&["commit", "--quiet", "-m", "base"]);
        project
    }

    #[test]
    fn changed_since_sees_a_path_git_would_quote() {
        let project = committed("accented", &[]);
        project.write("src/ação/mod.rs", "// TODO: untracked\n");
        project.git(&["add", "."]);
        let output = project.run(&["--changed-since", "HEAD"]);
        assert!(
            stdout(&output).contains("src/ação/mod.rs:1:"),
            "a non-ASCII path is matched: {}",
            stdout(&output)
        );
    }

    #[test]
    fn changed_since_sees_a_path_with_a_space() {
        let project = committed("spaced", &[]);
        project.write("src/sp ace.rs", "pub fn first() {}\n");
        project.write("src/my dir/x.rs", "pub fn first() {}\n");
        project.git(&["add", "."]);
        project.git(&["commit", "--quiet", "-m", "spaced"]);
        project.write("src/sp ace.rs", "pub fn first() {}\n// TODO: new\n");
        project.write("src/my dir/x.rs", "pub fn first() {}\n// TODO: new\n");
        let output = project.run(&["--changed-since", "HEAD"]);
        let printed = stdout(&output);
        assert!(
            printed.contains("src/sp ace.rs:2:") && printed.contains("src/my dir/x.rs:2:"),
            "a changed file with a space in its path is matched: {printed}"
        );
    }

    #[test]
    fn changed_since_ignores_the_users_diff_prefix_settings() {
        for setting in ["diff.noprefix", "diff.mnemonicPrefix"] {
            let project = committed(&setting.replace('.', "_"), &[setting]);
            project.write("src/lib.rs", "pub fn first() {}\n// TODO: new\n");
            let output = project.run(&["--changed-since", "HEAD"]);
            assert!(
                stdout(&output).contains("src/lib.rs:2:"),
                "{setting} does not hide a changed tracked file: {}",
                stdout(&output)
            );
        }
    }

    #[test]
    fn changed_since_reports_only_lines_the_change_touched() {
        let project = Project::new(
            "changed",
            &[("src/lib.rs", "pub fn first() {\n    // TODO: old\n}\n")],
        );
        project.git(&["init", "--quiet"]);
        project.git(&["add", "."]);
        project.git(&["commit", "--quiet", "-m", "base"]);
        project.write(
            "src/lib.rs",
            "pub fn first() {\n    // TODO: old\n    // TODO: new\n}\n",
        );
        project.write("src/fresh.rs", "// TODO: untracked\n");
        let output = project.run(&["--changed-since", "HEAD"]);
        let printed = stdout(&output);
        assert!(
            printed.contains("src/lib.rs:3:") && !printed.contains("src/lib.rs:2:"),
            "only the added line of a tracked file: {printed}"
        );
        assert!(
            printed.contains("src/fresh.rs:1:"),
            "an untracked file is new as a whole: {printed}"
        );
    }

    #[test]
    fn a_file_with_a_syntax_error_is_named_on_stderr() {
        let project = Project::new(
            "broken",
            &[("src/lib.rs", "pub fn first() {\n    let = ;\n}\n")],
        );
        let output = project.run(&[]);
        assert!(
            stderr(&output).contains("warning: src/lib.rs:2: syntax error"),
            "the broken file and line are named: {}",
            stderr(&output)
        );
    }

    #[test]
    fn a_file_of_escape_codes_is_skipped_with_a_warning() {
        let project = Project::new(
            "not_rust",
            &[("src/lib.rs", "// TODO: shown\n\u{1b}[0mfn first() {}\n")],
        );
        let output = project.run(&[]);
        assert!(output.status.success(), "no finding, so success");
        assert!(
            !stdout(&output).contains("src/lib.rs:"),
            "{}",
            stdout(&output)
        );
        assert!(
            stderr(&output).contains("warning: src/lib.rs: skipped because it is not Rust source"),
            "{}",
            stderr(&output)
        );
    }

    #[test]
    fn an_escape_code_in_a_literal_of_a_file_that_parses_is_still_linted() {
        let project = Project::new(
            "escape_literal",
            &[(
                "src/lib.rs",
                "// TODO: shown\npub const RESET: &str = \"\u{1b}[0m\";\n",
            )],
        );
        let output = project.run(&[]);
        assert!(
            stdout(&output).contains("src/lib.rs:1:"),
            "{}",
            stdout(&output)
        );
        assert!(!stderr(&output).contains("not Rust source"));
    }

    #[test]
    fn a_later_line_syntax_error_still_reports_findings() {
        let project = Project::new(
            "late_error",
            &[(
                "src/lib.rs",
                "// TODO: first\npub fn first() {\n    let = ;\n}\n",
            )],
        );
        let output = project.run(&[]);
        assert!(
            stdout(&output).contains("src/lib.rs:1:"),
            "{}",
            stdout(&output)
        );
        assert!(stderr(&output).contains("warning: src/lib.rs:3: syntax error"));
        assert!(!stderr(&output).contains("not Rust source"));
    }

    #[test]
    fn a_file_of_an_older_edition_gets_no_syntax_warning() {
        let project = Project::new(
            "older_edition",
            &[("src/lib.rs", "mod gen {\n    pub fn first() {}\n}\n")],
        );
        let output = project.run(&[]);
        assert!(
            !stderr(&output).contains("syntax error"),
            "`gen` is a name before edition 2024: {}",
            stderr(&output)
        );
    }

    #[test]
    fn a_file_that_parses_gets_no_syntax_warning() {
        let project = Project::new("whole", &[("src/lib.rs", "pub fn first() {}\n")]);
        let output = project.run(&[]);
        assert!(
            !stderr(&output).contains("syntax error"),
            "no warning for a clean parse: {}",
            stderr(&output)
        );
    }

    #[test]
    fn a_custom_finding_renders_what_why_fix_on_one_line() {
        let project = Project::new(
            "explained",
            &[("src/lib.rs", "pub fn noisy() {\n    println!(\"hi\");\n}\n")],
        );
        let output = project.run_example("custom_rule", &[]);
        assert_eq!(output.status.code(), Some(1), "the finding is reported");
        assert!(
            stdout(&output).contains("src/lib.rs:2:5: [println-in-lib] `println!` in a library; a library that prints writes to the caller's stdout, which it cannot silence; return the text or log it so the caller decides\n"),
            "what; why; fix: {}",
            stdout(&output)
        );
    }

    #[test]
    fn a_custom_binary_runs_as_its_own_cargo_subcommand() {
        let project = Project::new("mylint", &[("src/lib.rs", "")]);
        let built = project.run_example("custom_rule", &["rules"]);
        assert_eq!(built.status.code(), Some(0), "the example builds and runs");
        let example = Path::new(env!("CARGO_BIN_EXE_cargo-deslopfy"))
            .parent()
            .expect("the binary is in a directory")
            .join("examples/custom_rule");
        let renamed = project.dir.join("cargo-mylint");
        let copied = std::fs::copy(&example, &renamed).expect("the example binary is copied");
        assert!(copied > 0, "the copy is not empty");
        let as_cargo = |args: &[&str]| {
            Command::new(&renamed)
                .args(args)
                .current_dir(&project.dir)
                .output()
                .expect("the renamed binary runs")
        };
        let listing = as_cargo(&["mylint", "rules"]);
        assert_eq!(listing.status.code(), Some(0), "{}", stderr(&listing));
        assert!(
            stdout(&listing).contains("println-in-lib"),
            "cargo passes the subcommand name first: {}",
            stdout(&listing)
        );
        let typo = as_cargo(&["mylint", "lnt"]);
        assert_eq!(typo.status.code(), Some(2), "a usage error");
        assert!(
            stderr(&typo).contains("cargo mylint measure")
                && !stderr(&typo).contains("cargo deslopfy"),
            "the usage names the custom command: {}",
            stderr(&typo)
        );
        let version = as_cargo(&["mylint", "--version"]);
        assert_eq!(
            stdout(&version),
            format!("mylint (deslopfy {})\n", env!("CARGO_PKG_VERSION"))
        );
        assert!(
            stdout(&as_cargo(&["mylint"])).starts_with("mylint: "),
            "the summary names the binary"
        );
    }

    #[test]
    fn rules_lists_why_and_fix_under_each_rule() {
        let project = Project::new("rules_why_fix", &[("src/lib.rs", "")]);
        let listing = stdout(&project.run_example("custom_rule", &["rules"]));
        assert!(
            listing.contains("  why: a library that prints writes to the caller's stdout")
                && listing.contains("  fix: return the text or log it so the caller decides"),
            "why and fix are listed: {listing}"
        );
    }
}
