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

//@ file: src/paused.rs
use std::time::Duration;
use tokio::time::{self, sleep};

#[tokio::test(start_paused = true)]
async fn paused_by_attribute() {
    sleep(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn paused_by_call() {
    time::pause();
    sleep(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn pause_comes_too_late() {
    sleep(Duration::from_secs(1)).await; //~ sleep-in-test
    time::pause();
}

//@ file: src/simulated.rs
use std::time::Duration;
use tokio::time::sleep;

#[tokio::test]
async fn slow_handler() {
    let handler = service_fn(|_req| async {
        sleep(Duration::from_secs(1)).await;
    });
    tokio::spawn(async move {
        sleep(Duration::from_secs(1)).await;
    });
    std::thread::spawn(|| std::thread::sleep(Duration::from_secs(1)));
    drop(handler);
}

#[tokio::test]
async fn sleep_in_plain_closure() {
    let wait = || async {
        sleep(Duration::from_secs(1)).await; //~ sleep-in-test
    };
    drop(wait);
}

//@ file: src/polling.rs
use std::time::{Duration, Instant};
use tokio::time::sleep;

#[tokio::test]
async fn polls_until_ready() {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready() {
        sleep(Duration::from_millis(50)).await;
    }
    loop {
        if ready() {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    loop {
        sleep(Duration::from_millis(50)).await;
        if Instant::now() > deadline {
            panic!("timed out");
        }
    }
}

#[tokio::test]
async fn loop_without_exit() {
    for _ in 0..3 {
        sleep(Duration::from_millis(50)).await; //~ sleep-in-test
    }
    assert!(ready(), "ready");
}

//@ file: src/methods.rs
use std::time::Duration;
use tokio::time::sleep;

#[tokio::test]
async fn slow_tasks_on_methods() {
    let mut set = JoinSet::new();
    set.spawn(async {
        sleep(Duration::from_secs(1)).await;
    });
    runtime.spawn_blocking(|| std::thread::sleep(Duration::from_secs(1)));
}

#[tokio::test]
async fn other_method_still_reported() {
    set.push(async {
        sleep(Duration::from_secs(1)).await; //~ sleep-in-test
    });
}

//@ file: src/doubles.rs
use std::time::Duration;

#[cfg(test)]
mod fakes {
    struct FakeChild;

    impl FakeChild {
        fn settle_child(&self) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn free_nap() {
        std::thread::sleep(Duration::from_millis(50)); //~ sleep-in-test
    }
}

//@ file: src/explained.rs
use std::time::Duration;

#[test]
fn reason_above() {
    // the filesystem clock has a one second resolution
    std::thread::sleep(Duration::from_secs(1));
}

#[test]
fn reason_trailing() {
    std::thread::sleep(Duration::from_secs(1)); // coarse filesystem clock
}

#[test]
fn no_reason() {
    std::thread::sleep(Duration::from_secs(1)); //~ sleep-in-test
}

#[test]
fn comment_not_adjacent() {
    // coarse filesystem clock

    std::thread::sleep(Duration::from_secs(1)); //~ sleep-in-test
}

#[test]
fn comment_of_the_previous_line() {
    let ready = true; // set up
    std::thread::sleep(Duration::from_secs(1)); //~ sleep-in-test
}
