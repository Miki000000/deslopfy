//@ rules: result-to-default
//@ file: src/config.rs
fn port(s: &str) -> u16 {
    s.parse().unwrap_or(8080) //~ result-to-default
}

fn retries(s: &str) -> u8 {
    s.parse().unwrap()
}
