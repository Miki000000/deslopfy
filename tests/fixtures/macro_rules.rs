//@ rules: result-to-default, drop-call-result, sql-format
//@ file: src/config.rs
use std::fs;

macro_rules! read_or_empty {
    ($path:expr) => {
        fs::read_to_string($path).unwrap_or_default() //~ result-to-default
    };
}

macro_rules! remove_all {
    ($($path:expr),*) => {
        $(let _ = fs::remove_file($path);)* //~ drop-call-result
    };
}

macro_rules! by_name {
    ($table:ident, $name:expr) => {
        format!("select * from users where name = '{}'", $name) //~ sql-format
    };
}

macro_rules! through_crate {
    ($path:expr) => {
        $crate::store::load($path).unwrap_or_default()
    };
}

macro_rules! propagates {
    ($path:expr) => {
        fs::read_to_string($path)?
    };
}

macro_rules! pattern_only {
    ($name:ident) => { Some($name) | None };
}

#[cfg(test)]
mod tests {
    macro_rules! fixture {
        ($path:expr) => {
            std::fs::read_to_string($path).unwrap_or_default()
        };
    }
}
