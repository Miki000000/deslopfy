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
    let _ = tokio::spawn(work());
    let result = tokio::spawn(async { step().await? });
}
