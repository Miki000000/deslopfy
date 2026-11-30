//@ rules: drop-call-result, swallowed-error
//@ file: src/player.rs
use std::fs::remove_file;

struct Handle;

impl Handle {
    fn send(&self, payload: u8) {}
    fn save(&self, path: u8) -> Result<(), Failure> { Ok(()) }
    fn touch(&self, path: u8) {}
    fn cancel_all(&self) -> color_eyre::Result<()> { Ok(()) }
}

fn local_ok(a: u8) -> u8 { a }
fn local_fail(a: u8) -> io::Result<()> { Ok(()) }

async fn dropped_calls(tx: Sender, handle: Handle) {
    drop(tx.send(1));
    remove_file(path).ok(); //~ drop-call-result
    tx.send(1).ok();
    drop(handle.send(1));
    drop(events.send(event));
    drop(tx.send(1).await);
    drop(handle.save(1)); //~ drop-call-result
    drop(handle.touch(1));
    drop(handle.cancel_all()); //~ drop-call-result
    drop(local_fail(1)); //~ drop-call-result
    drop(local_ok(1));
    drop(std::fs::remove_file(path)); //~ drop-call-result
    drop(remove_file(path)); //~ drop-call-result
    drop(tokio::fs::remove_file(path).await); //~ drop-call-result
    drop(std::thread::Builder::new().name("x".into()).spawn(work)); //~ drop-call-result
    std::mem::drop(tx.flush()); //~ drop-call-result
    drop(map.remove(key));
    drop(set.insert(item));
    drop(stack.pop());
    drop(std::thread::spawn(work));
    drop(mutex.lock().unwrap());
    drop(listener);
}

async fn dropped_bindings(tx: Sender) {
    let result = tx.send(1);
    drop(result);
    let kept = tx.send(1);
    log(&kept);
    drop(kept);
    let guard = mutex.lock().unwrap();
    drop(guard);
    drop(unbound);
}

async fn underscore_bindings(tx: Sender, handle: Handle) {
    let _sent = tx.send(1);
    let _saved = handle.save(1); //~ drop-call-result
    let _awaited = tx.send(1).await;
    let _renamed = handle.send(1);
    let _builder = std::thread::Builder::new().spawn(work); //~ drop-call-result
    let _checked = tx.send(1)?;
    let _awaited_checked = tx.send(1).await?;
    let _unwrapped = tx.send(1).unwrap();
    let _guard = span.enter();
    let _touched = handle.touch(1);
    let _file = std::fs::remove_file(path); //~ drop-call-result
    let _ = tx.send(1);
    let _ = handle.save(1); //~ drop-call-result
    let _ = tx.send(1)?;
    let _ = span.enter();
    let _ = handle.touch(1);
    let _ = std::fs::remove_file(path); //~ drop-call-result
}

//@ file: src/not_results.rs
struct Gate;
struct Other;

impl Gate {
    fn shared(&self) -> Result<(), Failure> { Ok(()) }
    fn only(&self) -> Result<(), Failure> { Ok(()) }
}

impl Other {
    fn shared(&self) -> u8 { 0 }
}

fn dropped_values(gate: Gate, lock: Lock, buf: Buf, one: Router, two: Router, file: File) {
    drop(gate.shared());
    drop(gate.only()); //~ drop-call-result
    let _kept = gate.shared();
    let _flagged = gate.only(); //~ drop-call-result
    unsafe { drop(Box::from_raw(p)) }
    drop(buf.drain(..n));
    let guard = lock.lock().await;
    drop(guard);
    let _guard = lock.write().await;
    drop(lock.write().await);
    drop(x.clone());
    drop(From::from(1));
    drop(fut.instrument(span));
    drop(x.into());
    let _: Router = one.merge(two);
    let _: io::Result<()> = file.flush(); //~ drop-call-result
    let _ = file.write(&buf); //~ drop-call-result
}


fn swallowing(items: Vec<u8>) {
    match fetch() { Ok(v) => use_it(v), Err(_) => {} } //~ swallowed-error
    match fetch() { Ok(v) => use_it(v), Err(_) => () } //~ swallowed-error
    match fetch() { Ok(v) => v, Err(_) => Default::default() } //~ swallowed-error
    match fetch() { Ok(v) => v, Err(_) => { continue; } } //~ swallowed-error
    match fetch() { Ok(v) => v, Err(_ignored) => continue } //~ swallowed-error
    match fetch() { Ok(v) => v, Err(_) => { warn!("failed"); } }
    match fetch() { Ok(v) => v, Err(error) => { tracing::warn!(%error); continue } }
    match fetch() { Ok(v) => v, Err(error) => return Err(error) }
    match fetch() { Ok(v) => v, Err(_) => return Err(Failure) }
    for item in items {
        let Ok(value) = fetch(item) else { continue }; //~ swallowed-error
        let Ok(value) = fetch(item) else { break }; //~ swallowed-error
        let Ok(value) = fetch(item) else { return }; //~ swallowed-error
        let Ok(value) = fetch(item) else {}; //~ swallowed-error
        let Ok(value) = fetch(item) else { warn!("failed"); continue };
        let Some(value) = lookup(item) else { continue };
        if let Err(_) = fetch(item) {} //~ swallowed-error
        if let Err(_) = fetch(item) { continue } //~ swallowed-error
        if let Err(_) = fetch(item) { return } //~ swallowed-error
        if let Err(error) = fetch(item) { warn!(%error) }
        if let Ok(value) = fetch(item) { use_it(value) }
        let value = fetch(item).ok()?;
    }
}

//@ file: src/collected.rs
fn collected(it: Vec<u8>, x: Thing) {
    let held: Vec<_> = it.iter().map(|v| x.ok()).collect();
    drop(held);
    let nested: Vec<Result<u8, Failure>> = it.iter().map(|v| step(*v)).collect();
    drop(nested);
    let plain = it.iter().map(|v| *v).collect::<Vec<u8>>();
    drop(plain);
    let failed: Result<Vec<u8>, Failure> = it.iter().map(|v| step(*v)).collect();
    drop(failed); //~ drop-call-result
    let turbo = it.iter().map(|v| step(*v)).collect::<Result<Vec<_>, _>>();
    drop(turbo); //~ drop-call-result
}

//@ file: src/lookups.rs
fn system(query: Query<&mut Transform>, mut other: Query<(Entity, &Health)>, store: Store) {
    let Ok(transform) = query.single() else { return }; //~ swallowed-error
    let Ok(mut health) = other.get_mut(entity) else { //~ swallowed-error
        return;
    };
    let Ok(value) = store.single() else { return }; //~ swallowed-error
}

fn not_a_param(entity: Entity) {
    let query = make_query();
    let Ok(transform) = query.single() else { return }; //~ swallowed-error
}

//@ file: src/statements.rs
use std::fs::remove_file;

fn discards(path: &Path) {
    remove_file(path).unwrap_or_default(); //~ drop-call-result: throws away the `Result`
    remove_file(path).unwrap_or(()); //~ drop-call-result
}

//@ file: src/handled_statements.rs
use std::fs::remove_file;

fn handles(path: &Path) {
    remove_file(path).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(2) });
    remove_file(path).unwrap_or_else(|e| panic!("{e}"));
    remove_file(path).unwrap_or_else(|e| warn!("{e}"));
    remove_file(path).unwrap_or_else(|_| ()); //~ drop-call-result
}

//@ file: src/sqlx_query.rs
use sqlx::query::Query;

async fn run(query: Query<'_, Sqlite, Args>, pool: Pool) {
    let Ok(done) = query.execute(&pool).await else { return }; //~ swallowed-error
    let Ok(row) = query.get(&pool) else { return }; //~ swallowed-error
}

//@ file: src/identity.rs
use std::fs;

fn normalize(raw: String) -> Result<String, Failure> { Ok(raw) }

fn expand_vars(raw: String) -> Result<String, Failure> { Ok(raw) }

fn identity(text: String, p: PathBuf, path: PathBuf, other: PathBuf) {
    let a = fs::canonicalize(&p).unwrap_or(p); //~ swallowed-error: any later check on it (containment, dedup) would see the unresolved value
    let b = fs::canonicalize(&path).unwrap_or(path.clone()); //~ swallowed-error
    let c = fs::canonicalize(&path).unwrap_or_else(|_| path.to_path_buf()); //~ swallowed-error
    let d = fs::canonicalize(&path).unwrap_or(other);
    let f = dunce::canonicalize(&p).unwrap_or(p.clone()); //~ swallowed-error
    let g = normalize(text).unwrap_or(text); //~ swallowed-error
    let h = expand_vars(text).unwrap_or(text); //~ swallowed-error
    let e = fs::canonicalize(&path).unwrap_or(path.join("x"));
}

//@ file: src/clean.rs
async fn quiet(tx: Sender) -> color_eyre::Result<()> {
    tx.send(1)?;
    if tx.flush().is_err() {
        return Ok(());
    }
    match fetch() {
        Ok(value) => use_it(value),
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

//@ file: src/ok_to_none.rs
use std::fs;
use std::fs::File;

struct Handle;

impl Handle {
    fn save(&self, path: u8) -> Result<(), Failure> { Ok(()) }
}

fn local_fail(a: u8) -> io::Result<()> { Ok(()) }

async fn ok_cases(path: &Path, tx: Sender, handle: Handle) {
    let text = fs::read_to_string(path).ok(); //~ swallowed-error
    let file = File::open(path).ok(); //~ swallowed-error
    let made = File::create(path).ok(); //~ swallowed-error
    let chained = fs::read_to_string(path).and_then(|text| parse(text)).ok(); //~ swallowed-error
    let sent = tx.send(1).await.ok(); //~ swallowed-error
    let saved = handle.save(1).ok(); //~ swallowed-error
    let local = local_fail(1).ok(); //~ swallowed-error
    let multi = handle
        .save(1)
        .ok(); //~ swallowed-error
    let tokio_file = tokio::fs::read(path).await.ok(); //~ swallowed-error
    let thread = std::thread::Builder::new().name("x".into()).spawn(work).ok(); //~ swallowed-error
    let propagated = fs::read(path).ok()?; //~ swallowed-error: turns its error into `None`
    let alt = fs::read(path).ok().or_else(|| backup()); //~ swallowed-error
    let mapped = fs::read(path).map_err(|e| e.kind()).ok(); //~ swallowed-error
    let kept = fs::read(path).map(|bytes| bytes.len()).ok(); //~ swallowed-error
    if let Some(bytes) = fs::read(path).ok() { //~ swallowed-error
        use_it(bytes);
    }
    self.station = fs::read(path).ok(); //~ swallowed-error
}

fn ok_clean(path: &Path, text: &str) {
    let number = text.parse::<u8>().ok();
    let chosen = fs::read(path).ok().unwrap_or(fallback);
    let sized = fs::read(path).ok().map_or(0, |bytes| bytes.len());
    let dir = fs::read(path).ok().unwrap_or_default();
    let long = fs::read(path).ok().map(|bytes| bytes.len()).unwrap_or(0);
}

#[test]
fn ok_in_test() {
    let text = std::fs::read_to_string("x").ok();
}

//@ file: benches/ok.rs
fn bench(path: &Path) {
    let text = std::fs::read_to_string(path).ok();
}

//@ file: src/cleanup.rs
use std::fs;
use std::fs::File;

fn cleanup(dir: &Path) {
    let _ = fs::create_dir_all(dir); //~ drop-call-result
    let _ = fs::rename(dir, other); //~ drop-call-result
    let _ = fs::copy(dir, other); //~ drop-call-result
    let _ = fs::remove_dir_all(dir); //~ drop-call-result
    let _ = File::open(dir); //~ drop-call-result
    let _ = s.parse::<u8>(); //~ drop-call-result
    let _ = fs::metadata(dir).is_ok();
    let _ = map.get(key);
}

//@ file: src/handles.rs
use std::fs;
use std::io;

fn not_results(f: fs::File, mode: u32) {
    let _ = io::stdin();
    let _ = io::sink();
    let _ = io::empty();
    let _ = std::io::stdout();
    let _r = io::BufReader::new(f);
    let _e = io::Error::other("x");
    let _o = fs::OpenOptions::new();
    let _p = fs::Permissions::from(mode);
    let _ = io::copy(&mut f, &mut io::sink()); //~ drop-call-result
    let _ = io::read_to_string(f); //~ drop-call-result
    let _ = fs::File::open("x"); //~ drop-call-result
}

//@ file: src/in_tests.rs
fn parse(text: &str) -> Result<u8, Failure> { Ok(0) }

#[test]
fn expected_error() {
    match parse("") { Ok(_) => panic!("must fail"), Err(_) => {} }
    let Ok(_) = parse("") else { return };
    if let Err(_) = parse("") { return }
}

fn in_production() {
    match parse("") { Ok(_) => {}, Err(_) => {} } //~ swallowed-error
}
