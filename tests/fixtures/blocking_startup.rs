//@ rules: blocking-in-async, blocking-transitive
//@ file: src/main.rs
fn read_config() -> String {
    std::fs::read_to_string("x").unwrap_or_default()
}

async fn main() {
    let cfg = std::fs::read_to_string("config.toml");
    let again = read_config();
    let listener = bind(cfg);
    let late = std::fs::read_to_string("late.toml"); //~ blocking-in-async
    let chained = read_config(); //~ blocking-transitive
}

//@ file: src/awaiting.rs
#[tokio::main]
async fn main() {
    let first = std::fs::read("a");
    fetch().await;
    let second = std::fs::read("b"); //~ blocking-in-async
}

//@ file: src/spawning.rs
async fn main() {
    let ready = std::fs::read("a");
    tokio::spawn(work());
    let after = std::fs::read("b"); //~ blocking-in-async
}

async fn handler() {
    let inside = std::fs::read("c"); //~ blocking-in-async
}
