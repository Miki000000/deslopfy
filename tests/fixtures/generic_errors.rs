//@ rules: generic-error-message
//@ file: src/errors.rs
fn run() -> Result<(), String> {
    return Err("Something went wrong!".to_string()); //~ generic-error-message: would fit any failure
}

fn more() -> Result<(), Failure> {
    let a = fetch().context("request failed"); //~ generic-error-message
    let b = fetch().expect("an error occurred while processing the request"); //~ generic-error-message
    if bad() {
        bail!("Unable to complete the operation, please try again later"); //~ generic-error-message
    }
    Err(anyhow!("Unexpected error")) //~ generic-error-message
}

fn panics() {
    panic!("oops, something went wrong"); //~ generic-error-message
}

#[derive(Debug)]
enum Failure {
    #[error("Unknown error")] //~ generic-error-message
    Unknown,
    #[error("config is missing the `name` field")]
    Missing,
}

//@ file: src/clean.rs
fn specific() -> Result<(), String> {
    let a = Err("config is missing the `name` field".to_string());
    let b = fetch().context("failed to read settings.toml");
    let c = fetch().expect("the server must start");
    bail!("Something went wrong: {error}");
    let d = Err(format!("failed to process request {id}"));
    a
}

fn mixed() {
    panic!("could not find the player entity");
    let e = fetch().context("");
}

#[test]
fn in_a_test() {
    let a = fetch().expect("an error occurred");
    panic!("oops");
}
