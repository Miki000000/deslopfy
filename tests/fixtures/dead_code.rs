//@ rules: silenced-dead-code, lint-allow
//@ file: src/lib.rs
pub mod api;
mod internal;
mod underscored;

#[allow(dead_code)] //~ silenced-dead-code: suppresses nothing
pub fn exported() {}

#[allow(dead_code)] //~ silenced-dead-code: dead item
fn helper() {}

#[allow(dead_code)] //~ silenced-dead-code: used only by tests
fn tested() {}

#[expect(dead_code, reason = "kept for the next feature")]
struct Spare;

#[allow(dead_code)] //~ silenced-dead-code: dead item
pub(crate) fn crate_wide() {}

struct Holder {
    #[allow(dead_code)] //~ silenced-dead-code: field `unread` is never read
    unread: u8,
    #[allow(dead_code)] //~ silenced-dead-code: if field `kept` is read it suppresses nothing
    kept: u8,
}

impl Holder {
    fn new(config: &Config) -> Self {
        Self {
            unread: config.value(),
            kept: config.other(),
        }
    }

    fn show(&self) -> u8 {
        self.kept
    }
}

struct Payment {
    #[allow(dead_code)] //~ silenced-dead-code: field `api_key` is never read
    api_key: Secret,
}

impl Payment {
    fn new(config: &Config) -> Self {
        let mut made = Self {
            api_key: config.secret_key().clone(),
        };
        made.api_key = config.secret_key().clone();
        made
    }
}

#[allow(dead_code)] //~ silenced-dead-code: used in production code
fn used_elsewhere() {}

enum Msg {
    #[allow(dead_code)] //~ silenced-dead-code: variant `ReplaceCoord` is never constructed
    ReplaceCoord(u8),
    #[allow(dead_code)] //~ silenced-dead-code: suppresses nothing
    Built(u8),
    #[allow(dead_code)] //~ silenced-dead-code: variant `Never` is never constructed
    Never,
}

fn handle(message: Msg) {
    match message {
        Msg::ReplaceCoord(coord) => use_it(coord),
        Msg::Built(value) => use_it(value),
        Msg::Never => {}
    }
}

fn make() -> Msg {
    Msg::Built(1)
}

#[allow(dead_code)] //~ silenced-dead-code: suppresses nothing
enum Shape {
    Round,
    Flat,
}

impl Shape {
    fn pick() -> Self {
        Self::Round
    }
}

fn flat() -> Shape {
    Shape::Flat
}

#[allow(dead_code)]
enum Close {
    Statement(u8),
    Portal(u8),
}

fn close_name(close: &Close) -> u8 {
    match close {
        Close::Statement(id) => *id,
        Close::Portal(id) => *id,
    }
}

enum Other {
    Portal(u8),
}

fn open() -> Other {
    Other::Portal(1)
}

struct Runner;

impl Runner {
    #[allow(dead_code)] //~ silenced-dead-code: if it is dead rustc will say so
    fn push(&mut self) {}

    #[allow(dead_code)] //~ silenced-dead-code: if it is dead rustc will say so
    fn helper_method(&self) {}

    #[allow(dead_code)] //~ silenced-dead-code: dead item
    fn never_called(&self) {}

    fn caller(&self) {
        self.helper_method();
    }
}

fn uses_std_push(mut list: Vec<u8>) {
    list.push(1);
}

impl System for Runner {
    fn run(&mut self) {
        if ready {
            direction = utils::used_elsewhere();
        }
    }
}

#[allow(unused_imports)] //~ silenced-dead-code: macros of this `#[macro_use]` crate
#[macro_use]
extern crate log;

fn logs() {
    warn!("careful");
}

fn statements() {
    #[allow(unused_variables)] //~ silenced-dead-code: hides something unused
    let ignored = 1;
}

#[allow(unused_imports)] //~ silenced-dead-code: hides something unused
use std::fmt::Debug;

#[cfg_attr(test, allow(dead_code))] //~ silenced-dead-code: put `#[cfg(not(test))]` on it
fn only_in_tests() {}

#[cfg_attr(debug_assertions, allow(dead_code))] //~ silenced-dead-code: put `#[cfg(not(debug_assertions))]` on it
fn only_in_debug() {}

#[cfg_attr(all(), allow(dead_code))] //~ silenced-dead-code: dead item
fn always() {}

#[cfg_attr(not(test), allow(dead_code))] //~ silenced-dead-code: put `#[cfg(test)]` on it
fn test_helper() {}

#[cfg_attr(windows, allow(dead_code))] //~ silenced-dead-code: dead item
fn windows_only_nobody_calls() {}

fn _unused() {} //~ silenced-dead-code: `_` prefix only to silence

struct _Marker; //~ silenced-dead-code: wire it up or delete it

const _LIMIT: u8 = 1; //~ silenced-dead-code: `_` prefix

fn _tested() {} //~ silenced-dead-code: only tests use it

#[cfg(test)]
mod tests {
    fn uses() {
        tested();
        _tested();
    }

    #[allow(dead_code)]
    fn helper_in_tests() {}
}

extern "C" {
    fn _c_symbol();
}

#[used]
static _KEEP: u8 = 1;

#[doc(hidden)]
pub fn __private_api() {}

pub fn _public_underscore() {}

#[allow(dead_code)]
struct Closer {
    first: u8,
}

#[allow(dead_code)]
enum Phase {
    Portal,
    Statement,
}

#[allow(dead_code)] //~ silenced-dead-code: suppresses nothing
enum Step {
    Open,
    Shut,
}

#[allow(dead_code)] //~ silenced-dead-code: suppresses nothing
struct Counter {
    ticks: u8,
}

fn closers(phase: Phase) -> Step {
    let _ = Closer::new();
    let _ = Counter { ticks: 0 }.ticks;
    let _ = Phase::Statement;
    match phase {
        Phase::Portal => Step::Open,
        Phase::Statement => Step::Shut,
    }
}

impl Closer {
    fn new() -> Self {
        Self { first: 1 }
    }
}

#[allow(dead_code, reason = "only some platforms call it")]
fn reasoned() {}

// kept for the plugin API
#[allow(dead_code)]
fn commented() {}

#[allow(dead_code)] // platform dependent
fn trailing() {}

#[cfg(feature = "extra")]
mod gated {
    #[allow(dead_code)]
    fn inside_gate() {}
}

#[allow(dead_code)]
fn used_on_unix_only() {}

#[cfg(unix)]
fn unix_caller() {
    used_on_unix_only();
}

//@ file: src/api.rs
#[allow(dead_code)] //~ silenced-dead-code: suppresses nothing
pub fn in_api() {}

//@ file: src/underscored.rs
/// Documented and silenced.
#[inline]
fn _documented() {} //~ silenced-dead-code: `_` prefix only to silence

// lint-allow(silenced-dead-code): kept for a planned plugin hook
/// Documented, with an allow above the doc.
fn _allowed() {}

//@ file: src/internal.rs
#[allow(dead_code)] //~ silenced-dead-code: dead item
pub fn hidden() {}

//@ file: src/twins.rs
#[allow(dead_code)] //~ silenced-dead-code: if it is dead rustc will say so
fn twin_helper() {}

mod other {
    fn twin_helper() {}

    pub fn go() {
        twin_helper();
    }
}

//@ file: src/clean.rs
#[allow(unused_must_use)]
fn ignores_must_use() {}

#[allow(unused_parens)]
fn parens() {}

#[allow(dead_code)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
}
#[allow(unused)]
fn blanket_is_another_rules_job() {}

#[allow(clippy::too_many_lines)]
fn long() {}

#[no_mangle]
#[allow(dead_code)]
pub extern "C" fn exported_symbol() {}

#[repr(C)]
struct Layout {
    #[allow(dead_code)]
    padding: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    #[allow(dead_code)]
    ignored: u8,
}

#[allow(dead_code)]
const _: () = ();

#[cfg_attr(feature = "extra", allow(dead_code))]
fn used_with_the_feature() {}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn used_on_linux() {}

fn caller() {
    used_with_the_feature();
    used_on_linux();
}

const _: () = ();

fn used_underscore() {}
