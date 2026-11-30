//@ rules: test-without-assertion, smoke-test
//@ file: src/helpers.rs
fn parse_file(path: &str) -> Settings {
    toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn check_all(items: &[u8]) {
    assert!(!items.is_empty(), "has items");
}

struct Pipeline;
struct Loader;

impl Pipeline {
    fn new(ctx: u8) -> Self { Pipeline }
}

impl Loader {
    fn new(path: &str) -> Self { read(path).unwrap(); Loader }
}

fn outer_helper() { inner_helper(); }
fn inner_helper() { run().unwrap(); }

fn plain_build(ctx: u8) -> u8 { ctx }

#[test]
fn follows_an_unwrapping_helper() {
    parse_file("settings.toml");
}

#[test]
fn follows_an_asserting_helper() {
    check_all(&[1]);
}

#[test]
fn smoke_test_of_a_constructor() { //~ smoke-test
    let _pipeline = Pipeline::new(1); // Should not panic
}

#[test]
fn follows_the_qualified_constructor() {
    let _loader = Loader::new("x");
}

#[test]
fn follows_a_helper_of_a_helper() {
    outer_helper();
}

#[test]
fn calls_a_plain_function() { //~ smoke-test
    plain_build(1);
}

//@ file: src/app.rs
#[test]
fn runs_only() { run(); } //~ smoke-test
#[test]
fn asserts_or_true() {
    assert!(total_damage(2, 3) > 0 || true);
}
#[test]
fn asserts_or_value() {
    assert!(total_damage(2, 3) > 0 || flag());
}

#[tokio::test]
async fn runs_async() { run().await; } //~ smoke-test

#[test]
fn asserts() { assert_eq!(run(), 1, "one"); }

#[test]
fn asserts_in_a_helper() { assert_played(&run()); }

#[test]
fn propagates() -> Result<(), Failure> { run()?; Ok(()) }

#[test]
fn returns_the_result() -> Result<(), Failure> { run() }

#[test]
#[should_panic]
fn panics() { run(); }

#[tokio::test]
async fn awaits_and_asserts() { assert!(run().await.is_ok(), "ok"); }

#[test]
fn result_without_failure_point() -> Result<(), Failure> { run(); Ok(()) } //~ smoke-test

#[test]
fn result_returns_an_error() -> Result<(), Failure> { run(); if bad() { return Err(Failure); } Ok(()) }

#[test]
fn unwraps() { run().unwrap(); }

#[test]
fn expects() { run().expect("runs"); }

#[test]
fn unwraps_err() { run().unwrap_err(); }

#[test]
fn expects_err() { run().expect_err("fails"); }

#[test]
fn panics_by_hand() { let Some(found) = run() else { panic!("no value") }; }

#[test]
fn unreachable_by_hand() { match run() { Ok(_) => {} Err(_) => unreachable!("never") } }

#[test]
fn only_a_name() { let asserted = run(); } //~ smoke-test

#[test]
fn defaults_instead_of_failing() { run().unwrap_or_default(); } //~ smoke-test

#[test]
fn question_mark_in_a_closure() { let f = || run()?; f(); } //~ smoke-test

#[test]
fn asserts_in_a_detached_thread() { std::thread::spawn(|| assert!(run(), "runs")); } //~ smoke-test

fn not_a_test() { run(); }

#[cfg(test)]
fn helper() { run(); }

//@ file: src/clean.rs
#[test]
fn checked() { assert!(run(), "runs"); }

//@ file: src/widgets/table.rs
fn test_case(input: &str, expected: &str) {
    assert_eq!(render(input), expected, "rendered");
}
fn check(input: &str) {
    assert!(valid(input), "valid");
}

#[test]
fn table_renders() {
    test_case("a", "a");
}

#[test]
fn table_checks() { //~ smoke-test
    check("a");
}

//@ file: src/widgets/list.rs
fn test_case(input: &str, expected: &str) {
    assert_eq!(render_list(input), expected, "rendered");
}
fn check(input: &str) {
    render_list(input);
}

#[test]
fn list_renders() {
    test_case("b", "b");
}

#[test]
#[cfg_attr(debug_assertions, should_panic(expected = "overflow"))]
fn overflows_in_debug() {
    render_list("a very long line");
}

#[test]
fn never_asserts() { //~ test-without-assertion
    for case in vec![] {
        assert!(valid(case), "valid");
    }
}

#[test]
fn never_asserts_either() { //~ test-without-assertion
    for case in [] {
        assert!(valid(case), "valid");
    }
}

#[test]
fn asserts_each() {
    for case in ["a", "b"] {
        assert!(valid(case), "valid");
    }
}

#[test]
fn ui() {
    let cases = trybuild::TestCases::new();
    cases.compile_fail("tests/ui/*.rs");
}

//@ file: src/nothing.rs
#[test]
fn empty() {} //~ test-without-assertion

#[test]
fn prints_only() { println!("hi"); } //~ test-without-assertion

#[test]
fn ok_only() -> Result<(), Failure> { Ok(()) } //~ test-without-assertion

//@ file: src/libraries.rs
#[test]
fn mdbook_helpers() { book.check_file("a.html", "x"); }

#[test]
fn command_expectations() { cmd.expect_failure().expect_stderr("boom"); }

#[test]
fn assert_cmd_chain() { cmd.assert().success(); }

#[test]
fn verifies() { verify(&value); }

#[test]
fn mock_expectation() { mock.expect_save().times(1); }

#[test]
fn trycmd_cases() { trycmd::TestCases::new().case("tests/cmd/*.toml"); }

#[test]
fn helper_bound_to_a_variable() {
    let test = assert_de_tokens_error::<Value>;
    test(&tokens, "boom");
}

#[test]
fn bound_to_a_plain_function() { //~ smoke-test
    let test = build::<Value>;
    test(&tokens);
}

#[test]
fn checked_arithmetic_is_not_a_check() { //~ smoke-test
    total.checked_add(1);
}

#[test]
fn property_macro() { prop_assert_eq!(parse("1"), 1); }

#[test]
fn check_macro_of_another_crate() { check!(parse("1"), 1); }

#[test]
fn ensure_in_a_result_test() -> Result<(), Failure> { ensure!(run()); Ok(()) }

#[test]
fn bail_in_a_result_test() -> Result<(), Failure> { if bad() { bail!("bad"); } Ok(()) }

#[test]
fn ensure_without_a_result() { ensure!(run()); } //~ smoke-test

macro_rules! asserts_parse {
    ($a:expr, $b:expr) => { assert_eq!(parse($a), $b) };
}

macro_rules! only_runs {
    ($a:expr) => { parse($a) };
}

#[test]
fn crate_macro_that_asserts() { asserts_parse!("1", 1); }

#[test]
fn crate_macro_that_only_runs() { only_runs!("1"); } //~ smoke-test

#[rstest]
fn rstest_runs() { run(); } //~ smoke-test

#[test_case(1)]
fn test_case_runs(n: u8) { run(n); } //~ smoke-test

#[wasm_bindgen_test]
fn wasm_runs() { run(); } //~ smoke-test

#[quickcheck]
fn quickcheck_runs(n: u8) { run(n); } //~ smoke-test

#[proptest]
fn proptest_runs(n: u8) { run(n); } //~ smoke-test

#[rstest]
fn rstest_asserts() { assert!(run(), "runs"); }
