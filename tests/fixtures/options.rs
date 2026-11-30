//@ rules: magic-number, secret-in-debug, flattened-error, opaque-error-type, comment-without-why
//@ file: src/defaults.rs
use ratatui::layout::Constraint;

fn layout() {
    open().mode(0o600); //~ magic-number
    let rows = [Constraint::Length(3)]; //~ magic-number
}

#[derive(Debug)]
struct Session {
    sapisid: String,
    password: String, //~ secret-in-debug
}

pub fn load() -> Result<(), String> { //~ opaque-error-type
    Ok(())
}

fn flatten() {
    run().map_err(|e| e.to_string()); //~ flattened-error
}
//@ file: src/words.rs
fn why() {
    // reads the cache first perché la rete è lenta //~ comment-without-why
    cache();
}
