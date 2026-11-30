//@ rules: short-ident, bool-literal-arg, magic-number
//@ config: options.magic-number.exempt-callees = ["Constraint", "mode"]
//@ file: src/queue.rs
use ratatui::layout::Constraint::{Fill, Length};

const SIZE: u32 = 544;

enum Kind {
    First = 7,
}

struct App;

impl App {
    fn cycle_kind(&mut self, forward: bool) {}
    fn line_number(&mut self, yes: bool) -> &mut Self { self }
    fn invert_match(&mut self, yes: bool) -> &mut Self { self }
    fn set_wrap(&mut self, wrap: bool) {}
    fn with_color(self, color: bool) -> Self { self }
    fn case_insensitive(&mut self, insensitive: bool) {}
    fn reverse(&mut self, all: bool) {}
    fn move_cursor(&mut self, by: usize, wrap: bool) {}

    fn run(&mut self, file: File) {
        self.cycle_kind(true); //~ bool-literal-arg: `forward`
        self.line_number(true);
        self.invert_match(false);
        self.set_wrap(true);
        self.with_color(true);
        self.case_insensitive(true);
        self.reverse(true); //~ bool-literal-arg: hides what it means
        self.move_cursor(1, true); //~ bool-literal-arg
        step(rows, false); //~ bool-literal-arg
        file.read(true);
        std::fs::OpenOptions::new().create(true);
        ratatui::step(rows, false);
        let flag = std::convert::identity(true);
        mixed(1, false, true); //~ bool-literal-arg: hide what they mean
        mixed(1, /* wanter = */ false, /*loud:*/ true);
        flags.insert(1, true);
        self.insert(1, true); //~ bool-literal-arg
        let mut other = Vec::new();
        other.insert(1, true);
        self.insert(1, /* hit = */ true);
    }

    fn insert(&mut self, key: u32, hit: bool) {}
}

struct Bag;

impl Bag {
    fn insert(&mut self, key: u32, hit: bool) {}
}

fn mixed(count: u32, wanter: bool, loud: bool) {}

fn typed(bag: &mut Bag) {
    bag.insert(1, true); //~ bool-literal-arg
}

fn step(rows: usize, down: bool) {}

fn idents(p: &Path) { //~ short-ident
    let t = now(); //~ short-ident
    for c in text.chars() {} //~ short-ident
    if let Some(v) = item {} //~ short-ident
    match item { Some(w) => {} None => {} } //~ short-ident
    items.iter().map(|e| { let key = e.key(); key }); //~ short-ident
    for i in 0..len {}
    items.iter().map(|e| e.kind());
    items.iter().map(|e| { e.kind() });
    let track = now();
}

fn coords(x: u16, y: u16) {}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { Ok(()) }
}

impl Name {
    fn inherent(&self, f: &mut Out) {} //~ short-ident
}

fn numbers() {
    let millis = secs * 1000; //~ magic-number
    let ratio = 0.5; //~ magic-number
    let ok = [0, 1, 2, -1];
    open().mode(0o600);
    let grid: [u8; 64] = [0; 64];
    let clock = format!("{}:{:02}", secs / 3600, secs / 60 % 60); //~ magic-number
    assert!(volume <= 100, "volume {volume}"); //~ magic-number
}

fn layout(area: Rect) {
    let rows = Layout::vertical([Constraint::Length(3), Constraint::Min(8), Constraint::Percentage(40)]);
    let cols = Layout::horizontal([Length(24), Fill(1)]).spacing(3); //~ magic-number
}

#[cfg(test)]
mod tests {
    fn answer() {
        let answer = 42;
    }
}

#[tokio::test]
async fn async_test() {
    let answer = 42;
}

#[test]
#[ignore]
fn ignored_test() {
    let answer = 42;
}

#[cfg(all(test, unix))]
mod unix_tests {
    fn answer() {
        let answer = 42;
    }
}

#[cfg(not(test))]
fn production() {
    let answer = 42; //~ magic-number
}

//@ file: src/clean.rs
const LIMIT: u32 = 80;

fn thresholds(limit: u32) -> u32 {
    limit.min(LIMIT)
}

//@ file: src/magic_named.rs
use gauge::Size;

enum Kind {
    Wide,
    Narrow,
}

struct Oid(u32);

fn reasons(base: u32) -> u32 {
    let reasoned = base * 10; // many rows may be deleted at once
    let bare = base * 11; //~ magic-number
    reasoned + bare
}

fn table(kind: Kind, code: u32) -> Oid {
    match kind {
        Kind::Wide => Oid(1016),
        Kind::Narrow => Oid(1017),
    }
}

fn computed(kind: Kind, code: u32) -> u32 {
    match kind {
        Kind::Wide => 1016,
        Kind::Narrow => code * 33, //~ magic-number
    }
}

fn fallback(code: u32) -> u32 {
    match code {
        7 => 700, //~ magic-number
        other => 701, //~ magic-number
    }
}

fn percent() {
    let whole = Size::Percentage(100);
    let other = Size::Ratio(100, 3); //~ magic-number, magic-number
}
