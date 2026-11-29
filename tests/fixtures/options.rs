//@ rules: magic-number, secret-in-debug, forbidden-error-types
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

fn load() -> Result<(), String> { //~ forbidden-error-types
    Ok(())
}

fn flatten() {
    run().map_err(|e| e.to_string()); //~ forbidden-error-types
}
