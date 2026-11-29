//@ rules: comment-without-why
//@ config: options.comment-without-why.extra-why-words = ["porque", "pois"]
//@ file: src/words.rs
fn why() {
    // reads the cache first porque a rede e lenta
    cache();
    // reads the cache first pois a rede e lenta
    cache();
    // reads the cache first and then the network //~ comment-without-why
    cache();
}
