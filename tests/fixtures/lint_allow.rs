//@ rules: lint-allow, todo-marker, blocking-in-async, comment-without-why, version-suffix-ident, blanket-expect
//@ file: src/app.rs
use std::process::Command;

// lint-allow(todo-marker): tracked upstream issue
// TODO: x, because y

// lint-allow(todo-marker) //~ lint-allow
// TODO: x, because y //~ todo-marker

// lint-allow(nope): why not here //~ lint-allow
fn unknown_rule() {}

// lint-allow(todo-marker): stale entry kept //~ lint-allow
fn suppresses_nothing() {}

async fn allow_above_the_reported_method() {
    Command::new("x")
        .arg("y")
        // lint-allow(blocking-in-async): measured under 1 ms
        .output();
}

async fn allow_above_the_chain_start_misses_the_method() {
    // lint-allow(blocking-in-async): wrong line here //~ lint-allow
    Command::new("x")
        .arg("y")
        .output(); //~ blocking-in-async
}

async fn trailing_allow() {
    std::thread::sleep(d); // lint-allow(blocking-in-async): dedicated thread here
}

async fn allow_reaches_past_comments_and_blank_lines() {
    // lint-allow(blocking-in-async): measured and accepted
    // a second comment, since reviewers asked for context

    std::thread::sleep(d);
}

async fn trailing_allow_covers_only_its_own_line() {
    std::thread::sleep(d); // lint-allow(blocking-in-async): dedicated thread here
    std::thread::sleep(d); //~ blocking-in-async
}

async fn trailing_allow_does_not_reach_the_next_code_line() {
    std::thread::sleep(d); // lint-allow(blocking-in-async): dedicated thread here

    std::thread::sleep(d); //~ blocking-in-async
}

async fn one_allow_covers_every_finding_of_its_line() {
    // lint-allow(blocking-in-async): both calls are measured
    std::thread::sleep(d); std::thread::sleep(d);
}

fn allow_over_a_comment_reaches_the_next_nonblank_line() {
    // lint-allow(comment-without-why): legacy note kept as is

    // parse the header
    parse();
}

fn allow_for_a_comment_rule_covers_only_the_next_nonblank_line() {
    // lint-allow(comment-without-why): legacy note kept as is //~ lint-allow
    parse();
    // parse the header //~ comment-without-why
    parse();
}

// lint-allow(todo-marker): ok //~ lint-allow
// TODO: x, because y //~ todo-marker

// lint-allow(todo-marker): todo marker //~ lint-allow
// TODO: x, because y //~ todo-marker

// lint-allow(todo-marker): todo-marker //~ lint-allow
// TODO: x, because y //~ todo-marker

// lint-allow(todo-marker): todo-marker todo-marker todo-marker //~ lint-allow
// TODO: x, because y //~ todo-marker

// lint-allow(todo-marker): todo marker todo //~ lint-allow
// TODO: x, because y //~ todo-marker

// lint-allow(todo-marker): the marker stays, tracked upstream
// TODO: x, because y

//@ file: src/clean.rs
async fn allowed() {
    // lint-allow(blocking-in-async): measured and accepted
    std::thread::sleep(d);
}
//@ file: src/attrs.rs
fn parse() {}
fn load() {}

// lint-allow(version-suffix-ident): the name mirrors the wire format
#[inline]
fn parse_v2() {}

// lint-allow(version-suffix-ident): the name mirrors the wire format
#[cfg_attr(
    feature = "x",
    inline
)]
/// A doc between the attributes and the item.
#[must_use]
fn load_v2() {}

// lint-allow(blanket-expect): legacy module kept as is
#[allow(clippy::all)]
fn legacy() {}

// lint-allow(version-suffix-ident): reaches the item line only //~ lint-allow
#[inline]
fn plain() {
    let speed = 0;
    let speed_v2 = 1; //~ version-suffix-ident
}

// lint-allow(version-suffix-ident): nothing below needs it //~ lint-allow
#[inline]
fn quiet() {}
