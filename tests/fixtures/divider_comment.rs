//@ rules: divider-comment
//@ file: src/dividers.rs
// ====================================== //~ divider-comment: divider line
fn a() {}

// ---- missing config file ---- //~ divider-comment
fn b() {}

// ****** //~ divider-comment
fn c() {}

// #### //~ divider-comment

// ~~~~ helpers ~~~~ //~ divider-comment
fn d() {}

// region //~ divider-comment
fn e() {}

// endregion //~ divider-comment

// ──────────── //~ divider-comment
fn f() {}

// ──── Section ──── //~ divider-comment
fn g() {}

// ---- start of a title //~ divider-comment
fn h() {}

//@ file: src/clean.rs
// ----> next state
fn arrows() {}

// ====> done
fn done() {}

/// ==========
/// a doc table border
fn a() {}

//////// four slashes are not a comment rule
fn b() {}

// -- a short dash is prose
fn c() {}

// --- three is punctuation
fn d() {}

// ---- this sentence is far too long to be a title, it explains why the lock is held here
fn e() {}

// region of the cache is warmed first
fn f() {}

// the ruler is made of = signs
fn g() {}
