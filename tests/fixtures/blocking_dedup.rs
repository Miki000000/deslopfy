//@ rules: blocking-transitive
//@ file: src/util.rs
pub fn ensure_dir() {
    std::fs::create_dir_all("d");
}

pub fn read_cfg() -> String {
    std::fs::read_to_string("c").unwrap_or_default()
}

async fn once_per_function() {
    ensure_dir(); //~ blocking-transitive
    ensure_dir();
    read_cfg(); //~ blocking-transitive
    ensure_dir();
}

async fn separate_function() {
    ensure_dir(); //~ blocking-transitive
}

async fn separate_block() {
    ensure_dir(); //~ blocking-transitive
    let task = async {
        ensure_dir(); //~ blocking-transitive
    };
}

//@ file: src/testing.rs
async fn helper() {
    crate::util::ensure_dir();
}

//@ file: src/test/clitools.rs
async fn helper() {
    crate::util::ensure_dir();
}
