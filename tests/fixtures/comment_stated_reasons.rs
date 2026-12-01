//@ rules: comment-without-why
//@ file: src/reasons.rs
fn reasons(flag: &AtomicBool) {
    // NOTE(unsafe): atomic read with no side effects
    read(flag);
    // note: the pool is shared
    read(flag);
    // No need for this to be a #[test], we just want to make sure it compiles
    read(flag);
    // However, the call above _must not_ have invalidated the slice
    read(flag);
    // Keep the lock short in order to hold it briefly
    read(flag);
    // This is called twice //~ comment-without-why
    read(flag);
    // Notebook of calls //~ comment-without-why
    read(flag);
    // Required, with equals //~ comment-without-why
    read(flag);
    // Required //~ comment-without-why
    read(flag);
    // Required. //~ comment-without-why
    read(flag);
    // The handle must outlive the pool
    read(flag);
    // Required, because the parser needs it
    read(flag);
}
