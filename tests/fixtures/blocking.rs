//@ rules: blocking-in-async, blocking-fs-probe, blocking-transitive, unanalyzable-macro
//@ file: src/store.rs
pub fn load() -> String {
    std::fs::read_to_string("x").unwrap_or_default()
}

pub fn pure() {}

pub fn outer() {
    middle();
}

fn middle() {
    self::inner();
}

fn inner() {
    std::fs::read(p);
}

pub fn ping() {
    pong();
}

fn pong() {
    ping();
}

pub fn ring() {
    ring_back();
}

fn ring_back() {
    ring();
    leaf();
}

fn leaf() {
    std::fs::read(p);
}

//@ file: src/app.rs
use std::fs;
use std::fs::File;
use std::process::Command;

use crate::store;

async fn direct() {
    std::thread::sleep(d); //~ blocking-in-async
    fs::read(p); //~ blocking-in-async
    File::open(p); //~ blocking-in-async
    Command::new("x").output(); //~ blocking-in-async
    let x = rx.recv()?; //~ blocking-in-async
    if let Ok(message) = rx.recv() {} //~ blocking-in-async
    rx.recv_timeout(d); //~ blocking-in-async
    futures::executor::block_on(x); //~ blocking-in-async
    std::io::stdin().read_line(&mut line); //~ blocking-in-async
    let all: Vec<_> = paths.iter().map(|path| std::fs::read(path)).collect(); //~ blocking-in-async
    std::thread::spawn(work).join(); //~ blocking-in-async
    std::net::TcpListener::bind(addr)?.accept(); //~ blocking-in-async
    std::net::UdpSocket::bind(addr)?.recv_from(&mut buf); //~ blocking-in-async
    std::sync::Condvar::wait(&cond, guard); //~ blocking-in-async
    std::sync::Barrier::new(3).wait(); //~ blocking-in-async
}

async fn chained_report_lands_on_the_method() {
    Command::new("x")
        .arg("y")
        .output(); //~ blocking-in-async
}

async fn spared() {
    rx.recv().await;
    tokio::time::timeout(d, rx.recv()).await;
    let fut = rx.recv();
    fut.await;
    spawn_blocking(|| std::fs::read(p));
    tokio::task::block_in_place(|| std::fs::read(p));
    actix_web::web::block(move || std::fs::read(p)).await;
    smol::unblock(|| std::fs::read(p)).await;
    blocking::unblock(|| std::fs::read(p)).await;
    std::thread::Builder::new().spawn(move || std::fs::read(p));
    Command::new("x").spawn();
    tokio::time::sleep(d).await;
    let handle = std::io::stdin();
    p.try_exists().await;
    tokio::fs::try_exists(p).await;
    fn helper() {
        std::fs::read(p);
    }
}

fn sync_code_may_block() {
    std::thread::sleep(d);
    if p.is_dir() {}
}

async fn inner_use_shadows_outer() {
    use tokio::process::Command;
    Command::new("x").output().await;
}

mod inner {
    async fn parent_imports_are_not_inherited() {
        fs::read(p);
    }
}

async fn probes() {
    if p.is_dir() {} //~ blocking-fs-probe
    path.metadata(); //~ blocking-fs-probe
}

async fn probes_of_values_that_are_not_paths(request: Request, meta: Metadata, kind: std::fs::FileType) {
    request.metadata();
    let headers = request.metadata();
    meta.is_dir();
    kind.is_file();
    let info: Metadata = load();
    info.is_symlink();
}

async fn probes_with_arguments_are_other_methods(desc: Desc, cfg: Cfg) {
    desc.exists(&cfg);
    desc.is_file(1);
    cfg.exists(); //~ blocking-fs-probe
}

async fn metadata_bound_by_a_pattern(path: PathBuf) {
    match tokio::fs::metadata(&path).await {
        Err(err) => {}
        Ok(meta) if meta.is_file() => {}
        Ok(_) => {}
    }
    if let Ok(found) = tokio::fs::symlink_metadata(&path) {
        found.is_symlink();
    }
    let kept = tokio::fs::metadata(&path).await.unwrap();
    kept.is_dir();
    match load() {
        Ok(other) if other.is_file() => {} //~ blocking-fs-probe
        _ => {}
    }
}

async fn metadata_of_paths(dir_entry: Entry, base: &Path, owned: PathBuf) {
    dir_entry.metadata(); //~ blocking-fs-probe
    base.metadata(); //~ blocking-fs-probe
    owned.metadata(); //~ blocking-fs-probe
    Path::new("x").metadata(); //~ blocking-fs-probe
    let built = base.join("a");
    built.metadata(); //~ blocking-fs-probe
    self.config_file.metadata(); //~ blocking-fs-probe
}

async fn macros() {
    tokio::select! {
        biased;
        Some(message) = rx.recv() => {}
        _ = tokio::time::sleep(d) => { std::thread::sleep(d); } //~ blocking-in-async
        _ = tick(), if std::fs::exists(p) => {} //~ blocking-in-async
        else => break,
    }
    tokio::select! {
        _ = tick() => idle(),
        else => std::thread::sleep(d), //~ blocking-in-async
    }
    tokio::select! {
        biased;
        _ = tick() => { spawn_blocking(|| std::fs::read(p)); }
    }
    tokio::task::spawn(work).await;
    join!(async { fs::read(p) }); //~ blocking-in-async
    assert!(std::fs::read(p).is_ok()); //~ blocking-in-async
    json!({ "a": 1 });
    tokio::select! { _ = tick() => HashMap::<K, V>::new() } //~ unanalyzable-macro
}

async fn macro_paths_use_the_callers_scope() {
    use tokio::fs;
    assert!(fs::read(p).await.is_ok());
}

fn async_block_inside_a_sync_macro() {
    vec![async { std::fs::read(p) }]; //~ blocking-in-async
}

struct App;

impl App {
    fn read_all(&self) {
        std::fs::read(p);
    }

    async fn run(&self) {
        store::load(); //~ blocking-transitive
        crate::store::pure();
        self.read_all(); //~ blocking-transitive
        store::outer(); //~ blocking-transitive
        store::ping();
        store::ring(); //~ blocking-transitive
    }
}
