//@ rules: blocking-in-async, blocking-fs-probe, blocking-transitive, fixed-temp-path
//@ file: src/lib.rs
fn slow() {
    std::fs::read("x");
}

async fn production() {
    std::fs::read("x"); //~ blocking-in-async
    if path.exists() {} //~ blocking-fs-probe
    slow(); //~ blocking-transitive
}

#[tokio::test]
async fn test_may_block() {
    std::fs::read("x");
    if path.exists() {}
    slow();
}

#[cfg(test)]
mod tests {
    async fn helper() {
        std::fs::read("x");
        if path.exists() {}
        slow();
    }
}
//@ file: tests/it.rs
async fn helper_without_attribute() {
    std::fs::read("x");
    if path.exists() {}
}

fn scratch() {
    std::fs::write("/tmp/shared", "1"); //~ fixed-temp-path
}
//@ file: crates/member/tests/it.rs
fn scratch() {
    std::fs::write("/tmp/shared", "1"); //~ fixed-temp-path
}
//@ file: src/clean.rs
fn scratch() {
    std::fs::write("/tmp/shared", "1");
}
