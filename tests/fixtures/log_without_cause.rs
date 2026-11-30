//@ rules: log-without-cause
//@ file: src/logging.rs
fn bare(path: &Path) {
    match fetch(path) {
        Ok(value) => use_it(value),
        Err(_) => warn!("fetch failed"), //~ log-without-cause
    }
    match fetch(path) {
        Ok(value) => use_it(value),
        Err(_) => { tracing::error!("fetch failed"); } //~ log-without-cause
    }
    match tx.try_send(req) {
        Ok(()) => {}
        Err(_e) => debug!("not ready"), //~ log-without-cause
    }
    if let Err(_) = fetch(path) { //~ log-without-cause
        eprintln!("fetch failed");
    }
}

//@ file: src/clean.rs
fn clean(path: &Path) {
    match tx.try_send(req) {
        Ok(()) => {}
        Err(_req) => debug!("connection was not ready"),
    }
    if let Err(_value) = tx.try_send(req) {
        eprintln!("connection was not ready");
    }
    match fetch(path) {
        Ok(value) => use_it(value),
        Err(error) => warn!("fetch failed: {error}"),
    }
    match fetch(path) {
        Ok(value) => use_it(value),
        Err(_) => {}
    }
    if let Err(error) = fetch(path) {
        eprintln!("fetch failed: {error}");
    }
    if let Err(_) = fetch(path) {
        return;
    }
}

#[test]
fn in_a_test(path: &Path) {
    match fetch(path) {
        Ok(value) => use_it(value),
        Err(_) => warn!("fetch failed"),
    }
}
