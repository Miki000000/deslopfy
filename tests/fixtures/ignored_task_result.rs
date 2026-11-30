//@ rules: ignored-task-result
//@ file: src/jobs.rs
async fn dropped() {
    tokio::spawn(async { //~ ignored-task-result
        step().await?;
        Ok::<(), Error>(())
    });
    tokio::task::spawn(async move { //~ ignored-task-result
        step().await?;
        Ok::<(), Error>(())
    });
    let handle = tokio::spawn(work());
    let _ = handle.await; //~ ignored-task-result
    let _ = tokio::spawn(work()).await; //~ ignored-task-result
    let worker = std::thread::spawn(work);
    let _ = worker.join(); //~ ignored-task-result
    let _ = tokio::spawn(work()); //~ ignored-task-result
    let _ = tokio::task::spawn(work()); //~ ignored-task-result
    let task = tokio::spawn(work());
    drop(task); //~ ignored-task-result
    std::thread::spawn(|| -> io::Result<()> { //~ ignored-task-result
        run()
    });
    std::thread::spawn(|| {  //~ ignored-task-result
        run()?;
        Ok(())
    });
    tokio::task::spawn_blocking(|| -> Result<(), Error> { run() }); //~ ignored-task-result
    let _ = tokio::task::spawn_blocking(|| load_all()); //~ ignored-task-result
    tokio::task::spawn_blocking(|| load_all()).await; //~ ignored-task-result
}

fn load_all() -> Result<(), Error> {
    Ok(())
}

fn forget(handle: tokio::task::JoinHandle<()>) {
    drop(handle); //~ ignored-task-result
}

#[cfg(test)]
mod tests {
    async fn fake() {
        let _ = tokio::spawn(work()).await;
    }
}

//@ file: src/kept.rs
async fn kept() {
    tokio::spawn(async { step().await });
    tokio::spawn(async {
        let all = items.iter().map(|item| item.parse()?);
        Ok::<(), Error>(())
    });
    let handle = tokio::spawn(work());
    handle.await?;
    let _ = other.await;
    let result = tokio::spawn(async { step().await? });
}

//@ file: src/fire.rs
async fn fire(handle: Handle) {
    tokio::spawn(work());
    drop(handle);
    drop(other);
    std::thread::spawn(|| {
        work();
    });
    std::thread::spawn(|| run());
    let worker = std::thread::spawn(|| -> io::Result<()> { run() });
    tokio::task::spawn_blocking(|| plain());
    let _ = tokio::task::spawn_blocking(|| plain());
}

fn plain() {}
