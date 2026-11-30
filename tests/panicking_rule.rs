//! A panicking custom check ends the run with one clean message: no `panicked at` line of the
//! default hook and no backtrace unless `RUST_BACKTRACE` asks for one.

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::{Command, Output};

    /// The project directory, removed on drop even when an assertion fails.
    struct Scratch(std::path::PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            if let Err(error) = std::fs::remove_dir_all(&self.0) {
                eprintln!("cannot remove {}: {error}", self.0.display());
            }
        }
    }

    fn run_in_project(backtrace: Option<&str>) -> Output {
        let scratch = Scratch(std::env::temp_dir().join(format!(
            "{}-{}-{}",
            module_path!().replace("::", "-"),
            std::process::id(),
            backtrace.unwrap_or("quiet")
        )));
        let dir = &scratch.0;
        std::fs::create_dir_all(dir.join("src")).expect("project directory is writable");
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"panicking\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
        )
        .expect("manifest is writable");
        std::fs::write(dir.join("src/lib.rs"), "pub fn first() {}\n").expect("source is writable");
        Command::new(env!("CARGO"))
            .args(["run", "--quiet", "--locked", "--manifest-path"])
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
            .args(["--example", "panicking_rule"])
            .current_dir(dir)
            .env_remove("RUST_BACKTRACE")
            .envs(backtrace.map(|value| ("RUST_BACKTRACE", value)))
            .output()
            .expect("the example runs")
    }

    #[test]
    fn a_panicking_check_prints_only_the_clean_message() {
        let output = run_in_project(None);
        let err = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "setup error: {err}");
        assert!(
            err.contains("always-panics")
                && err.contains("the check is broken")
                && err.contains("panicking_rule.rs:"),
            "rule, message and place: {err}"
        );
        assert!(
            !err.contains("panicked at") && !err.contains("thread '"),
            "no hook output: {err}"
        );
    }

    #[test]
    fn rust_backtrace_brings_the_hook_output_back() {
        let output = run_in_project(Some("1"));
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(err.contains("panicked at"), "the hook runs: {err}");
    }
}
