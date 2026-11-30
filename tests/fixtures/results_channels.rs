//@ rules: drop-call-result
//@ file: src/mailbox.rs
struct Mailbox;

impl Mailbox {
    async fn recv(&self) -> Result<u8, Failure> { Ok(1) }
    fn send(&self, payload: u8) -> Result<(), Failure> { Ok(()) }
    fn forward(&self) {
        let _ = self.send(1); //~ drop-call-result
    }
}

async fn awaited_recv(rx: Receiver, mailbox: Mailbox) {
    let _ = rx.recv().await;
    let _ = rx.recv(); //~ drop-call-result
    let _ = mailbox.recv().await; //~ drop-call-result
}

async fn sends(tx: Sender, mailbox: Mailbox) {
    let _ = tx.send(1);
    tx.send(1).ok();
    let _ = mailbox.send(1); //~ drop-call-result
    mailbox.send(1).ok(); //~ drop-call-result
}
