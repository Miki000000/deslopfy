//@ rules: blanket-expect
//@ rust-version: 1.56
//@ file: src/app.rs
#[allow(clippy::all)] //~ blanket-expect: #[allow(<lint>)]
fn grouped() {}

// the lint is wrong for this shape
#[allow(clippy::all)]
fn explained() {}

//@ file: src/inner.rs
#![allow(dead_code)] //~ blanket-expect: #[allow(<lint>)]
