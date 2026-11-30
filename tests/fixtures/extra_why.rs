//@ rules: comment-without-why
//@ config: options.comment-without-why.extra-why-words = ["perché", "giacché"]
//@ file: src/words.rs
fn why() {
    // reads the cache first perché la rete è lenta
    cache();
    // reads the cache first giacché la rete è lenta
    cache();
    // reads the cache first and then the network //~ comment-without-why
    cache();
}

//@ file: src/titles.rs
fn titles() {
    // ===== Actual Benchmarks =====
    cache();
    // ---- Suffix Chapters ----
    cache();
    // ==========
    cache();
    // == Not Enough == //~ comment-without-why
    cache();
}
