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

//@ file: src/bin/spawning.rs
async fn main() {
    let ready = std::fs::read("a");
    tokio::spawn(work());
    let after = std::fs::read("b"); //~ blocking-in-async
}

async fn handler() {
    let inside = std::fs::read("c"); //~ blocking-in-async
}

//@ file: src/bin/looping.rs
async fn main() {
    let boot = std::fs::read("a");
    loop {
        let stream = listener.accept();
        let blocked = std::fs::read("b"); //~ blocking-in-async
        tokio::spawn(handle(stream));
    }
}

//@ file: src/bin/selecting.rs
async fn main() {
    let boot = std::fs::read("a");
    loop {
        let pause = std::fs::read("b"); //~ blocking-in-async
        select! {
            _ = signal() => break,
        }
    }
}

//@ file: src/bin/joining.rs
async fn main() {
    let boot = std::fs::read("a");
    tokio::join!(first(), second());
    let after = std::fs::read("b"); //~ blocking-in-async
}

//@ file: src/bin/closures.rs
async fn main() {
    let reader = || std::fs::read("a"); //~ blocking-in-async
    tokio::spawn(work());
    reader();
}

//@ file: src/helpers.rs
async fn main() {
    let not_the_entry_point = std::fs::read("a"); //~ blocking-in-async
}

//@ file: src/bin/blocks.rs
async fn main() {
    let deferred = async { std::fs::read("a") }; //~ blocking-in-async
    other().await;
    deferred.await;
}

//@ file: crates/app/src/server.rs
async fn main() {
    let not_a_root = std::fs::read("a"); //~ blocking-in-async
}

//@ file: crates/app/src/main.rs
async fn main() {
    let boot = std::fs::read("a");
    tokio::spawn(work());
}
