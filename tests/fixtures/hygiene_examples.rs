//@ rules: deferral-phrase
//@ file: examples/demo.rs
fn main() {
    // error handling omitted for brevity
    // for now this stays //~ deferral-phrase
    run();
}
//@ file: src/lib.rs
fn run() {
    // error handling omitted for brevity //~ deferral-phrase
    work();
}
