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
    /// Reads `git diff <rev>` (the working tree, staged or not, against `rev`) and the untracked
    /// files of the workspace at `root`.
    pub fn since(root: &Path, rev: &str) -> Result<Self, Error> {
        let diff = git(
            root,
            &[
                "diff",
                "--relative",
                "--unified=0",
                "--no-color",
                "--no-ext-diff",
                rev,
                "--",
            ],
        )?;
        let mut changed = Self::from_diff(&diff);
        for untracked in git(root, &["ls-files", "--others", "--exclude-standard"])?.lines() {
            drop(changed.files.insert(untracked.to_owned(), Lines::All));
        }
        Ok(changed)
    }

    /// The new-side line ranges of a unified diff with zero lines of context.
    fn from_diff(diff: &str) -> Self {
        let mut files: BTreeMap<String, Lines> = BTreeMap::new();
        let mut current: Option<String> = None;
        for line in diff.lines() {
            if let Some(path) = line.strip_prefix("+++ ") {
                current = path.strip_prefix("b/").map(str::to_owned);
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
    use super::Changed;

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
