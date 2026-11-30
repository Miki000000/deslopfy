//@ rules: redundant-comment, comment-without-why
//@ file: src/labels.rs
fn labels(m: &mut Vec<u32>, p1: u32, p2: u32) {
    // 11
    check(m, 11);
    // r[p2] = p1
    r.insert(p2, p1);
    // insert p1 m //~ redundant-comment
    m.insert(p2, p1);
}

#[cfg(test)]
mod tests {
    fn data(token: Token) {
        // outer
        expect(Token::Str("outer"));
    }
}

#[test]
fn single() {
    // outer
    expect(Token::Str("outer"));
}
//@ file: tests/data.rs
fn data() {
    // outer
    expect(Token::Str("outer"));
}
