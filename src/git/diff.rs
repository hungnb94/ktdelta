//! Reads the output of `git diff-index -p -U0`.

use std::ops::RangeInclusive;

/// What the diff says about one file.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct FileDiff {
    /// The path relative to the repository root, absent for a section without
    /// content, such as a pure rename or a deletion.
    pub(super) path: Option<Vec<u8>>,
    pub(super) is_new: bool,
    pub(super) added: Vec<RangeInclusive<usize>>,
}

pub(super) fn parse(output: &[u8]) -> Vec<FileDiff> {
    let mut files: Vec<FileDiff> = Vec::new();
    let mut in_hunks = false;
    for line in output.split(|&b| b == b'\n') {
        if line.starts_with(b"diff --git ") {
            files.push(FileDiff::default());
            in_hunks = false;
            continue;
        }
        let Some(file) = files.last_mut() else {
            continue;
        };
        if line.starts_with(b"@@ ") {
            in_hunks = true;
            file.added.extend(added_range(line));
        } else if !in_hunks {
            if line.starts_with(b"new file mode ") {
                file.is_new = true;
            } else if let Some(path) = line.strip_prefix(b"+++ ") {
                file.path = new_path(path);
            }
        }
    }
    files
}

/// The lines of the `+start,count` part of a hunk header.
fn added_range(header: &[u8]) -> Option<RangeInclusive<usize>> {
    let header = String::from_utf8_lossy(header);
    let part = header.split(' ').find_map(|word| word.strip_prefix('+'))?;
    let (start, count) = part.split_once(',').unwrap_or((part, "1"));
    let start: usize = start.parse().ok()?;
    let count: usize = count.parse().ok()?;
    (count > 0).then(|| start..=start + count - 1)
}

fn new_path(text: &[u8]) -> Option<Vec<u8>> {
    // git ends a name holding a space with a tab.
    let text = text.strip_suffix(b"\t").unwrap_or(text);
    unquote(text).strip_prefix(b"b/").map(<[u8]>::to_vec)
}

/// Undoes the C-style quoting git applies to unusual file names.
fn unquote(text: &[u8]) -> Vec<u8> {
    let Some(inner) = text
        .strip_prefix(b"\"")
        .and_then(|t| t.strip_suffix(b"\""))
    else {
        return text.to_vec();
    };
    let mut bytes = inner.iter().copied().peekable();
    let mut plain = Vec::with_capacity(inner.len());
    while let Some(byte) = bytes.next() {
        if byte != b'\\' {
            plain.push(byte);
            continue;
        }
        let Some(escaped) = bytes.next() else {
            break;
        };
        plain.push(match escaped {
            b'a' => 7,
            b'b' => 8,
            b't' => b'\t',
            b'n' => b'\n',
            b'v' => 11,
            b'f' => 12,
            b'r' => b'\r',
            b'0'..=b'7' => {
                let mut value = u32::from(escaped - b'0');
                for _ in 0..2 {
                    if let Some(digit) = bytes.next_if(|b| (b'0'..=b'7').contains(b)) {
                        value = value * 8 + u32::from(digit - b'0');
                    }
                }
                value as u8
            }
            other => other,
        });
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hunks_give_the_added_lines() {
        let output = b"diff --git a/a.kt b/a.kt\n--- a/a.kt\n+++ b/a.kt\n\
            @@ -1 +1 @@\n-a\n+b\n@@ -4,2 +3,0 @@\n-c\n-d\n@@ -9,0 +8,3 @@\n+++ b/no\n+f\n+g\n";
        let files = parse(output);
        assert_eq!(files[0].path.as_deref(), Some(&b"a.kt"[..]));
        assert_eq!(files[0].added, vec![1..=1, 8..=10]);
    }

    #[test]
    fn quoted_names_are_unquoted() {
        let output = b"diff --git x y\nnew file mode 100644\n+++ \"b/caf\\303\\251 \\\"1\\\".kt\"\t\n";
        let files = parse(output);
        assert!(files[0].is_new);
        assert_eq!(files[0].path.as_deref(), Some("café \"1\".kt".as_bytes()));
    }
}
