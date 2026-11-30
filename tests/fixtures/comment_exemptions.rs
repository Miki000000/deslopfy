//@ rules: comment-without-why, redundant-comment, commented-out-code, todo-marker
//@ file: src/exempt.rs
fn argument_names() {
    connect(/* wanter = */ false);
    connect(/*name:*/ true);
}

fn empty_blocks(x: u8) {
    match x {
        0 => { /* nothing to do */ }
        1 => {
            // do nothing
        }
        2 => { /* no-op */ }
        _ => {}
    }
    if x > 3 {
        // parse the header //~ comment-without-why
        parse();
    }
}

// Default //~ comment-without-why
#[cfg(feature = "one")]
fn one() {}
#[cfg(feature = "two")]
fn two() {}

fn todos() {
    // TODO(#1138): handle the empty case
    // FIXME(#123)
    // TODO: see #1234
    // HACK: until https://github.com/o/r/issues/77 lands
    // XXX: tracked in https://github.com/o/r/pull/5
    // TODO: handle the empty case //~ todo-marker
    // TODO(alice): later //~ todo-marker
    // TODO: next line has a link
    // https://github.com/o/r/issues/9
    // FIXME: the link is two lines below //~ todo-marker
    //
    // https://github.com/o/r/issues/9
    // TODO: tracked at #x //~ todo-marker
}

fn notation() {
    // r[p3] = r[p1] + r[p2] //~ comment-without-why
    first();
    // O(1) //~ comment-without-why
    first();
    // O(n^2) //~ comment-without-why
    first();
    // e.g. foo(x) //~ comment-without-why
    first();
    // i.e. x.len() //~ comment-without-why
    first();
    // let x = compute(); //~ commented-out-code
    // foo(bar);
    first();
}

fn nested_prose() {
    // // underlying io will return the logic error upon write,
    // // so we are testing that the io_buf does not trigger a write
    // // when there is nothing to flush
    let mock = 1;
}
