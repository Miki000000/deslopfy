//@ rules: drop-call-result, blocking-in-async
type Res = Result<(), Failure>;

fn load_plain() -> Result<(), Failure> { Ok(()) }
fn load_aliased() -> Res { Ok(()) }

fn alias_under_another_name() {
    let _ = load_plain(); //~ drop-call-result
    let _ = load_aliased();
}

struct Handle;
impl Handle {
    fn send(&self, byte: u8) -> Result<(), Failure> { Ok(()) }
}
fn make_handle() -> Handle { Handle }

fn annotated_receiver(handle: Handle) {
    let _ = handle.send(1); //~ drop-call-result
}

fn inferred_receiver() {
    let handle = make_handle();
    let _ = handle.send(1);
}

struct Disk;
struct Cache;
impl Disk {
    fn persist(&self, key: u8) -> Result<(), Failure> { Ok(()) }
    fn store(&self, key: u8) -> Result<(), Failure> { Ok(()) }
}
impl Cache {
    fn store(&self, key: u8) {}
}

fn methods_by_name(disk: Disk) {
    let _ = disk.persist(1); //~ drop-call-result
    let _ = disk.store(1);
}

fn dependencies() {
    let _ = std::fs::remove_file("a"); //~ drop-call-result
    let _ = fs_extra::remove_items(&["a"]);
}

macro_rules! remove_own {
    ($path:expr) => {
        let _ = std::fs::remove_file($path); //~ drop-call-result
    };
}

fn foreign_macro() {
    other::guard! {
        let _ = std::fs::remove_file("a");
    }
}

#[cfg(feature = "blocking")]
async fn wait_blocking() { std::thread::sleep(DELAY); } //~ blocking-in-async

async fn wait_async() { tokio::time::sleep(DELAY).await; }
