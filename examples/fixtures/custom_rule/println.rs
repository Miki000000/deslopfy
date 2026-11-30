//@ rules: println-in-lib
//@ file: src/lib.rs
pub fn noisy() {
    println!("hello"); //~ println-in-lib
}

macro_rules! shout {
    ($text:expr) => {
        println!("{}", $text) //~ println-in-lib
    };
}
//@ file: src/main.rs
fn main() {
    println!("ok");
}
