//@ rules: bool-literal-arg
//@ file: src/parse.rs
fn parse(code: u32, strict: bool) {}

fn production() {
    parse(101, false); //~ bool-literal-arg
}

#[cfg(test)]
mod tests {
    fn table() {
        parse(101, false);
    }
}
