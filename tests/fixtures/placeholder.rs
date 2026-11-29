//@ rules: placeholder-literal
//@ file: src/client.rs
const KEY: &str = "your-api-key-here"; //~ placeholder-literal: placeholder text
const TOKEN: &str = "<your token>"; //~ placeholder-literal: placeholder text
const PASS: &str = "changeme"; //~ placeholder-literal: placeholder text
const OTHER: &str = "Change-Me"; //~ placeholder-literal
const SECRET: &str = "Your_Secret_Here"; //~ placeholder-literal
const NOTE: &str = "Replace this"; //~ placeholder-literal
const FILL: &str = "insert-your-key-here"; //~ placeholder-literal
const FILL2: &str = "INSERT_TOKEN_HERE"; //~ placeholder-literal
const FILL3: &str = "<insert api key here>"; //~ placeholder-literal
const TEXT: &str = "Lorem ipsum dolor"; //~ placeholder-literal
const URL: &str = "https://example.com"; //~ placeholder-literal: reserved example host
const API: &str = "https://api.example.org/v1?x=1"; //~ placeholder-literal: reserved example host
const BARE: &str = "example.net:8080"; //~ placeholder-literal: reserved example host
const USER: &str = "https://user@example.com/x"; //~ placeholder-literal: reserved example host

fn build(id: u32) -> String {
    format!("https://example.com/api/{id}") //~ placeholder-literal: reserved example host
}

#[derive(clap::Parser)]
struct Args {
    #[arg(long, default_value = "https://example.com")] //~ placeholder-literal: reserved example host
    server: String,
    #[arg(long, help = "https://example.com")]
    other: String,
    #[arg(long, long_help = "Your key here, from the dashboard")]
    key: String,
}

#[command(about = "Talks to https://example.com")]
struct Cli;

//@ file: src/clean.rs
const HINT: &str = "Insert text here";
const HINT2: &str = "Insert your name here";
const PROMPT: &str = "Enter your password here";
const PROMPT2: &str = "Type your message here";
const ASK: &str = "Do you want to replace this file?";
const LONGER: &str = "replace this with the real one";
const EVENT: &str = "OnExchangeMessage";
const MAIL: &str = "alice@example.com";
const A: &str = "TODO";
const B: &str = "xxx";
const C: &str = "foo";
const D: &str = "see https://example.com for the docs";
const E: &str = "Replace with the new value before saving";
const F: &str = "https://exampleXcom.org/path";
const G: &str = "https://notexample.com";
const H: &str = "your own business";
const I: &str = "insert";

#[doc = "your-key-here"]
fn documented() {}

#[test]
fn in_a_test() {
    let key = "changeme";
    let url = "https://example.com";
}

//@ file: examples/demo.rs
const KEY: &str = "your-api-key-here";
const URL: &str = "https://example.com";

//@ file: tests/api.rs
const URL: &str = "https://example.com";
