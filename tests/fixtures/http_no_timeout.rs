//@ rules: http-no-timeout
//@ file: src/client.rs
use reqwest::Client;

fn bare() {
    let a = reqwest::Client::new(); //~ http-no-timeout
    let b = Client::new(); //~ http-no-timeout
    let c = reqwest::blocking::Client::new(); //~ http-no-timeout
    let body = reqwest::get(url); //~ http-no-timeout
    let body = reqwest::blocking::get(url); //~ http-no-timeout
    let d = reqwest::Client::builder().user_agent("x").build(); //~ http-no-timeout
    let e = reqwest::ClientBuilder::new().build(); //~ http-no-timeout
}

fn connect_only() {
    let b = Client::builder().connect_timeout(Duration::from_secs(5)).build(); //~ http-no-timeout
}

fn untimed_request() {
    let client = reqwest::Client::new(); //~ http-no-timeout
    client.post(url).timeout(Duration::from_secs(5)).send();
    client.get(url).send();
}

fn escaping() -> Client {
    let client = reqwest::Client::new(); //~ http-no-timeout
    client
}

fn passed(url: &str) {
    let client = reqwest::Client::new(); //~ http-no-timeout
    fetch(&client, url);
}

#[cfg(test)]
mod tests {
    fn fake() {
        let a = reqwest::Client::new();
    }
}

//@ file: src/bounded.rs
use reqwest::Client;
use std::time::Duration;

fn bounded() {
    let a = Client::builder().timeout(Duration::from_secs(5)).build();
    let c = reqwest::ClientBuilder::new().read_timeout(Duration::from_secs(5)).build();
    let d = Client::builder();
    let e = other::Client::new();
}


//@ file: src/per_request.rs
use std::time::Duration;

async fn per_request(url: &str) {
    let client = reqwest::Client::new();
    client.post(url).timeout(Duration::from_secs(5)).send().await;
    client.get(url).header("a", "b").timeout(Duration::from_secs(5)).send().await;
}

async fn chained(url: &str) {
    let a = reqwest::Client::new()
        .post(url)
        .header("a", "b")
        .timeout(Duration::from_secs(10));
    let b = reqwest::Client::new().get(url).timeout(Duration::from_secs(5)).send().await;
    let c = reqwest::Client::new().get(url).send().await; //~ http-no-timeout
}
