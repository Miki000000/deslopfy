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

//@ file: src/literal_braces.rs
fn braces() {
    let a = fetch().context("failed to read {path}"); //~ generic-error-message: printed literally
    let b = fetch().expect("failed {}"); //~ generic-error-message: printed literally
    let c: Result<(), String> = Err("failed {}".to_string()); //~ generic-error-message: do not format
    let d = fetch().context(""); //~ generic-error-message: would fit any failure
    let e = fetch().expect("   "); //~ generic-error-message
    let f: Result<(), String> = Err("".into()); //~ generic-error-message
    let g = fetch().expect("missing value {}"); //~ generic-error-message: printed literally
}

//@ file: src/clean.rs
fn formatted() -> Result<(), String> {
    let g = Err(format!("git {} failed", args.join(" ")));
    let h = format!("git {}: {msg}", cmd);
    let i = Err(format!("`git {}` failed: {}", cmd, stderr));
    let j: Result<(), String> = Err(args.join(" "));
    let a = fetch().with_context(|| format!("failed to read {path}"));
    let b = fetch().context(format!("failed to read {path}"));
    let c = Err(format!("failed {}", code));
    let escaped = fetch().context("literal {{braces}} are meant");
    panic!("failed to read {path}");
}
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
}

#[test]
fn in_a_test() {
    let a = fetch().expect("an error occurred");
    panic!("oops");
}

//@ file: src/project_macros.rs
fn project_macros() {
    let a = Err(miette!("file {path} is invalid"));
    let b = Err(my_error!("file {path} is invalid"));
    let c = fetch().context("file {path} is invalid"); //~ generic-error-message: printed literally
}
