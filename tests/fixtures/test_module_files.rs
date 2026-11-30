//@ rules: magic-number
//@ file: src/parser.rs
#[cfg(test)]
mod tests;
mod util;

pub fn scale(x: u32) -> u32 {
    x * 1000 //~ magic-number
}
//@ file: src/parser/tests.rs
fn scale_in_test(x: u32) -> u32 {
    x * 1000
}
//@ file: src/parser/util.rs
fn scale_in_util(x: u32) -> u32 {
    x * 1000 //~ magic-number
}
