//@ rules: chat-residue
//@ file: src/chat.rs
// Here's the updated function with error handling //~ chat-residue: the chat assistant
fn a() {}

// Certainly! This handles the empty case //~ chat-residue
fn b() {}

// I've added a guard for the empty case //~ chat-residue
fn c() {}

// let me know if it should retry //~ chat-residue
fn d() {}

// Key changes: guard first //~ chat-residue
fn e() {}

fn f() {
    // all done, hope this helps //~ chat-residue
}

/// I've added this so callers can retry //~ chat-residue
fn g() {}

/// Updated function: now retries //~ chat-residue
fn h() {}

// HERE'S the fix //~ chat-residue
fn j() {}

// Here’s the curly one //~ chat-residue
fn k() {}

//@ file: src/clean.rs
// we hold the lock because the writer may run
fn a() {}

// This certainly is not a start: certainly mid-sentence is prose
fn b() {}

/// Here's an example of the call
fn c() {}

/// Feel free to open an issue for more formats
fn d() {}

/// Here is the list of supported formats
fn e() {}

// the cache lets me skip the disk read
fn f() {}
