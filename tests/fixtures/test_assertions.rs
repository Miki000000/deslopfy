//@ rules: test-without-assertion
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
fn smoke_test_of_a_constructor() { //~ test-without-assertion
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
fn calls_a_plain_function() { //~ test-without-assertion
    plain_build(1);
}

//@ file: src/app.rs
#[test]
fn runs_only() { run(); } //~ test-without-assertion
#[test]
fn asserts_or_true() {
    assert!(total_damage(2, 3) > 0 || true);
}
#[test]
fn asserts_or_value() {
    assert!(total_damage(2, 3) > 0 || flag());
}

#[tokio::test]
async fn runs_async() { run().await; } //~ test-without-assertion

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
fn result_without_failure_point() -> Result<(), Failure> { run(); Ok(()) } //~ test-without-assertion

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
fn only_a_name() { let asserted = run(); } //~ test-without-assertion

#[test]
fn defaults_instead_of_failing() { run().unwrap_or_default(); } //~ test-without-assertion

#[test]
fn question_mark_in_a_closure() { let f = || run()?; f(); } //~ test-without-assertion

#[test]
fn asserts_in_a_detached_thread() { std::thread::spawn(|| assert!(run(), "runs")); } //~ test-without-assertion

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
fn table_checks() { //~ test-without-assertion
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
