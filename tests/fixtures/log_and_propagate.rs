//@ rules: log-and-propagate
//@ file: src/store.rs
fn config() -> Result<(), Failure> {
    read().inspect_err(|err| error!("read failed: {err}"))?; //~ log-and-propagate: logs the error and the code then propagates
    read().inspect_err(|err| error!("read failed: {}", err))?; //~ log-and-propagate
    read().map_err(|e| { error!("failed: {e}"); e })?; //~ log-and-propagate
    Ok(())
}

fn blocks(input: &str) -> Result<(), Failure> {
    match parse(input) {
        Ok(value) => use_it(value),
        Err(e) => {
            error!("parse failed: {e}"); //~ log-and-propagate
            return Err(e);
        }
    }
    let loaded = load();
    if let Err(problem) = &loaded {
        eprintln!("load: {}", problem); //~ log-and-propagate
        Err(problem)?;
    }
    Ok(())
}

//@ file: src/clean.rs
fn milestones() -> Result<(), Failure> {
    read().inspect_err(|_| warn!("could not read the config"))?;
    read().inspect_err(|e| warn!("retrying"))?;
    read().inspect_err(|e| debug!("fetch failed: {e}"))?;
    read().inspect_err(|e| error!("e-mail rejected"))?;
    read().map_err(|e| { trace!("{e}"); e })?;
    Ok(())
}

fn transforms() -> Result<(), Failure> {
    read().map_err(|e| { error!("failed: {e}"); Failure::Read })?;
    read().map_err(|e| Failure::from(e))?;
    read().inspect_err(|e| use_it(e))?;
    read().inspect_err(|e| error!("read failed: {e}"));
    Ok(())
}

fn neighbouring_arms(input: &str) -> Result<(), Failure> {
    match parse(input) {
        Ok(v) => v,
        Err(e) => {
            error!("parse failed: {e}");
            return Err(Failure::Parse);
        }
    }
    match other(input) {
        Ok(v) => v,
        Err(e) => return Err(e),
    }
    let _ = &input;
    Ok(())
}

fn different_binding(input: &str) -> Result<(), Failure> {
    if let Err(first) = check(input) {
        error!("check failed: {first}");
        if let Err(second) = more(input) {
            return Err(second);
        }
    }
    Ok(())
}

fn logs_after() -> Result<(), Failure> {
    let r = read();
    if let Err(e) = r {
        return Err(e);
    }
    info!("done");
    Ok(())
}

#[test]
fn in_a_test() -> Result<(), Failure> {
    read().inspect_err(|e| error!("{e}"))?;
    Ok(())
}
