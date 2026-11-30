//@ rules: sleep-in-test
//@ file: src/lib.rs
use std::thread;
use std::time::Duration;

fn production() {
    std::thread::sleep(Duration::from_millis(10));
}

async fn production_async() {
    tokio::time::sleep(Duration::from_millis(10)).await;
}

#[test]
fn waits_with_a_sleep() {
    std::thread::sleep(Duration::from_millis(10)); //~ sleep-in-test
}

#[test]
fn waits_with_an_imported_module() {
    thread::sleep(Duration::from_millis(10)); //~ sleep-in-test
}

#[tokio::test]
async fn waits_with_tokio() {
    tokio::time::sleep(Duration::from_secs(1)).await; //~ sleep-in-test
}

#[cfg(test)]
mod tests {
    use tokio::time::sleep;

    async fn helper() {
        sleep(Duration::from_secs(1)).await; //~ sleep-in-test
    }
}

//@ file: src/clean.rs
#[test]
fn waits_for_the_event() {
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send(1).unwrap();
    assert_eq!(rx.recv().unwrap(), 1, "received");
}
