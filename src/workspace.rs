//! The project model: `cargo metadata` says which packages the workspace has, and each package's
//! `src/`, `tests/`, `benches/`, `examples/` and `build.rs` are the files to lint. Target paths
//! set by hand in a manifest (`[[bin]] path = ..`) outside those directories are not followed.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use crate::error::Error;
use crate::glob;
use crate::lint::Location;

/// Directories of a package whose `.rs` files are linted, besides `build.rs`.
const SOURCE_DIRS: [&str; 4] = ["src", "tests", "benches", "examples"];

/// A file to lint.
#[derive(Debug)]
pub struct File {
    /// Relative to the workspace root, `/`-separated: the form findings and globs use.
    pub path: String,
    /// The file's contents.
    pub text: String,
    /// The crate and module it belongs to.
    pub location: Location,
    /// The package's declared minimum Rust version, if any.
    pub rust_version: Option<String>,
}

/// The workspace the command runs in.
#[derive(Debug)]
pub struct Workspace {
    /// Where `deslopfy.toml` is looked up and where paths are relative to.
    pub root: PathBuf,
    /// Every file of every member package, sorted by path.
    pub files: Vec<File>,
}

#[derive(Deserialize)]
struct Metadata {
    workspace_root: PathBuf,
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    manifest_path: PathBuf,
    rust_version: Option<String>,
}

/// Reads the workspace that contains `dir`.
pub fn load(dir: &Path) -> Result<Workspace, Error> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .current_dir(dir)
        .output()
        .map_err(|source| Error::Io {
            what: "`cargo metadata` (is cargo on PATH?)".to_owned(),
            source,
        })?;
    if !output.status.success() {
        return Err(Error::Metadata(format!(
            "`cargo metadata` failed in {}; run deslopfy inside a cargo workspace:\n{}",
            dir.display(),
            String::from_utf8_lossy(&output.stderr).trim_end()
        )));
    }
    let metadata: Metadata = serde_json::from_slice(&output.stdout).map_err(Error::Json)?;
    let mut files = Vec::new();
    for package in &metadata.packages {
        let manifest_dir = package
            .manifest_path
            .parent()
            .unwrap_or(&metadata.workspace_root);
        files.extend(package_files(
            &metadata.workspace_root,
            manifest_dir,
            &package.name,
            package.rust_version.as_deref(),
        )?);
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    files.dedup_by(|left, right| left.path == right.path);
    Ok(Workspace {
        root: metadata.workspace_root,
        files,
    })
}

fn package_files(
    root: &Path,
    package_dir: &Path,
    name: &str,
    rust_version: Option<&str>,
) -> Result<Vec<File>, Error> {
    let mut paths = Vec::new();
    for dir in SOURCE_DIRS {
        rust_files(&package_dir.join(dir), &mut paths)?;
    }
    let build_script = package_dir.join("build.rs");
    if build_script.is_file() {
        paths.push(build_script);
    }
    paths
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path).map_err(Error::at(&path))?;
            Ok(File {
                path: slashed(root, &path),
                text,
                location: Location::in_package(name, &slashed(package_dir, &path)),
                rust_version: rust_version.map(str::to_owned),
            })
        })
        .collect()
}

fn slashed(base: &Path, path: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Every `.rs` file under `dir`, skipping `target/` directories; a missing `dir` has none.
fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), Error> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(source) => return Err(Error::at(dir)(source)),
    };
    for entry in entries {
        let entry = entry.map_err(Error::at(dir))?;
        let path = entry.path();
        let kind = entry.file_type().map_err(Error::at(&path))?;
        if kind.is_dir() {
            if entry.file_name() != "target" {
                rust_files(&path, out)?;
            }
        } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// Removes the files `patterns` match. A pattern that matches nothing is an error, because a
/// renamed or mistyped path would otherwise leave its files linted, or a rule skipped, unseen.
pub fn exclude(files: Vec<File>, patterns: &[String]) -> Result<Vec<File>, Error> {
    for pattern in patterns {
        if !files.iter().any(|file| glob::matches(pattern, &file.path)) {
            return Err(Error::Setup(format!(
                "paths.exclude `{pattern}` matches no file, so it excludes nothing; fix the glob or remove it from deslopfy.toml"
            )));
        }
    }
    Ok(files
        .into_iter()
        .filter(|file| {
            !patterns
                .iter()
                .any(|pattern| glob::matches(pattern, &file.path))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{File, exclude};
    use crate::lint::Location;

    fn files(paths: &[&str]) -> Vec<File> {
        paths
            .iter()
            .map(|path| File {
                path: (*path).to_owned(),
                text: String::new(),
                location: Location::in_package("pkg", path),
                rust_version: None,
            })
            .collect()
    }

    #[test]
    fn exclude_removes_matches_and_rejects_dead_globs() {
        let kept = exclude(
            files(&["src/a.rs", "benches/b.rs"]),
            &["benches/**".to_owned()],
        )
        .expect("a matching glob is accepted");
        assert_eq!(kept.len(), 1, "the bench file is gone");
        let dead = exclude(files(&["src/a.rs"]), &["nothing/**".to_owned()])
            .expect_err("a glob that matches nothing is an error")
            .to_string();
        assert!(dead.contains("nothing/**"), "names the glob: {dead}");
    }
}
