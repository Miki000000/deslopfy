//@ rules: duplicate-fn-body
//@ file: src/lib.rs
mod other;

fn total_for(items: &[u32], label: &str) -> u32 {
    let mut total = 0;
    for item in items {
        if *item > 10 {
            total += item * 2;
        } else {
            total += 1;
        }
    }
    if label.is_empty() { total } else { total + label.len() as u32 }
}

fn sum_of(values: &[u32], name: &str) -> u32 { //~ duplicate-fn-body: `total_for` at src/lib.rs:3
    let mut acc = 0;
    for value in values {
        if *value > 10 {
            acc += value * 2;
        } else {
            acc += 1;
        }
    }
    if name.is_empty() { acc } else { acc + name.len() as u32 }
}

fn different_literal(values: &[u32], name: &str) -> u32 {
    let mut acc = 0;
    for value in values {
        if *value > 99 {
            acc += value * 2;
        } else {
            acc += 1;
        }
    }
    if name.is_empty() { acc } else { acc + name.len() as u32 }
}

fn different_method(values: &[u32], name: &str) -> u32 {
    let mut acc = 0;
    for value in values {
        if *value > 10 {
            acc += value * 2;
        } else {
            acc += 1;
        }
    }
    if name.is_empty() { acc } else { acc + name.chars().count() as u32 }
}

fn short_a(a: u32) -> u32 { a + 1 }
fn short_b(b: u32) -> u32 { b + 1 }

#[test]
fn test_copy_one() {
    let mut acc = 0;
    for value in [1, 2, 3] {
        if value > 10 { acc += value * 2; } else { acc += 1; }
    }
    assert_eq!(acc, 3, "sum");
}

#[test]
fn test_copy_two() {
    let mut sum = 0;
    for item in [1, 2, 3] {
        if item > 10 { sum += item * 2; } else { sum += 1; }
    }
    assert_eq!(sum, 3, "sum");
}

struct Left;
struct Right;

impl Render for Left {
    fn render(&self, rows: &[u32]) -> String {
        let mut out = String::new();
        for row in rows {
            if *row > 3 {
                out.push_str(&row.to_string());
                out.push(',');
            } else {
                out.push('-');
            }
        }
        out.trim_end_matches(',').to_owned()
    }
}

impl Render for Right {
    fn render(&self, cells: &[u32]) -> String { //~ duplicate-fn-body: same body in two impls
        let mut text = String::new();
        for cell in cells {
            if *cell > 3 {
                text.push_str(&cell.to_string());
                text.push(',');
            } else {
                text.push('-');
            }
        }
        text.trim_end_matches(',').to_owned()
    }
}

//@ file: src/other.rs
fn elsewhere(items: &[u32], tag: &str) -> u32 { //~ duplicate-fn-body: `total_for` at src/lib.rs:3
    let mut n = 0;
    for it in items {
        if *it > 10 {
            n += it * 2;
        } else {
            n += 1;
        }
    }
    if tag.is_empty() { n } else { n + tag.len() as u32 }
}

//@ file: src/clean.rs
fn unique_one(a: u32) -> u32 { a + 1 }

fn unique_two(b: u32) -> u32 { b * 2 }
