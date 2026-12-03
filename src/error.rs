//! Why deslopfy could not run. Findings are not errors: this is only for a setup the user must
//! fix, so callers can tell a broken configuration from a clean or failing lint.

use std::fmt;
use std::path::Path;

/// A problem with the setup, reported as exit code 2.
#[derive(Debug)]
pub enum Error {
    /// A usage or configuration mistake; the message says what to change.
    Setup(String),
    /// `deslopfy.toml` is not valid TOML or has a key of the wrong shape.
    Config(toml::de::Error),
    /// `deslopfy-baseline.toml` is not valid TOML or has a count of the wrong shape.
    Baseline(toml::de::Error),
    /// A file or directory could not be read or written.
    Io {
        /// What was being accessed, so the message names the path.
        what: String,
        /// The operating system's reason.
        source: std::io::Error,
    },
    /// `cargo metadata` failed or printed something unreadable.
    Metadata(String),
    /// The output of `cargo metadata` is not the JSON that was expected.
    Json(serde_json::Error),
    /// The baseline counts could not be written as TOML.
    Serialize(toml::ser::Error),
}

impl Error {
    /// For `map_err` on an I/O call: names the path, which the operating system's message leaves
    /// out.
    pub(crate) fn at(path: &Path) -> impl FnOnce(std::io::Error) -> Self {
        let what = path.display().to_string();
        move |source| Self::Io { what, source }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Setup(message) | Self::Metadata(message) => out.write_str(message),
            Self::Config(source) => write!(
                out,
                "deslopfy.toml: {source}\nfix the key above; `cargo deslopfy rules` lists rule names and https://github.com/Miki000000/deslopfy/blob/main/docs/configuration.mdx lists the options"
            ),
            Self::Baseline(source) => write!(
                out,
                "deslopfy-baseline.toml: {source}\nregenerate it with `cargo deslopfy baseline`"
            ),
            Self::Io { what, source } => write!(out, "cannot access {what}: {source}"),
            Self::Json(source) => write!(out, "cannot read `cargo metadata` output: {source}"),
            Self::Serialize(source) => write!(out, "cannot write the baseline: {source}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Config(source) | Self::Baseline(source) => Some(source),
            Self::Io { source, .. } => Some(source),
            Self::Json(source) => Some(source),
            Self::Serialize(source) => Some(source),
            Self::Setup(_) | Self::Metadata(_) => None,
        }
    }
}

impl From<std::io::Error> for Error {
    /// Writing the report to stdout failed, e.g. a closed pipe.
    fn from(source: std::io::Error) -> Self {
        Self::Io {
            what: "the output stream".to_owned(),
            source,
        }
    }
}
