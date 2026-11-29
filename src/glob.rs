//! Globs for `paths.exclude`. A crate for this would be the tool's only extra dependency, and
//! exclude patterns only ever need `*`, `**` and `?`.

/// Whether `pattern` matches the whole `path`, both with `/` separators. `*` and `?` stay inside
/// one path segment; `**` crosses segments, and `**/` also matches no directory at all.
#[must_use]
pub fn matches(pattern: &str, path: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let path: Vec<char> = path.chars().collect();
    walk(&pattern, &path)
}

fn walk(pattern: &[char], text: &[char]) -> bool {
    let Some((&head, rest)) = pattern.split_first() else {
        return text.is_empty();
    };
    match head {
        '*' => star(pattern, text),
        '?' => text
            .split_first()
            .is_some_and(|(&next, tail)| next != '/' && walk(rest, tail)),
        literal => text
            .split_first()
            .is_some_and(|(&next, tail)| next == literal && walk(rest, tail)),
    }
}

/// A run of `*`: two or more cross `/`, one does not.
fn star(pattern: &[char], text: &[char]) -> bool {
    let stars = pattern.iter().take_while(|&&ch| ch == '*').count();
    let tail = pattern.get(stars..).unwrap_or_default();
    let deep = stars > 1;
    let skip_dir = deep && tail.first() == Some(&'/');
    if skip_dir && walk(tail.get(1..).unwrap_or_default(), text) {
        return true;
    }
    (0..=text.len()).any(|split| {
        let skipped = text.get(..split).unwrap_or_default();
        (deep || !skipped.contains(&'/')) && walk(tail, text.get(split..).unwrap_or_default())
    })
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn single_star_stays_in_one_segment() {
        assert!(
            matches("src/*.rs", "src/lib.rs"),
            "star matches a file name"
        );
        assert!(
            !matches("src/*.rs", "src/lint/attrs.rs"),
            "star does not cross a slash"
        );
    }

    #[test]
    fn double_star_crosses_segments_and_may_match_none() {
        assert!(
            matches("benches/**", "benches/a/b.rs"),
            "trailing double star matches nested files"
        );
        assert!(
            matches("**/generated.rs", "generated.rs"),
            "double star slash matches no directory"
        );
        assert!(
            matches("src/**/mod.rs", "src/a/b/mod.rs"),
            "double star in the middle"
        );
        assert!(
            !matches("benches/**", "src/benches/a.rs"),
            "pattern is anchored at the root"
        );
    }

    #[test]
    fn question_mark_matches_one_char_but_not_a_slash() {
        assert!(matches("a?.rs", "ab.rs"), "one char");
        assert!(!matches("a?.rs", "a/.rs"), "never a slash");
        assert!(!matches("a?.rs", "a.rs"), "exactly one char");
    }

    #[test]
    fn literals_must_match_whole_path() {
        assert!(matches("build.rs", "build.rs"), "same text");
        assert!(!matches("build.rs", "xbuild.rs"), "anchored at the start");
        assert!(!matches("build.rs", "build.rsx"), "anchored at the end");
    }
}
