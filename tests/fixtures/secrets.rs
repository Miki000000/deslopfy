//@ rules: secret-in-debug
//@ config: options.secret-in-debug.extra-field-words = ["sapisid"]
//@ file: src/session.rs
#[derive(Debug)]
struct Login {
    user: String,
    password: String, //~ secret-in-debug
}

#[derive(Clone, Debug, PartialEq)]
struct Session {
    sapisid: String, //~ secret-in-debug
    auth_token: String, //~ secret-in-debug
    cookies: Vec<Cookie>, //~ secret-in-debug
    api_key: String, //~ secret-in-debug
    apikey: String, //~ secret-in-debug
    private_key: Vec<u8>, //~ secret-in-debug
    client_secret: String, //~ secret-in-debug
    credential: Creds, //~ secret-in-debug
    passwd: String, //~ secret-in-debug
}

#[derive(std::fmt::Debug)]
struct Qualified {
    token: String, //~ secret-in-debug
}

#[derive(fmt::Debug)]
struct Short {
    token: String, //~ secret-in-debug
}

#[derive(Debug)]
enum Auth {
    Anonymous,
    Pair(String, String),
    Cookie { name: String, cookie: String }, //~ secret-in-debug
    Bearer {
        token: String, //~ secret-in-debug
    },
}

#[derive(Debug)]
struct Hidden {
    token: SecretString,
    cookie: secrecy::SecretString,
    sapisid: Option<SecretString>,
    secret: SecretBox<[u8]>,
}

#[derive(Debug)]
struct Fine {
    key: String,
    keys: Vec<String>,
    monkey: String,
    max_tokens: u32,
    tokenizer: String,
    secretary: String,
}

#[derive(Debug)]
struct Tuple(String, String);

#[derive(Debug)]
enum Tupled {
    Pair(String),
}

struct NoDebug {
    password: String,
    token: String,
}

#[derive(Clone)]
struct OnlyClone {
    token: String,
}

struct ByHand {
    password: String,
}

impl fmt::Debug for ByHand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ByHand").field("password", &"***").finish()
    }
}

#[derive(Debug)]
struct Syn {
    brace_token: Brace,
    bracket_token: token::Bracket,
    paren_token: Token![,],
}

#[derive(Debug)]
enum Lex<'a> {
    Unexpected { token: &'a str }, //~ secret-in-debug
    Next { token: Token },
    Cancel { token: CancellationToken },
    Url { token_url: Url },
}

#[derive(Debug)]
struct Qualified2 {
    session_token: Opaque, //~ secret-in-debug
    refresh_token: Vec<u8>, //~ secret-in-debug
    csrf_token: Token, //~ secret-in-debug
}

#[derive(Debug)]
struct Sizes {
    has_password: bool,
    password_len: usize,
    cookie_max_age: Duration,
    secret_at: Instant,
    secret_time: Option<SystemTime>,
    password_keys: Vec<u8>, //~ secret-in-debug
}

#[derive(Debug)]
struct Told {
    #[debug(skip)]
    password: String,
    #[debug("***")]
    secret: String,
    #[derivative(Debug = "ignore")]
    api_key: String,
    #[educe(Debug(ignore))]
    cookie: String,
    #[serde(skip)]
    passwd: String, //~ secret-in-debug
}

#[derive(Debug)]
struct Password(String); //~ secret-in-debug

#[derive(Debug)]
struct ApiKey(Vec<u8>); //~ secret-in-debug

#[derive(Debug)]
struct SecretKey(String); //~ secret-in-debug

#[derive(Debug)]
struct AuthToken(String); //~ secret-in-debug

#[derive(Debug)]
struct PasswordLen(usize);

#[derive(Debug)]
struct Keyed(String);

struct PlainPassword(String);

#[derive(Debug)]
struct Token(String); //~ secret-in-debug

#[derive(Debug)]
struct Wrapped(SecretString);

//@ file: src/clean.rs
#[derive(Debug)]
struct Plain {
    name: String,
    key: String,
}
//@ file: src/locations.rs
#[derive(Debug)]
struct Files {
    db_password_file: Option<PathBuf>,
    password_dir: String,
    secret_path: String,
    api_key: Box<Path>,
    session_secret: String, //~ secret-in-debug
}
