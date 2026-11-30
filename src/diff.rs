//! `--changed-since <rev>`: the lines a change touched, so a pull request is held to the rules
//! on its own lines without having to clean up the whole crate first.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use crate::error::Error;

/// Lines added or modified since a revision, by path relative to the workspace root.
#[derive(Debug, Default)]
pub struct Changed {
    files: BTreeMap<String, Lines>,
}

#[derive(Debug)]
enum Lines {
    /// A file git does not track yet: every line is new.
    All,
    /// Inclusive 1-based line ranges of the new side of each hunk.
    Ranges(Vec<(usize, usize)>),
}

impl Changed {
    /// Reads `git diff --merge-base <rev>` (the working tree, staged or not, against the point
    /// where the current branch left `rev`, so what `rev` gained since is not "changed") and the
    /// untracked files of the workspace at `root`. Every option the parse depends on is passed,
    /// so the user's git config (`diff.noprefix`, `diff.mnemonicPrefix`, `core.quotePath`) cannot
    /// make a changed file look unchanged.
    pub fn since(root: &Path, rev: &str) -> Result<Self, Error> {
        let diff = git(
            root,
            &[
                "diff",
                "--relative",
                "--merge-base",
                "--unified=0",
                "--no-color",
                "--no-ext-diff",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                rev,
                "--",
            ],
        )?;
        let mut changed = Self::from_diff(&diff);
        let untracked = git(root, &["ls-files", "-z", "--others", "--exclude-standard"])?;
        for path in untracked.split('\0').filter(|path| !path.is_empty()) {
            drop(changed.files.insert(path.to_owned(), Lines::All));
        }
        Ok(changed)
    }

    /// The new-side line ranges of a unified diff with zero lines of context.
    fn from_diff(diff: &str) -> Self {
        let mut files: BTreeMap<String, Lines> = BTreeMap::new();
        let mut current: Option<String> = None;
        for line in diff.lines() {
            if let Some(path) = line.strip_prefix("+++ ") {
                // git ends the line with a TAB when the path holds a space, so `patch` reads it whole
                let path = path.strip_suffix('\t').unwrap_or(path);
                current = unquote(path).strip_prefix("b/").map(str::to_owned);
                continue;
            }
            let (Some(path), Some(hunk)) = (&current, line.strip_prefix("@@ ")) else {
                continue;
            };
            let Some(range) = new_side(hunk) else {
                continue;
            };
            if let Lines::Ranges(ranges) = files
                .entry(path.clone())
                .or_insert_with(|| Lines::Ranges(Vec::new()))
            {
                ranges.push(range);
            }
        }
        Self { files }
    }

    /// Whether `line` of `path` was added or modified.
    pub fn contains(&self, path: &str, line: usize) -> bool {
        match self.files.get(path) {
            Some(Lines::All) => true,
            Some(Lines::Ranges(ranges)) => ranges
                .iter()
                .any(|(first, last)| (*first..=*last).contains(&line)),
            None => false,
        }
    }
}

/// A path as git prints it: as is, or in double quotes with C escapes when it holds a byte
/// git will not print raw (a tab, a quote, or any non-ASCII byte without `core.quotePath=false`).
fn unquote(path: &str) -> String {
    let Some(inner) = path
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return path.to_owned();
    };
    let mut bytes = Vec::with_capacity(inner.len());
    let mut chars = inner.bytes().peekable();
    while let Some(byte) = chars.next() {
        if byte != b'\\' {
            bytes.push(byte);
            continue;
        }
        let Some(escaped) = chars.next() else {
            break;
        };
        let decoded = match escaped {
            b'n' => b'\n',
            b't' => b'\t',
            b'r' => b'\r',
            b'a' => b'\x07',
            b'b' => b'\x08',
            b'f' => b'\x0c',
            b'v' => b'\x0b',
            b'0'..=b'7' => {
                let mut value = u32::from(escaped - b'0');
                for _ in 0..2 {
                    if let Some(digit) = chars.next_if(|next| (b'0'..=b'7').contains(next)) {
                        value = value * OCTAL + u32::from(digit - b'0');
                    }
                }
                u8::try_from(value).unwrap_or(b'?')
            }
            other => other,
        };
        bytes.push(decoded);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

const OCTAL: u32 = 8;

/// `-a,b +c,d @@ ...` to the inclusive range `c..=c+d-1`; `None` when the hunk only deletes.
fn new_side(hunk: &str) -> Option<(usize, usize)> {
    let added = hunk
        .split_whitespace()
        .find_map(|part| part.strip_prefix('+'))?;
    let (start, count) = added.split_once(',').unwrap_or((added, "1"));
    let start: usize = start.parse().ok()?;
    let count: usize = count.parse().ok()?;
    let last = start.checked_add(count)?.checked_sub(1)?;
    (count > 0).then_some((start, last))
}

fn git(root: &Path, args: &[&str]) -> Result<String, Error> {
    let output = Command::new("git")
        .args(["-c", "core.quotePath=false"])
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|source| Error::Io {
            what: "`git` (is it on PATH?)".to_owned(),
            source,
        })?;
    if !output.status.success() {
        return Err(Error::Setup(format!(
            "`git {}` failed in {}; `--changed-since` needs a git checkout and a revision it knows:\n{}",
            args.join(" "),
            root.display(),
            String::from_utf8_lossy(&output.stderr).trim_end()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::{Changed, unquote};

    #[test]
    fn the_tab_after_a_path_with_a_space_is_not_part_of_it() {
        let diff = "--- a/src/sp ace.rs\t\n+++ b/src/sp ace.rs\t\n@@ -1,0 +2 @@\n+x\n";
        assert!(
            Changed::from_diff(diff).contains("src/sp ace.rs", 2),
            "the path is read without its trailing TAB"
        );
    }

    #[test]
    fn quoted_paths_are_decoded() {
        assert_eq!(
            unquote("\"b/src/a\\303\\247\\303\\243o/mod.rs\""),
            "b/src/ação/mod.rs",
            "octal bytes are UTF-8"
        );
        assert_eq!(unquote("\"b/a\\tb\\\"c\""), "b/a\tb\"c", "C escapes");
        assert_eq!(
            unquote("b/plain.rs"),
            "b/plain.rs",
            "an unquoted path is kept"
        );
    }

    #[test]
    fn hunks_give_the_new_lines_and_deletions_give_none() {
        let diff = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -3,0 +4,2 @@ fn x\n+a\n+b\n@@ -10 +12 @@\n-c\n+d\n@@ -20,3 +23,0 @@\n-e\n";
        let changed = Changed::from_diff(diff);
        let lines: Vec<usize> = (1..=30)
            .filter(|line| changed.contains("src/a.rs", *line))
            .collect();
        assert_eq!(lines, [4, 5, 12], "the added and modified lines only");
        assert!(
            !changed.contains("src/b.rs", 4),
            "an untouched file has no changed lines"
        );
    }
}
