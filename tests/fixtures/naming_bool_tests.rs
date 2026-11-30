//@ rules: bool-literal-arg
//@ config: options.bool-literal-arg.skip-tests = false
//@ file: src/parse.rs
fn parse(code: u32, strict: bool) {}

#[cfg(test)]
mod tests {
    fn table() {
        parse(101, false); //~ bool-literal-arg
    }
}
