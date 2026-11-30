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
    let b = Client::builder().connect_timeout(Duration::from_secs(5)).build();
    let c = reqwest::ClientBuilder::new().read_timeout(Duration::from_secs(5)).build();
    let d = Client::builder();
    let e = other::Client::new();
}

