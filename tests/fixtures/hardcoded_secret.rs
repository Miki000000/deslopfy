//@ rules: hardcoded-secret
//@ file: src/client.rs
const API_KEY: &str = "sk-live-9f8a7b"; //~ hardcoded-secret
static PASSWORD: &str = "hunter2"; //~ hardcoded-secret

struct Config {
    token: String,
    client_secret: String,
    cookie: String,
}

fn connect() -> Config {
    let auth_token = "abc123def"; //~ hardcoded-secret
    let password = String::from("hunter2"); //~ hardcoded-secret
    let token = "abc123def".to_string(); //~ hardcoded-secret
    Config {
        token: "abc".into(), //~ hardcoded-secret
        client_secret: "s3cr3t".to_owned(), //~ hardcoded-secret
        cookie: "sid=1".to_string(), //~ hardcoded-secret
    }
}

const TOKEN_ENV: &str = "API_TOKEN";
const EMPTY_PASSWORD: &str = "";
const PASSWORD_PROMPT: &str = "Enter your password";
const PASSWORD_HINT: &str = "<password>";
const TEMPLATE_SECRET: &str = "{secret}";
const TOKEN_URL: &str = "https://example.com/token";
const NAME: &str = "sk-live-9f8a7b";

fn clean() -> Config {
    let token = std::env::var("TOKEN").unwrap();
    let password = "ENV_PASSWORD";
    let cookie_name = "session";
    Config {
        token: read_token(),
        client_secret: String::new(),
        cookie: String::from(""),
    }
}

#[cfg(test)]
mod tests {
    const PASSWORD: &str = "hunter2";

    #[test]
    fn logs_in() {
        let token = "abc123def";
    }
}
//@ file: src/clean.rs
fn safe() {
    let token = std::env::var("TOKEN");
}
