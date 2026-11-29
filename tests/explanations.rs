//! The fixture harness refuses a custom rule with an empty `why` or `fix`, so its author sees it
//! in `cargo test`, unless the project turned `require-why-and-fix` off.

#[cfg(test)]
mod tests {
    use std::path::Path;

    use deslopfy::testing::{Explanations, check_fixtures, check_fixtures_with};
    use deslopfy::{Check, Findings, RuleInfo, SourceFile, Tier};

    static BARE: [RuleInfo; 1] = [RuleInfo::new(
        "println-in-lib",
        Tier::Default,
        "bare",
        "   ",
        "",
    )];

    struct Bare;

    impl Check for Bare {
        fn rules(&self) -> &'static [RuleInfo] {
            &BARE
        }

        fn check(&self, _file: &SourceFile<'_>, _out: &mut Findings<'_>) {}
    }

    fn problems(explanations: Explanations) -> Vec<String> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/fixtures/custom_rule");
        check_fixtures_with(&dir, &[Box::new(Bare)], explanations)
    }

    #[test]
    fn the_harness_names_a_rule_with_a_blank_why_or_an_empty_fix() {
        let found = problems(Explanations::Required);
        assert!(
            found
                .iter()
                .any(|problem| problem.contains("`println-in-lib` is missing why and fix")),
            "reports both fields: {found:?}"
        );
    }

    #[test]
    fn optional_explanations_do_not_report_the_empty_fields() {
        let found = problems(Explanations::Optional);
        assert!(
            found.iter().all(|problem| !problem.contains("is missing")),
            "no explanation problem: {found:?}"
        );
    }

    #[test]
    fn check_fixtures_requires_explanations_by_default() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/fixtures/custom_rule");
        let found = check_fixtures(&dir, &[Box::new(Bare)]);
        assert_eq!(found, problems(Explanations::Required), "same as Required");
    }
}
