//! The project model: `cargo metadata` says which packages the workspace has, and each package's
//! `src/`, `tests/`, `benches/`, `examples/` and `build.rs` are the files to lint. Target paths
//! set by hand in a manifest (`[[bin]] path = ..`) outside those directories are not followed.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use crate::error::Error;
use crate::glob;
use crate::lint::{Location, SourceRef};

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
    /// Whether the package may go to a registry (no `publish = false`), so code outside the
    /// workspace may read its `pub` items.
    pub published: bool,
}

impl File {
    /// The file as the project model reads it.
    pub fn source(&self) -> SourceRef<'_> {
        SourceRef {
            path: &self.path,
            text: &self.text,
            location: &self.location,
            rust_version: self.rust_version.as_deref(),
            published: self.published,
        }
    }
}

/// The workspace the command runs in.
#[derive(Debug)]
pub struct Workspace {
    /// Where `deslopfy.toml` is looked up and where paths are relative to.
    pub root: PathBuf,
    /// Every file of every member package, sorted by path.
    pub files: Vec<File>,
    /// Paths of `.rs` files that are not valid UTF-8, so they could not be read as text; kept
    /// apart so `paths.exclude` can drop them before anyone warns about them.
    pub unreadable: Vec<String>,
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
    /// `None` publishes to any registry; `publish = false` is an empty list.
    publish: Option<Vec<String>>,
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
    let mut unreadable = Vec::new();
    for package in &metadata.packages {
        let manifest_dir = package
            .manifest_path
            .parent()
            .unwrap_or(&metadata.workspace_root);
        files.extend(package_files(
            &metadata.workspace_root,
            manifest_dir,
            package,
            &mut unreadable,
        )?);
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    files.dedup_by(|left, right| left.path == right.path);
    unreadable.sort();
    unreadable.dedup();
    Ok(Workspace {
        root: metadata.workspace_root,
        files,
        unreadable,
    })
}

fn package_files(
    root: &Path,
    package_dir: &Path,
    package: &Package,
    unreadable: &mut Vec<String>,
) -> Result<Vec<File>, Error> {
    let mut paths = Vec::new();
    for dir in SOURCE_DIRS {
        rust_files(&package_dir.join(dir), &mut paths)?;
    }
    let build_script = package_dir.join("build.rs");
    if build_script.is_file() {
        paths.push(build_script);
    }
    let published = package
        .publish
        .as_ref()
        .is_none_or(|registries| !registries.is_empty());
    let mut files = Vec::new();
    for path in paths {
        let bytes = std::fs::read(&path).map_err(Error::at(&path))?;
        match String::from_utf8(bytes) {
            Ok(text) => files.push(File {
                path: slashed(root, &path),
                text,
                location: Location::in_package(&package.name, &slashed(package_dir, &path)),
                rust_version: package.rust_version.clone(),
                published,
            }),
            Err(_) => unreadable.push(slashed(root, &path)),
        }
    }
    Ok(files)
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

impl Workspace {
    /// Removes the files `patterns` match, readable or not. A pattern that matches nothing is an
    /// error, because a renamed or mistyped path would otherwise leave its files linted, or a
    /// rule skipped, unseen.
    pub fn exclude(&mut self, patterns: &[String]) -> Result<(), Error> {
        for pattern in patterns {
            let any = self.files.iter().map(|file| &file.path);
            if !any
                .chain(&self.unreadable)
                .any(|path| glob::matches(pattern, path))
            {
                return Err(Error::Setup(format!(
                    "paths.exclude `{pattern}` matches no file, so it excludes nothing; fix the glob or remove it from deslopfy.toml"
                )));
            }
        }
        let excluded = |path: &String| patterns.iter().any(|pattern| glob::matches(pattern, path));
        self.files.retain(|file| !excluded(&file.path));
        self.unreadable.retain(|path| !excluded(path));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{File, Workspace};
    use crate::lint::Location;

    fn workspace(paths: &[&str]) -> Workspace {
        Workspace {
            root: ".".into(),
            files: paths
                .iter()
                .map(|path| File {
                    path: (*path).to_owned(),
                    text: String::new(),
                    location: Location::in_package("pkg", path),
                    rust_version: None,
                    published: true,
                })
                .collect(),
            unreadable: vec!["tests/latin1.rs".to_owned()],
        }
    }

    #[test]
    fn exclude_removes_matches_and_rejects_dead_globs() {
        let mut kept = workspace(&["src/a.rs", "benches/b.rs"]);
        kept.exclude(&["benches/**".to_owned(), "tests/*".to_owned()])
            .expect("a matching glob is accepted");
        assert_eq!(kept.files.len(), 1, "the bench file is gone");
        assert!(
            kept.unreadable.is_empty(),
            "the unreadable file is gone too"
        );
        let dead = workspace(&["src/a.rs"])
            .exclude(&["nothing/**".to_owned()])
            .expect_err("a glob that matches nothing is an error")
            .to_string();
        assert!(dead.contains("nothing/**"), "names the glob: {dead}");
    }
}
