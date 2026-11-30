//@ rules: hedge-comment
//@ file: src/hedges.rs
fn write_stream() {
    // i think we can write the TcpStream here without a lock //~ hedge-comment: doubts its own code
    send();
    // Hopefully the buffer is flushed by now //~ hedge-comment
    flush();
    // not sure why this is needed //~ hedge-comment
    wait();
    // this seems to work on linux //~ hedge-comment
    run();
    // probably works with an empty list //~ hedge-comment
    empty();
    // might not work on windows //~ hedge-comment
    port();
    // fingers crossed //~ hedge-comment
    go();
    // I believe the order is stable //~ hedge-comment
    sort();
    // This should work for utf-8 names //~ hedge-comment
    names();
}

/// This should work with any reader, hopefully
fn documented() {}

fn requirements() {
    // callers should work with the raw bytes
    a();
    // the client should work offline
    b();
    // should work around the kernel bug by retrying
    c();
}

fn prose() {
    // we hold the lock because the writer may run
    lock();
    // thinking about it, the cache is never warm
    cache();
    // work on this later
    later();
}

#[test]
fn expectations() {
    // The function should work with debug enabled
    run();
    // hopefully this passes
    run();
}

//@ file: tests/api.rs
// Test with different path separators (should work on all platforms)
fn helper() {}
