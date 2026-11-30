//@ rules: flattened-error, opaque-error-type
//@ file: src/errors.rs
use std::error;
use std::error::Error;
use std::error::Error as StdError;

fn plain() -> Result<(), Box<dyn Error>> { Ok(()) } //~ opaque-error-type
fn bounded() -> Result<(), Box<dyn std::error::Error + Send + Sync>> { Ok(()) } //~ opaque-error-type
fn core_error() -> Result<(), Box<dyn core::error::Error + Send + Sync + 'static>> { Ok(()) } //~ opaque-error-type
fn reordered() -> Result<(), Box<dyn Send + StdError>> { Ok(()) } //~ opaque-error-type
type Resultado<T> = Result<T, Box<dyn error::Error>>; //~ opaque-error-type

fn fine(callback: Box<dyn Fn()>, conversion: Box<dyn From<io::Error>>) {}
fn nested(callback: Box<dyn Fn() -> Result<(), PlayerError>>) {}

mod local {
    trait Error {}

    fn own(err: Box<dyn Error>) {}
}

//@ file: src/stringly.rs
fn string_err() -> Result<(), String> { Ok(()) } //~ opaque-error-type
fn str_err() -> Result<(), &'static str> { Ok(()) } //~ opaque-error-type
fn boxed_str() -> Result<(), Box<str>> { Ok(()) } //~ opaque-error-type
fn arc_str() -> Result<(), std::sync::Arc<str>> { Ok(()) } //~ opaque-error-type
fn cow_str() -> Result<(), Cow<'static, str>> { Ok(()) } //~ opaque-error-type
type Res<T> = Result<T, String>; //~ opaque-error-type

fn stringifying() {
    x.map_err(|e| e.to_string()); //~ flattened-error
    x.map_err(|err| format!("{err}")); //~ flattened-error
    x.map_err(|e| format!("{}", e)); //~ flattened-error
    x.map_err(|e| eyre!(e.to_string())); //~ flattened-error
    x.map_err(|e| { e.to_string() }); //~ flattened-error
    x.map_err(|e| e.wrap_err("context"));
    x.map_err(|e| Error::Io(e));
    x.map_err(|e| format!("failed: {e}")); //~ flattened-error
    x.map_err(|e| eyre!("failed: {e}")); //~ flattened-error
    x.map_err(|e| eyre!("failed: {e:?}")); //~ flattened-error
    x.map_err(|e| anyhow!("failed: {}", e)); //~ flattened-error
    x.map_err(|e| format_err!("failed {:?}: {}", path, e)); //~ flattened-error
    x.map_err(|e| eyre!("failed: {cause}", cause = e)); //~ flattened-error
    x.map_err(|e| Report::msg(format!("failed: {e}"))); //~ flattened-error
    x.map_err(|e| eyre!(e));
    x.map_err(|e| eyre!("failed: {}", other));
    x.map_err(|e| eyre!("failed: {}", e.kind()));
    x.map_err(|e| eyre!("failed: {other}"));
    x.map_err(|e| other.to_string());
    x.map_err(|e| e.to_string_lossy());
    x.map_err(|e| { tracing::error!("failed: {e}"); e });
    x.map_err(|e| { eprintln!("failed: {e}"); e });
    x.map_err(|e| { warn!("failed: {}", e); e });
    x.map_err(|e| { warn!("retrying"); format!("failed: {e}") }); //~ flattened-error
    x.map(|e| e.to_string());
}

fn string_ok_side() -> Result<String, PlayerError> { Ok(String::new()) }

//@ file: src/clean.rs
fn typed() -> color_eyre::Result<()> { Ok(()) }
fn report() -> Result<(), color_eyre::Report> { Ok(()) }
fn domain() -> Result<(), PlayerError> { Ok(()) }
fn ok_strings() -> Result<String, PlayerError> { Ok(String::new()) }
