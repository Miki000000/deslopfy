//@ rules: select-timer-reset, select-cancel-unsafe
//@ file: src/pump.rs
use tokio::io::AsyncReadExt;
use tokio::time;
use tokio::time::{interval, sleep, sleep_until, timeout, Duration};

async fn timers(mut rx: Receiver, mut reader: Reader, mut lines: Lines, deadline: Instant) {
    let (due, hold_ends, settle): (Option<Instant>, Option<Instant>, Settle) = state();
    loop {
        tokio::select! {
            _ = sleep(Duration::from_secs(5)) => {} //~ select-timer-reset
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            _ = tokio::time::sleep(DELAY) => {} //~ select-timer-reset
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            _ = time::sleep(DELAY) => {} //~ select-timer-reset
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            _ = sleep_until(deadline) => {}
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            _ = sleep_until(due.unwrap_or_else(Instant::now)), if due.is_some() => {}
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            _ = sleep_until(settle.due.unwrap_or_else(Instant::now).into()) => {}
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            _ = sleep_until(hold_ends.unwrap_or(Instant::now())) => {}
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            _ = sleep_until(Instant::now() + DELAY) => {} //~ select-timer-reset
            Some(msg) = rx.recv() => handle(msg),
        }
        let moved = Instant::now() + DELAY;
        tokio::select! {
            _ = sleep_until(moved) => {} //~ select-timer-reset
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            _ = sleep_until(next_deadline()) => {} //~ select-timer-reset
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            _ = sleep_until(self.deadline()) => {}
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            done = timeout_at(deadline, rx.recv()) => handle(done),
            Some(line) = lines.next_line() => handle(line),
        }
        tokio::select! {
            done = tokio::time::timeout_at(Instant::now() + DELAY, rx.recv()) => handle(done), //~ select-timer-reset
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            done = timeout(DELAY, rx.recv()) => handle(done), //~ select-timer-reset
            Some(line) = lines.next_line() => handle(line),
        }
        tokio::select! {
            _ = sleep(DELAY), if armed => {} //~ select-timer-reset
            Some(msg) = rx.recv() => handle(msg),
        }
    }
}

async fn timer_in_other_loops(mut rx: Receiver) {
    while running() {
        tokio::select! {
            _ = sleep(DELAY) => {} //~ select-timer-reset
            Some(msg) = rx.recv() => handle(msg),
        }
    }
    for _ in 0..RETRIES {
        tokio::select! {
            _ = sleep(DELAY) => {} //~ select-timer-reset
            Some(msg) = rx.recv() => handle(msg),
        }
    }
}

async fn shutdown_that_keeps_running(mut sock: Socket, mut shutdown: Receiver, mut rx: Receiver) {
    loop {
        tokio::select! {
            r = sock.read_exact(&mut hdr) => handle(r), //~ select-cancel-unsafe
            _ = shutdown.recv() => break,
            Some(msg) = rx.recv() => handle(msg),
        }
    }
}

async fn not_cancel_safe(mut reader: Reader, mut writer: Writer, mut rx: Receiver) {
    loop {
        tokio::select! {
            read = reader.read_exact(&mut buf) => handle(read), //~ select-cancel-unsafe
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            read = reader.read_to_end(&mut out) => handle(read), //~ select-cancel-unsafe
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            read = reader.read_to_string(&mut text) => handle(read), //~ select-cancel-unsafe
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            read = reader.read_line(&mut text) => handle(read), //~ select-cancel-unsafe
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            read = reader.read_until(b'\n', &mut out) => handle(read), //~ select-cancel-unsafe
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            sent = writer.write_all(&data) => handle(sent), //~ select-cancel-unsafe
            Some(msg) = rx.recv() => handle(msg),
        }
        tokio::select! {
            sent = writer.write_all_buf(&mut data) => handle(sent), //~ select-cancel-unsafe
            Some(msg) = rx.recv() => handle(msg),
        }
    }
}

async fn fine(mut rx: Receiver, mut reader: Reader, mut lines: Lines, mut tick: Interval) {
    let timer = sleep(DELAY);
    tokio::pin!(timer);
    let pending = reader.read_exact(&mut buf);
    tokio::pin!(pending);
    loop {
        tokio::select! {
            _ = tick.tick() => {}
            Some(msg) = rx.recv() => handle(msg),
            Some(line) = lines.next_line() => handle(line),
            Some(item) = stream.next() => handle(item),
            n = reader.read(&mut buf) => handle(n),
            _ = &mut timer => {}
            done = &mut pending => handle(done),
        }
    }
}

async fn handler_may_sleep(mut rx: Receiver) {
    loop {
        tokio::select! {
            Some(msg) = rx.recv() => {
                sleep(DELAY).await;
                handle(msg);
            }
            _ = rx.closed() => break,
        }
    }
}

async fn outside_loop(mut rx: Receiver) {
    tokio::select! {
        _ = sleep(DELAY) => {}
        Some(msg) = rx.recv() => handle(msg),
    }
}

async fn task_per_iteration(mut rx: Receiver) {
    loop {
        tokio::spawn(async move {
            tokio::select! {
                _ = sleep(DELAY) => {}
                Some(msg) = rx.recv() => handle(msg),
            }
        });
    }
}

async fn other_sleep(mut rx: Receiver) {
    loop {
        let wait = interval(DELAY);
        tokio::select! {
            _ = std::thread::sleep(DELAY) => {}
            Some(msg) = rx.recv() => handle(msg),
        }
    }
}

//@ file: src/clean.rs
async fn quiet(mut rx: Receiver, mut tick: Interval) {
    loop {
        tokio::select! {
            _ = tick.tick() => {}
            Some(msg) = rx.recv() => handle(msg),
        }
    }
}

async fn shutdown_ends_the_loop(mut sock: Socket, mut shutdown: Receiver) {
    loop {
        tokio::select! {
            r = sock.read_exact(&mut hdr) => handle(r),
            _ = shutdown.recv() => break,
        }
        tokio::select! {
            r = sock.read_line(&mut text) => handle(r),
            _ = shutdown.recv() => return,
        }
        tokio::select! {
            r = sock.write_all(&data) => handle(r),
            _ = shutdown.recv() => { log(); break }
        }
    }
}

async fn timer_with_every_other_arm_leaving(mut sock: Socket, mut shutdown: Receiver) {
    loop {
        tokio::select! {
            r = timeout(DELAY, sock.read(&mut buf)) => handle(r),
            _ = shutdown.recv() => break,
        }
    }
}

async fn timer_with_one_other_arm_staying(mut rx: Receiver, mut shutdown: Receiver) {
    loop {
        tokio::select! {
            r = timeout(DELAY, rx.recv()) => handle(r), //~ select-timer-reset
            Some(msg) = rx.recv() => handle(msg),
            _ = shutdown.recv() => break,
        }
    }
}

async fn timer_with_notification_arms(handle: Handle, token: Token) {
    loop {
        tokio::select! {
            () = sleep(POLL) => {}
            () = handle.sync_requested() => {}
            _ = token.cancelled() => {}
            _ = interrupt() => {}
        }
    }
}

async fn timer_with_stream_beside_notification(mut rx: Receiver, handle: Handle) {
    loop {
        tokio::select! {
            () = sleep(POLL) => {} //~ select-timer-reset
            Some(msg) = rx.recv() => handle_msg(msg),
            () = handle.sync_requested() => {}
        }
    }
}

async fn deadline_from_crate_method(state: State, mut rx: Receiver) {
    loop {
        let stored_until = state.stored_until();
        let restart_at = state.restart_at();
        tokio::select! {
            () = sleep_until(stored_until.unwrap_or_else(Instant::now)), if stored_until.is_some() => {}
            () = sleep_until(restart_at.unwrap_or_else(Instant::now)), if restart_at.is_some() => {} //~ select-timer-reset
            Some(msg) = rx.recv() => handle(msg),
        }
    }
}

//@ file: src/clock.rs
fn next_deadline() -> Instant {
    Instant::now() + DELAY
}

struct Pump {
    until: Instant,
}

impl Pump {
    fn deadline(&self) -> Instant {
        self.until
    }
}

impl State {
    fn stored_until(&self) -> Option<Instant> {
        let ends = self.left? + HOLD;
        (self.shown != self.picked && ends > Instant::now()).then_some(ends)
    }

    fn restart_at(&self) -> Option<Instant> {
        self.left.map(|_| Instant::now() + HOLD)
    }
}
