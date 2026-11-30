//@ rules: result-to-default
//@ file: src/store.rs
use std::fs;
use std::fs::File;
use std::io::{self, Read};

struct Handle;

impl Handle {
    fn save(&self, path: u8) -> Result<(), Failure> { Ok(()) }
    fn find(&self, key: u8) -> Option<u8> { None }
}

fn local_fail(a: u8) -> io::Result<()> { Ok(()) }
fn local_value(a: u8) -> u8 { a }
fn local_option(a: u8) -> Option<u8> { None }

fn std_calls(path: &Path) {
    let bytes = std::fs::read(path).unwrap_or_default(); //~ result-to-default
    let meta = fs::metadata(path).unwrap_or(fallback); //~ result-to-default: with no trace
    let dir = fs::read_dir(path).unwrap_or_else(|_| empty()); //~ result-to-default
}

fn passthrough(path: &Path) {
    let name = fs::read_to_string(path).map(|text| text.trim().to_owned()).unwrap_or_default(); //~ result-to-default
    let mapped = fs::read(path).map_err(|e| e.kind()).unwrap_or_default(); //~ result-to-default
}

async fn awaited(tx: Sender, handle: Handle) {
    let flushed = tx.flush().await.unwrap_or_default(); //~ result-to-default
}

fn load(path: String) -> Result<String, Failure> { Ok(path) }

fn identity_is_not_a_default(text: String, p: PathBuf, path: PathBuf, other: PathBuf) {
    let a = fs::canonicalize(&p).unwrap_or(p);
    let a2 = fs::canonicalize(&p).unwrap_or(p.clone());
    let b = fs::canonicalize(&p).unwrap_or(other); //~ result-to-default
    let c = fs::canonicalize(&p).unwrap_or(p.join("x")); //~ result-to-default
    let reads = load(text.clone()).unwrap_or(text); //~ result-to-default
    let d = fs::canonicalize(&path).unwrap_or_else(|_| path.to_path_buf());
    let e = fs::read_to_string(&path).unwrap_or(path); //~ result-to-default
    let g = fs::canonicalize(&p).map(|c| c.join("x")).unwrap_or(p); //~ result-to-default
}

fn logged(path: &Path) {
    let a = fs::read(path).unwrap_or_else(|e| { warn!("read failed: {e}"); Vec::new() });
    let b = fs::read(path).map_or_else(|err| { eprintln!("{}", err); 0 }, |bytes| bytes.len());
}

fn builders() {
    let defaulted = fs::read(path).ok().unwrap_or(fallback); //~ result-to-default
    let counted = fs::read(path).map_or(0, |bytes| bytes.len()); //~ result-to-default
    let lazily = fs::read(path).map_or_else(|_| 0, |bytes| bytes.len()); //~ result-to-default
    let viaok = fs::read(path).ok().map_or(0, |bytes| bytes.len()); //~ result-to-default
    let client = reqwest::Client::builder().timeout(limit).build().unwrap_or_default(); //~ result-to-default
    let other = reqwest::ClientBuilder::new().build().unwrap_or_default(); //~ result-to-default
}

fn not_results(handle: Handle, text: &str, items: Vec<u8>) {
    let number = text.parse::<u8>().ok();
    let small = u8::try_from(300_u32).ok();
    let into = items.len().try_into().unwrap_or_default();
    let found = handle.find(1).unwrap_or_default();
    let option = local_option(1).unwrap_or(0);
    let value = local_value(1);
    let first = items.first().copied().unwrap_or_default();
    let lookup = map.get(&key).cloned().unwrap_or_default();
    let block = async { 1 }.await;
    let result = fs::read(path);
    let kept = result.ok();
    let propagated = fs::read(path).ok()?;
    let matched = fs::read(path).unwrap();
    let checked = fs::read(path)?;
    let upper = std::env::var("HOME").ok();
}

fn propagates(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    Some(text)
}

#[cfg(test)]
mod tests {
    fn reads() {
        let text = std::fs::read_to_string("x").ok();
        let data = std::fs::read("x").unwrap_or_default();
    }
}

#[test]
fn reads_in_a_test() {
    let text = std::fs::read_to_string("x").ok();
}

fn exits(path: &Path) {
    let a = fs::read(path).unwrap_or_else(|e| process::exit(2)); //~ result-to-default
}

//@ file: src/clean.rs
use std::process;

fn fail(e: Failure) -> ! { process::exit(1) }
fn report(e: Failure) -> ! { process::exit(2) }

fn diverging_fallbacks(path: &Path) {
    fs::remove_dir_all(path).ok();
    let a = fs::read(path).unwrap_or_else(|e| fail(e));
    let b = fs::read(path).unwrap_or_else(|e| { eprintln!("{e}"); process::exit(1) });
    let c = fs::read(path).unwrap_or_else(|e| panic!("{e}"));
    let d = fs::read(path).unwrap_or_else(|e| unreachable!());
    let e = fs::read(path).unwrap_or_else(|e| std::process::exit(2));
    let f = fs::read(path).unwrap_or_else(|e| std::process::abort());
}
fn quiet(path: &Path) -> std::io::Result<String> {
    let text = std::fs::read_to_string(path)?;
    match std::fs::read(path) {
        Ok(bytes) => use_it(bytes),
        Err(error) => return Err(error),
    }
    Ok(text)
}

//@ file: benches/read.rs
fn bench(path: &Path) {
    let data = std::fs::read(path).unwrap_or_default();
}

//@ file: build.rs
fn main() {
    let text = std::fs::read_to_string("x").unwrap_or_default();
}

//@ file: src/build.rs
fn main() {
    let text = std::fs::read_to_string("x").unwrap_or_default(); //~ result-to-default
}

//@ file: src/cmd/build.rs
fn run(path: &Path) {
    let text = std::fs::read_to_string(path).unwrap_or_default(); //~ result-to-default
}

//@ file: src/settings.rs
use std::env;
use std::fs;

struct Tokens;

impl Tokens {
    fn parse(&self) -> Option<u8> { None }
}

fn conversions(s: &str, text: &str, tokens: Tokens) {
    let port = s.parse::<u16>().unwrap_or(8080); //~ result-to-default: `parse`
    let trimmed = s.trim().parse::<u16>().map(|p| p + 1).unwrap_or(0); //~ result-to-default
    let home = env::var("HOME").unwrap_or_default();
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "sh".into());
    let byte = u8::from_str_radix(s, 16).unwrap_or(0); //~ result-to-default: `from_str_radix`
    let addr = Ipv4Addr::from_str(s).unwrap_or(Ipv4Addr::LOCALHOST); //~ result-to-default
    let json: Settings = serde_json::from_str(text).unwrap_or_default(); //~ result-to-default
    let bytes: Settings = serde_json::from_slice(text.as_bytes()).unwrap_or_default(); //~ result-to-default
    let saved: Settings = toml::from_str(text).unwrap_or_default(); //~ result-to-default
    let own = tokens.parse().unwrap_or(0);
    let os = env::var_os("HOME").unwrap_or_default();
    let kept = s.parse::<u16>().ok();
    let checked = s.parse::<u16>()?;
}

fn matched(s: &str, path: &Path) {
    let n = match s.parse::<u8>() { Ok(v) => v, Err(_) => 0 }; //~ result-to-default: `parse`
    let bytes = match fs::read(path) { Ok(b) => b, Err(_) => Vec::new() }; //~ result-to-default
    let len = match fs::read(path) { Ok(b) => b.len(), Err(..) => { 0 } }; //~ result-to-default
    let named = match fs::read(path) { Ok(b) => b, Err(_ignored) => vec![] }; //~ result-to-default
    let fallback = match s.parse::<u8>() { Err(_) => LIMIT, Ok(v) => v }; //~ result-to-default
    let negative = match s.parse::<i32>() { Ok(v) => v, Err(_) => -1 }; //~ result-to-default
    let negated = match s.parse::<i32>() { Ok(v) => v, Err(_) => -offset(s) };
    let bound = match s.parse::<u8>() { Ok(v) => v, Err(e) => { warn!("{e}"); 0 } };
    let returned = match s.parse::<u8>() { Ok(v) => v, Err(_) => return };
    let panicked = match s.parse::<u8>() { Ok(v) => v, Err(_) => panic!("bad number") };
    let defaulted = match s.parse::<u8>() { Ok(v) => v, Err(_) => Default::default() };
    let other = match lookup(s) { Some(v) => v, None => 0 };
    let computed = match s.parse::<u8>() { Ok(v) => v, Err(_) => recompute(s) };
}

#[cfg(test)]
mod settings_tests {
    fn port(s: &str) -> u16 {
        s.parse().unwrap_or(8080)
    }
}

// `Tokens::parse` above makes an inferred `parse()` ambiguous in this crate.
fn ambiguous(s: &str) -> u16 {
    s.parse().unwrap_or(8080)
}

fn via_binding(s: &str, x: u64) -> u8 {
    let parsed = s.parse::<u8>();
    let saturated = match u32::try_from(x) { Err(_) => u32::MAX, Ok(v) => v };
    match parsed { Ok(v) => v, Err(_) => 0 } //~ result-to-default
}

fn unreachable(path: &Path) -> Vec<u8> {
    let a = match fs::read(path) { Ok(b) => b, Err(_) => unsafe { hint::unreachable_unchecked() } };
    match fs::read(path) { Ok(b) => b, Err(_) => hint::unreachable_unchecked() }
}

//@ file: src/lookup.rs
use std::collections::HashMap;
use std::env;

struct Store;

impl Store {
    fn get(&self, key: &str) -> Result<u8, Failure> { Ok(1) }

    fn cached(&self, key: &str) -> u8 {
        self.get(key).unwrap_or(0) //~ result-to-default: `get`
    }
}

fn lookups(map: HashMap<String, u8>, store: Store, key: &str) {
    let count = map.get(key).map(|v| *v).unwrap_or(0);
    let local = HashMap::new();
    let other = local.get(key).map(|v| *v).unwrap_or(0);
    let stored = store.get(key).unwrap_or(0); //~ result-to-default
    let port: u16 = env::var("PORT").ok().and_then(|v| v.parse().ok()).unwrap_or(80); //~ result-to-default: `var`
}

//@ file: src/uses_error.rs
use std::fs;

fn handled(path: &Path) {
    let a = fs::read(path).unwrap_or_else(syn::Error::into_compile_error);
    let b = fs::read(path).unwrap_or_else(|err| { err.to_compile_error() });
    let c = fs::read(path).unwrap_or_else(|body| body.map_err(wrap));
    let d = fs::read(path).map_or_else(|err| err.kind(), |bytes| bytes.len());
    let e = fs::read(path).ok().unwrap_or_else(Vec::new); //~ result-to-default
    let f = fs::read(path).unwrap_or_else(|_| Vec::new()); //~ result-to-default
    let g = fs::read(path).ok().unwrap_or_else(|_unused| Vec::new()); //~ result-to-default
    let h = fs::read(path).map_or_else(|_| 0, |bytes| bytes.len()); //~ result-to-default
}

//@ file: src/from_str.rs
struct Level;

impl Level {
    fn from_str(s: &str) -> Option<Self> { None }
}

fn levels(s: &str) {
    let own = Level::from_str(s).unwrap_or(Level);
    let addr = Ipv4Addr::from_str(s).unwrap_or(Ipv4Addr::LOCALHOST); //~ result-to-default
}

//@ file: src/env_vars.rs
use std::env;

fn vars() {
    let host = env::var("PGHOST").ok().unwrap_or_else(|| default_host(port));
    let home = env::var("HOME").unwrap_or_default();
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "sh".into());
    let port: u16 = env::var("PORT").ok().and_then(|v| v.parse().ok()).unwrap_or(80); //~ result-to-default: `var`
    let level: u8 = env::var("LEVEL").ok().and_then(|v| u8::from_str(&v).ok()).unwrap_or(1); //~ result-to-default
}
