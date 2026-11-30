//@ rules: if-let-ok-without-else
//@ file: src/sync.rs
use std::fs;

struct Store;

impl Store {
    fn load(&self, key: u8) -> Result<u8, Failure> { Ok(key) }
    fn var(&self, name: &str) -> Result<String, Failure> { Ok(name.into()) }
}

fn unseen(store: Store, path: &Path, rx: Receiver) {
    if let Ok(text) = fs::read_to_string(path) { //~ if-let-ok-without-else
        use_it(text);
    }
    if let Ok(value) = store.load(1) { //~ if-let-ok-without-else
        use_it(value);
    }
    if let Ok(number) = store.var("N").map(|text| text.parse::<u8>()) { //~ if-let-ok-without-else
        use_it(number);
    }
}

//@ file: src/clean.rs
fn clean(store: Store, path: &Path, rx: Receiver, text: &str) {
    if let Ok(text) = fs::read_to_string(path) {
        use_it(text);
    } else {
        warn!("unreadable");
    }
    if let Ok(message) = rx.try_recv() {
        use_it(message);
    }
    if let Ok(number) = text.parse::<u8>() {
        use_it(number);
    }
    if let Ok(true) = store.var("FLAG").map(|text| text == "1") {
        use_it(true);
    }
    if let Ok(found) = lookup(text) {
        use_it(found);
    }
    let kept = if let Ok(value) = store.load(1) { value } else { 0 };
}

#[test]
fn in_a_test(path: &Path) {
    if let Ok(text) = fs::read_to_string(path) {
        use_it(text);
    }
}
