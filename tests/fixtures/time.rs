//@ rules: duration-unit-mismatch
//@ file: src/timing.rs
use std::time::Duration;

const TIMEOUT_MS: u64 = 500;

struct Config {
    timeout_ms: u64,
    delay_secs: u64,
}

impl Config {
    fn waits(&self, cfg: &Config, d: Duration, wait_us: u64) {
        let a = Duration::from_secs(self.timeout_ms); //~ duration-unit-mismatch
        let b = Duration::from_secs(cfg.timeout_ms); //~ duration-unit-mismatch
        let c = std::time::Duration::from_millis(wait_us); //~ duration-unit-mismatch
        let e = Duration::from_micros(d.as_millis() as u64); //~ duration-unit-mismatch
        let f = Duration::from_millis(d.as_secs()); //~ duration-unit-mismatch
        let g = Duration::from_nanos(self.delay_secs); //~ duration-unit-mismatch
        let elapsed_ms = d.as_secs(); //~ duration-unit-mismatch
        let waited_secs = d.as_millis() as u64; //~ duration-unit-mismatch
        let h = Duration::from_secs(TIMEOUT_MS); //~ duration-unit-mismatch
        let made = Config { timeout_ms: d.as_secs(), delay_secs: 1 }; //~ duration-unit-mismatch
        self.timeout_ms = d.as_secs(); //~ duration-unit-mismatch
    }
}

//@ file: src/clean.rs
use std::time::Duration;

const TIMEOUT_MS: u64 = 500;

fn waits(cfg: &Config, d: Duration, timeout_ms: u64, limit_s: u64, n: u64) {
    let a = Duration::from_millis(timeout_ms);
    let b = Duration::from_secs(cfg.delay_secs);
    let c = Duration::from_secs(timeout_ms / 1000);
    let e = Duration::from_millis(d.as_millis() as u64);
    let f = Duration::from_secs(limit_s);
    let g = Duration::from_secs(n);
    let h = Duration::from_secs(d.as_millis() as u64 * 1000);
    let elapsed_ms = d.as_millis();
    let elapsed_s = d.as_millis() as u64;
    let total = d.as_secs();
    let other = Other::from_secs(timeout_ms);
    let i = Duration::from_millis(TIMEOUT_MS);
    let made = Config { timeout_ms: d.as_millis() as u64, delay_secs: d.as_secs() };
    self.timeout_ms = d.as_millis() as u64;
}
