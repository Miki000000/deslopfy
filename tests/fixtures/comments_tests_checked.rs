//@ rules: redundant-comment
//@ config: options.redundant-comment.skip-tests = false
//@ file: src/labels.rs
#[cfg(test)]
mod tests {
    fn data() {
        // outer //~ redundant-comment
        expect(Token::Str("outer"));
    }
}
