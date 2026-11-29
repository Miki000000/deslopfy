//@ rules: silenced-dead-code
//@ file: src/lib.rs
pub mod shaders;
pub mod lib_only;

//@ file: src/main.rs
mod shaders;

fn main() {}

//@ file: src/shaders.rs
#[allow(dead_code)] //~ silenced-dead-code: compiled twice (lib and bin)
pub fn material() {}

//@ file: src/lib_only.rs
#[allow(dead_code)] //~ silenced-dead-code: suppresses nothing
pub fn only_the_lib_has_it() {}
