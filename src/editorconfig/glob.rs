//! Section name globs.

/// Whether the section `pattern` covers `path`, given relative to the folder of
/// its `.editorconfig` with `/` separators.
pub fn section_matches(pattern: &str, path: &str) -> bool {
    let anchored = if pattern.contains('/') {
        pattern.strip_prefix('/').unwrap_or(pattern).to_string()
    } else {
        format!("**/{pattern}")
    };
    let path: Vec<char> = path.chars().collect();
    expand_braces(&anchored).iter().any(|alternative| {
        let alternative: Vec<char> = alternative.chars().collect();
        matches_at(&alternative, &path)
    })
}

const MAX_ALTERNATIVES: usize = 256;

fn expand_braces(pattern: &str) -> Vec<String> {
    let mut pending = vec![(pattern.to_string(), 0)];
    let mut expanded = Vec::new();
    while let Some((pattern, from)) = pending.pop() {
        let Some((open, close)) = next_braces(&pattern, from) else {
            expanded.push(pattern);
            continue;
        };
        let options = brace_options(&pattern[open + 1..close]);
        if options.is_empty() || pending.len() + expanded.len() >= MAX_ALTERNATIVES {
            pending.push((pattern, open + 1));
            if options.is_empty() {
                continue;
            }
            expanded.extend(pending.drain(..).map(|(p, _)| p));
            break;
        }
        for option in options {
            let replaced = format!("{}{option}{}", &pattern[..open], &pattern[close + 1..]);
            pending.push((replaced, open));
        }
    }
    expanded
}

/// The next `{` at or after `from` with its matching `}`.
fn next_braces(pattern: &str, from: usize) -> Option<(usize, usize)> {
    let bytes = pattern.as_bytes();
    let open = (from..bytes.len()).find(|&i| bytes[i] == b'{')?;
    let mut depth = 0usize;
    for (i, &byte) in bytes.iter().enumerate().skip(open) {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((open, i));
                }
            }
            _ => {}
        }
    }
    None
}

/// The alternatives of the text between braces; empty if the braces are literal.
fn brace_options(body: &str) -> Vec<String> {
    let mut options = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (i, c) in body.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                options.push(body[start..i].to_string());
                start = i + 1;
            }
            _ => {}
        }
    }
    if !options.is_empty() {
        options.push(body[start..].to_string());
        return options;
    }
    if let Some((low, high)) = body.split_once("..")
        && let (Ok(low), Ok(high)) = (low.parse::<i64>(), high.parse::<i64>())
        && high.saturating_sub(low) < MAX_ALTERNATIVES as i64
    {
        return (low..=high).map(|n| n.to_string()).collect();
    }
    Vec::new()
}

fn matches_at(pattern: &[char], path: &[char]) -> bool {
    let Some(&first) = pattern.first() else {
        return path.is_empty();
    };
    match first {
        '*' if pattern.get(1) == Some(&'*') => {
            let rest = &pattern[2..];
            if rest.first() == Some(&'/')
                && matches_at(&rest[1..], path)
            {
                return true;
            }
            (0..=path.len()).any(|skip| matches_at(rest, &path[skip..]))
        }
        '*' => {
            let limit = path.iter().position(|&c| c == '/').unwrap_or(path.len());
            (0..=limit).any(|skip| matches_at(&pattern[1..], &path[skip..]))
        }
        '?' => path.first().is_some_and(|&c| c != '/') && matches_at(&pattern[1..], &path[1..]),
        '[' => match class(pattern) {
            Some((negated, members, length)) => {
                path.first()
                    .is_some_and(|&c| c != '/' && in_class(members, c) != negated)
                    && matches_at(&pattern[length..], &path[1..])
            }
            None => literal(pattern, path, 0),
        },
        '\\' if pattern.len() > 1 => literal(pattern, path, 1),
        _ => literal(pattern, path, 0),
    }
}

fn literal(pattern: &[char], path: &[char], escape: usize) -> bool {
    path.first() == Some(&pattern[escape]) && matches_at(&pattern[escape + 1..], &path[1..])
}

fn class(pattern: &[char]) -> Option<(bool, &[char], usize)> {
    let negated = pattern.get(1) == Some(&'!');
    let start = 1 + usize::from(negated);
    let end = start + pattern.get(start..)?.iter().position(|&c| c == ']')?;
    Some((negated, &pattern[start..end], end + 1))
}

fn in_class(members: &[char], c: char) -> bool {
    let mut i = 0;
    while i < members.len() {
        if i + 2 < members.len() && members[i + 1] == '-' {
            if (members[i]..=members[i + 2]).contains(&c) {
                return true;
            }
            i += 3;
        } else {
            if members[i] == c {
                return true;
            }
            i += 1;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_in_any_folder() {
        assert!(section_matches("*", "a/b/C.kt"));
        assert!(section_matches("*.{kt,kts}", "C.kt"));
        assert!(!section_matches("*.{kt,kts}", "C.java"));
    }

    #[test]
    fn slashes_anchor_the_pattern() {
        assert!(section_matches("src/*.kt", "src/A.kt"));
        assert!(!section_matches("src/*.kt", "x/src/A.kt"));
        assert!(!section_matches("src/*.kt", "src/a/A.kt"));
        assert!(section_matches("**/test/**", "a/test/b/A.kt"));
        assert!(section_matches("**/test/**", "test/A.kt"));
    }

    #[test]
    fn classes_ranges_and_single_braces() {
        assert!(section_matches("[AB].kt", "A.kt"));
        assert!(!section_matches("[!AB].kt", "A.kt"));
        assert!(section_matches("v{1..3}.kt", "v2.kt"));
        assert!(section_matches("{kt}", "{kt}"));
    }
}
