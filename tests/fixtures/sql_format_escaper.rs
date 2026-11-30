//@ rules: sql-format
//@ config: options.sql-format.trusted-wrappers = ["sanitize"]
//@ file: src/store.rs
fn escaped(table: &str, col: &str, raw: &str) {
    let a = format!("SELECT {} FROM {}", quote_ident(col), quote_ident(table));
    let b = format!("SELECT a FROM {}", db.quote_identifier(table));
    let c = format!("SELECT a FROM {}", escape_name(table));
    let d = format!("SELECT a FROM {}", sanitize(table));
    let e = format!("SELECT a FROM {}", table.sanitize());
    let f = format!("SELECT a FROM {} {}", quote_ident(table), raw); //~ sql-format
    let g = format!("SELECT a FROM {}", unescape(table)); //~ sql-format
    let h = format!("SELECT a FROM {} {raw}", quote_ident(table)); //~ sql-format
}
