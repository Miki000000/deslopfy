//@ rules: silenced-dead-code
//@ file: src/lib.rs
pub mod api;
mod internal;

#[allow(dead_code)] //~ silenced-dead-code: suppresses nothing
pub fn exported() {}

#[allow(dead_code)] //~ silenced-dead-code: dead item
fn helper() {}

#[allow(dead_code)] //~ silenced-dead-code: used only by tests
fn tested() {}

#[expect(dead_code, reason = "kept for the next feature")] //~ silenced-dead-code: dead item
struct Spare;

#[allow(dead_code)] //~ silenced-dead-code: dead item
pub(crate) fn crate_wide() {}

struct Holder {
    #[allow(dead_code)] //~ silenced-dead-code: dead item
    unread: u8,
}

#[allow(dead_code)] //~ silenced-dead-code: used in production code
fn used_elsewhere() {}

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

#[cfg_attr(test, allow(dead_code))] //~ silenced-dead-code: put `#[cfg(test)]` on the item itself
fn only_in_tests() {}

#[cfg_attr(debug_assertions, allow(dead_code))] //~ silenced-dead-code: put `#[cfg(debug_assertions)]` on the item itself
fn only_in_debug() {}

#[cfg_attr(all(), allow(dead_code))] //~ silenced-dead-code: put `#[cfg(all ( ))]` on the item itself
fn always() {}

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

//@ file: src/api.rs
#[allow(dead_code)] //~ silenced-dead-code: suppresses nothing
pub fn in_api() {}

//@ file: src/internal.rs
#[allow(dead_code)] //~ silenced-dead-code: dead item
pub fn hidden() {}

//@ file: src/clean.rs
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
