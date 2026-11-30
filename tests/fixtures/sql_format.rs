//@ rules: sql-format
//@ config: options.sql-format.trusted-wrappers = ["Sql"]
//@ file: src/store.rs
const COOKIE_HOST: &str = ".youtube.com";

fn placeholders(count: usize) -> String {
    vec!["?"; count].join(",")
}

fn injectable(name: &str, id: u32, table: &str) {
    let select = format!("SELECT * FROM t WHERE name = '{name}'"); //~ sql-format
    let positional = format!("SELECT a, b FROM t WHERE id = {}", id); //~ sql-format
    let named = format!("SELECT a FROM t WHERE id = {id}", id = id); //~ sql-format
    let insert = format!("INSERT INTO {table} (a) VALUES (1)"); //~ sql-format
    let update = format!("UPDATE t SET name = '{name}' WHERE id = 1"); //~ sql-format
    let delete = format!("DELETE FROM t WHERE name = '{}'", name); //~ sql-format
    let args = format_args!("SELECT a FROM t WHERE name = '{name}'"); //~ sql-format
    write!(out, "SELECT a FROM t WHERE name = '{name}'"); //~ sql-format
    let multiline = format!( //~ sql-format
        "SELECT a \
         FROM t WHERE name = '{name}'"
    );
    let mixed = format!( //~ sql-format
        "SELECT a FROM t WHERE host = '{COOKIE_HOST}' AND name = '{}'",
        name
    );
    let wrapped = format!("SELECT a FROM t WHERE name IN ({})", join(name)); //~ sql-format
}

fn any_case(user: &str, id: u32) {
    let lowercase = format!("select * from users where name = '{}'", user); //~ sql-format
    let mixed = format!("Select name From users Where id = {id}"); //~ sql-format
    let update = format!("update users set name = '{user}'"); //~ sql-format
    let insert = format!("insert into users (name) values ('{user}')"); //~ sql-format
    let delete = format!("delete from users where id = {}", id); //~ sql-format
    let joined = format!("select a from t join u on t.id = u.id limit {id}"); //~ sql-format
}

fn browser_cookies(names: usize) -> String {
    format!( //~ sql-format
        "SELECT name, value, path, expiry FROM moz_cookies \
         WHERE host = '{COOKIE_HOST}' AND name IN ({})",
        placeholders(names)
    )
}

fn constants(names: usize) {
    let inline = format!("SELECT a FROM t WHERE host = '{COOKIE_HOST}'");
    let positional = format!("SELECT a FROM t WHERE host = '{}'", COOKIE_HOST);
    let method = format!("DELETE FROM t WHERE name IN ({})", self.placeholders(names)); //~ sql-format
    let no_interpolation = format!("SELECT a FROM t WHERE id = ?");
    let escaped = format!("SELECT a FROM t WHERE json LIKE '{{}}'");
}

fn ui_text(source: &str, version: &str, name: &str) {
    let select = format!("Select a track from {source}");
    let update = format!("Update available: {version}");
    let delete = format!("Delete playlist {name}?");
    let upper_prose = format!("Select FROM {source}");
    let from_first = format!("FROM {source} SELECT");
    let insert_alone = format!("INSERT {name}");
    let delete_alone = format!("DELETE {name}");
    let update_alone = format!("UPDATE {name}");
    let lower_prose = format!("select a track from {source}");
    let delete_prose = format!("Delete from favorites: {name}");
    let update_prose = format!("Update the list, then set {name}");
    let insert_prose = format!("Insert into the queue: {name}");
    let word_inside = format!("SELECTED x FROM {name}");
}

fn other_macros(name: &str) {
    println!("SELECT a FROM t WHERE name = '{name}'");
    let plain = "SELECT a FROM t WHERE name = ?";
}

fn trusted(name: &str) {
    let marked = AssertSqlSafe(format!("SELECT a FROM t WHERE name = '{name}'"));
    let pathed = sqlx::AssertSqlSafe(format!("DELETE FROM {name}"));
    let own = Sql(format!("DELETE FROM {name}"));
    let other = Untrusted(format!("DELETE FROM {name}")); //~ sql-format
    let beside = AssertSqlSafe(run(format!("DELETE FROM {name}"))); //~ sql-format
}

fn fragments(name: &str, a: &str, b: &str, u: &str) {
    let and = format!(" AND name = '{}'", name); //~ sql-format
    let named = format!(" WHERE name = '{name}'"); //~ sql-format
    let like = format!(" OR name LIKE '{name}'"); //~ sql-format
    let set = format!("SET name <> '{name}'"); //~ sql-format
    let prose = format!("expected '{}' or '{}'", a, b);
    let logline = format!("user='{}' action='{}'", u, a);
    let escaped = format!(" AND name = '{{}}'");
    let bound = format!(" AND name = {}", a);
}

#[test]
fn cleanup() {
    let table = "t";
    let drop = format!("DROP TABLE {table}; DELETE FROM {table} WHERE id = {table}");
    let fragment = format!(" AND name = '{table}'");
}

//@ file: src/clean.rs
fn text(name: &str) -> String {
    format!("Delete playlist {name}?")
}
//@ file: src/trusted.rs
fn flows(table: &str, id: u32) {
    let wrapped = format!("SELECT a FROM {table} WHERE id = 1");
    run(Sql(wrapped));
    let mixed = format!("SELECT a FROM {table} WHERE id = 2"); //~ sql-format
    run(Sql(mixed.clone()));
    let leaked = format!("SELECT a FROM {table} WHERE id = 3"); //~ sql-format
    log(&leaked);
    run(Sql(leaked));
    let unused = format!("SELECT a FROM {table} WHERE id = 4"); //~ sql-format
}

fn cols() -> String {
    "a, b".to_string()
}

fn shown(row: &str) -> String {
    format!("{row}.active = 1")
}

fn fetch() -> String {
    std::env::var("COLS").unwrap_or_default()
}

fn own_builders(user: &str) {
    let ok = format!("SELECT {} FROM t WHERE {}", cols(), shown("c"));
    let macro_ok = format!("SELECT {} FROM t", columns!());
    let fetched = format!("SELECT {} FROM t", fetch()); //~ sql-format
    let arg = format!("SELECT a FROM t WHERE {}", shown(user)); //~ sql-format
    let macro_var = format!("SELECT {} FROM t", columns!(user)); //~ sql-format
}
