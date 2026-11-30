//@ rules: deferral-phrase, narrative-comment, blanket-expect, version-suffix-ident, const-named-after-value, unused-underscore-param
//@ file: src/app.rs
#[cfg(not(any(test, unix)))]
fn production_only() {
    // a mock of the player //~ deferral-phrase
}

fn strings() {
    let a = "do this for now";
    let b = "not yet implemented"; //~ deferral-phrase
    let c = "in a real implementation this would retry"; //~ deferral-phrase
    let d = "kept simple for simplicity";
    let e = "stub";
    let f = "temporary fix";
    let g = "a dummy placeholder";
    let h = "known for nowhere";
}

fn comments() {
    // a stub until the api lands //~ deferral-phrase
    run();
    // placeholder //~ deferral-phrase
    run();
    // dummy data //~ deferral-phrase
    run();
    // a temporary workaround, since upstream is slow //~ deferral-phrase
    run();
    // for now we skip it, because it is rare //~ deferral-phrase
    run();
    // not yet implemented, since mpv lacks it //~ deferral-phrase
    run();
    // a mock of the player //~ deferral-phrase
    run();
    // temporary files live in /tmp, since cache is read only
    run();
    // stubborn retries are capped, because mpv hangs
    run();
    // … and drop the dummy guard later
    run();
    // replace the {name} placeholder with the value
    run();
    // one placeholder per column
    run();
    // stub resolver for DNS
    run();
    // in production you would retry here //~ deferral-phrase
    run();
    // in a real application this is configurable //~ deferral-phrase
    run();
    // for demonstration purposes only //~ deferral-phrase
    run();
    // omitted for brevity //~ deferral-phrase
    run();
    // rest of the code goes here //~ deferral-phrase
    run();
    // your code here //~ deferral-phrase
    run();
    // implementation goes here //~ deferral-phrase
    run();
    // the rest of the codec state
    run();
    let in_a_string = "omitted for brevity";
}

#[cfg(test)]
mod tests {
    // a mock of the player
    fn mocked() {}
    // a stub for the clock //~ deferral-phrase
    fn stubbed() {}
}

fn narrative() {
    // now uses the cache, since reads were slow //~ narrative-comment
    run();
    // previously this blocked, because of the lock //~ narrative-comment
    run();
    // no longer needed, since mpv reports it //~ narrative-comment
    run();
    // changed to a vec, because order matters //~ narrative-comment
    run();
    // as requested in review, the list is sorted //~ narrative-comment
    run();
    // fixed: off by one, because slices are half open //~ narrative-comment
    run();
    // the cache is used since reads are slow
    run();
    // If there was a value previously associated with the key, it is returned
    run();
    // it previously held the lock, so readers waited //~ narrative-comment
    run();
    // Added this to fix the bug //~ narrative-comment
    run();
    // Changed from i32 to i64 //~ narrative-comment
    run();
    // Updated to use the new API //~ narrative-comment
    run();
    // Fixed the bug where the queue skipped a track //~ narrative-comment
    run();
    // Refactored into two passes //~ narrative-comment
    run();
    // Moved from player.rs so the queue owns it //~ narrative-comment
    run();
    // a guard here, to fix the bug in the parser //~ narrative-comment
    run();
    // added entries go to the end, since order matters
    run();
    // the position is updated to the cursor on every move, so drags follow it
    run();
    // fixed size, since the terminal is 80 columns
    run();
    // items moved to the front render last, so they stay on top
    run();
    // the socket is no longer readable
    run();
    // reuse the buffer we previously allocated
    run();
    // notify when the status changed to Done
    run();
    // the field is length-prefixed: u32, then the bytes
    run();
    // as requested by the client, the list is sorted //~ narrative-comment
    // bind the key as requested
    // added the sort as requested //~ narrative-comment
    // Previously, attempting to bind a value would panic if it was out of range.
    // Previously, the parser kept the old name. //~ narrative-comment
    run();
}

/// for now this retries //~ deferral-phrase
fn doc_deferral() {}
/// Not yet implemented. //~ deferral-phrase
fn doc_unfinished() {}
/// Parses the frame. This is not yet implemented for arrays. //~ deferral-phrase
fn doc_unfinished_sentence() {}
/// Commands the server knows but are not yet implemented by this client.
fn doc_domain() {}
/// Commands the server knows but that are
/// not yet implemented by this client.
fn doc_domain_wrapped() {}
/// now uses the cache //~ narrative-comment
fn doc_narrative() {}
/// A stub of the clock; previously a placeholder, it no longer is, and was changed to a vec.
/// Kept simple for simplicity, with a dummy mock inside.
fn doc_loose_words() {}

mod docs {
    //! as requested in review, this module is temporary //~ narrative-comment
}

fn names() {
    let speed = 1;
    let speed_v2 = 1; //~ version-suffix-ident
    let speed_old = 1; //~ version-suffix-ident
    let speed_fixed = 1; //~ version-suffix-ident
    let speed_improved = 1; //~ version-suffix-ident
    let speed_enhanced = 1; //~ version-suffix-ident
    let speed_backup = 1; //~ version-suffix-ident
    let speed_updated = 1; //~ version-suffix-ident
    let speed_refactored = 1; //~ version-suffix-ident
    let speed_new = 1;
    let speed_final = 1;
    let speed_copy = 1;
    let speed_v = 1;
    let solved = 1;
    call_old(speed_v2);
}

fn last() {}

fn lone_suffixes() {
    let api_v2 = 1;
    let create_backup = 1;
    let is_fixed = 1;
    let last_updated = 1;
}

struct Dates;

impl Dates {
    fn first(&self) {}
    fn last_updated(&self) {}

    fn date_updated(&self) {}

    fn create_backup(&self) {}

    fn restore_backup(&self) {}
}

fn parse() {}

fn parse_old() {} //~ version-suffix-ident

fn parse_v2() {} //~ version-suffix-ident

fn render() {}

mod other {
    fn render_v3() {}
}

struct Panel_v2 { //~ version-suffix-ident
    width: u16,
    width_old: u16, //~ version-suffix-ident
    name: u16,
    name_backup: u16, //~ version-suffix-ident
}

struct Panel {}

struct Wrapper_old {} //~ version-suffix-ident

struct Wrapper {}

enum Mode { Fast_v1, Fast, Slow } //~ version-suffix-ident

enum Gear { Low, Low_v1 } //~ version-suffix-ident

const LIMIT: u32 = 9;
const LIMIT_V2: u32 = 9; //~ version-suffix-ident
const SIZE_OLD: u32 = 9;

struct Cache;
struct Cache_old; //~ version-suffix-ident

impl Display for Panel {
    fn fmt_old(&self) {}

    fn fmt(&self) {}
}

impl Cache {
    fn load(&self) {}
}

impl Cache {
    fn load_v2(&self) {} //~ version-suffix-ident
}

const TWO_HUNDRED: u32 = 200; //~ const-named-after-value
const PADDING_3: u16 = 3; //~ const-named-after-value
const N_200: u32 = 200; //~ const-named-after-value
const ONE_THOUSAND_TWENTY_FOUR: u32 = 1024; //~ const-named-after-value
const ZERO: u32 = 0; //~ const-named-after-value
const SEEK_STEP: u32 = 5;
const PADDING: u16 = 3;
const POLL_MS_200: u32 = 250;
const TIMEOUT: u32 = 200;
const TWO_PASSES: u32 = 3;

fn params(_unused: u8, used: u8) {} //~ unused-underscore-param

struct Widget;

impl Widget {
    fn draw(&self, _area: u8) {} //~ unused-underscore-param
    fn on_key(&self, _key: u8) {}
    fn named_twice(_a: u8) {}
}

impl Other {
    fn named_twice(_b: u8) {}
}

fn assert_send<F: Send>(_f: F) {}
fn assert_ref<F: Send>(_f: &F) {}
fn not_generic<F: Send>(_f: u8, other: F) {} //~ unused-underscore-param
fn missing_rt<T>(_unused: T) -> ! { loop {} }

/// Installation using the legacy v1 manifest format.
fn update_v1() {}
fn update() {}

fn registered(_event: u8) {}

fn registers() {
    handlers.push(registered);
    call_later(Self::on_key);
}

fn called_only(_event: u8) {} //~ unused-underscore-param

fn caller() {
    called_only(1);
}

impl Trait for Widget {
    fn required(&self, _ignored: u8) {}
}

trait Contract {
    fn hook(&self, _ignored: u8) {}
}

extern "C" fn exported(_arg: u8) {}

#[no_mangle]
fn symbol(_arg: u8) {}

#[get("/")]
fn route(_ctx: u8) {}

fn cfg_gated(_flag: u8) {
    #[cfg(unix)]
    use_it(_flag);
}

fn closure_params() {
    let f = |_x: u8| 1;
}

#[allow(clippy::all)] //~ blanket-expect
fn grouped() {}

#[expect(clippy::pedantic, reason = "legacy")] //~ blanket-expect
fn pedantic() {}

#[allow(warnings)] //~ blanket-expect
fn warned() {}

#[expect(unused, reason = "scaffold")] //~ blanket-expect
fn unusing() {}

#[allow(clippy::nursery, clippy::too_many_lines)] //~ blanket-expect
fn several() {}

#[cfg(test)]
#[allow(clippy::all)] //~ blanket-expect
mod tests {}

#[expect(clippy::too_many_lines, reason = "one match over every key")]
fn long() {}

#[expect(dead_code, reason = "used by the test crate")]
fn single() {}

//@ file: src/inner.rs
#![allow(dead_code)] //~ blanket-expect
#![expect(missing_docs, reason = "binary crate")] //~ blanket-expect

mod ui {
    #![allow(clippy::too_many_lines)] //~ blanket-expect
}

//@ file: src/allow_comments.rs
fn allowed() {
    // lint-allow(swallowed-error): the socket is already closed, so nobody is left to tell
    let phrase = "x";
    // lint-allow(swallowed-error): this is only a placeholder until the real one lands //~ deferral-phrase
    let other = "y";
}

//@ file: src/clean.rs
#[expect(clippy::too_many_lines, reason = "one match over every key")]
fn precise() {
    // the cache is used since reads are slow
    let speed = 1;
}

const SEEK_STEP: u32 = 5;

fn tidy(used: u8) {}

//@ file: src/lib.rs
#![allow(clippy::too_many_lines)] //~ blanket-expect: [lints]

//@ file: src/explained.rs
// needed for divan
#![allow(dead_code)]

#![allow(
    // a link to the clippy issue
    clippy::first,
    clippy::second, // trailing reason
)]

#![allow( //~ blanket-expect: clippy::bare
    // a link to the clippy issue
    clippy::explained,
    clippy::bare,
)]

// the sandbox forbids the other form
#[allow(clippy::all)]
fn explained_group() {}

#[allow(clippy::all)] // upstream lint is wrong here
fn trailing_group() {}

//@ file: src/families.rs
fn connect() {}
fn connect_v6() {}
fn listen_v4() {}
fn listen() {}

#[test]
fn previously_in_a_test() {
    // Previously, ripgrep compiled this pattern wrongly.
    run();
}
