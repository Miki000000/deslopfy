//! Runs every fixture of `tests/fixtures` against the built-in rules, and requires a failing and
//! a clean case for each of them.

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn every_fixture_matches_and_every_rule_has_failing_and_clean_cases() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let problems = deslopfy::testing::check_fixtures(&dir, &[deslopfy::builtin()]);
        assert!(problems.is_empty(), "\n{}", problems.join("\n"));
    }
}
