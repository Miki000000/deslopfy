//@ rules: blocking-transitive
//@ file: src/util.rs
pub fn ensure_dir() {
    std::fs::create_dir_all("d");
}

pub fn read_cfg() -> String {
    std::fs::read_to_string("c").unwrap_or_default()
}

//@ file: src/a.rs
async fn first() {
    crate::util::ensure_dir(); //~ blocking-transitive: reached from 3 async functions
    crate::util::read_cfg(); //~ blocking-transitive
}

async fn second() {
    crate::util::ensure_dir();
}

//@ file: src/b.rs
async fn third() {
    crate::util::ensure_dir();
}
