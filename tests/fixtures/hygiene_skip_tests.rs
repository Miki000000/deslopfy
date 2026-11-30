//@ rules: blanket-expect
//@ config: options.blanket-expect.skip-tests = true
//@ file: src/lib.rs
#![allow(unused)] //~ blanket-expect

#[allow(clippy::all)] //~ blanket-expect
fn production() {}

#[cfg(test)]
mod tests {
    #[allow(clippy::all)]
    fn helper() {}
}

#[test]
#[allow(clippy::all)]
fn case() {}
//@ file: tests/root.rs
#![allow(unused)]
