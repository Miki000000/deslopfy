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
    let token = "abc123def".to_string();
    Config {
        token: "abc".into(),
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
const SECRET_GROUP: &str = "secret";
const DB_PASSWORD_KEY: &str = "db.password";
const AUTH_PASSWORD_FIELD: &str = "x9f2k1";
const PASSWORD_PARAM: &str = "x9f2k1";
const AUTH_TOKEN_PATH: &str = "auth/token";
const PASSWORD_LABEL: &str = "pass-word";
const SESSION_PASSWORD: &str = "x9f2k1"; //~ hardcoded-secret
const AWS_SECRET: &str = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY"; //~ hardcoded-secret
const AUTH_JWT_TOKEN: &str = "eyJhbGciOiJIUzI1.eyJzdWIiOiIxMjM0.SflKxwRJSMeKKF2QT4"; //~ hardcoded-secret
const NAME: &str = "sk-live-9f8a7b";

fn clean() -> Config {
    let token = std::env::var("TOKEN").unwrap();
    let password = "ENV_PASSWORD";
    let password = "Password";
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
