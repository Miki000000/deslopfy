//@ rules: drop-call-result
//@ config: options.drop-call-result.channel-sends = true
//@ file: src/player.rs
struct Handle;

impl Handle {
    fn send(&self, payload: u8) {}
}

async fn dropped_sends(tx: Sender, handle: Handle) {
    drop(tx.send(1)); //~ drop-call-result
    tx.send(1).ok(); //~ drop-call-result
    drop(handle.send(1)); //~ drop-call-result
    drop(tx.send(1).await); //~ drop-call-result
    let result = tx.try_send(1);
    drop(result); //~ drop-call-result
    let _sent = tx.send(1); //~ drop-call-result
    let _ = tx.send(1); //~ drop-call-result
    let _ = tx.recv(); //~ drop-call-result
    let _ = tx.send(1)?;
}
