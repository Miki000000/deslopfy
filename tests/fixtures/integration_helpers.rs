//@ rules: test-without-assertion
//@ file: tests/roundtrip.rs
mod common;

#[test]
fn roundtrips() {
    common::check_roundtrip("abc");
}
//@ file: tests/common/mod.rs
pub fn check_roundtrip(input: &str) {
    assert_eq!(decode(&encode(input)), input);
}
