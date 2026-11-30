//@ rules: blanket-expect
//@ file: tests/support/mod.rs
#![allow(dead_code)]
#![allow(dead_code, unused_mut)] //~ blanket-expect: `unused_mut`
fn helper() {}
//@ file: tests/common/mod.rs
#![allow(unused_variables)] //~ blanket-expect
//@ file: tests/util/helpers.rs
#![expect(dead_code)]
//@ file: tests/ui/case.rs
#![allow(unused)]
//@ file: tests/macros/fail/case.rs
#![allow(unused)]
//@ file: tests/macros/pass/case.rs
#![allow(unused)]
//@ file: tests/root.rs
#![allow(dead_code)] //~ blanket-expect
//@ file: src/lib.rs
#![allow(dead_code)] //~ blanket-expect
