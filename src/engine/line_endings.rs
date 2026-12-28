//! The BOM and line terminators around the `\n`-only text rules work on.

use crate::editorconfig::EndOfLine;

const BOM: char = '\u{feff}';

pub(super) fn split_bom(source: &str) -> (bool, &str) {
    match source.strip_prefix(BOM) {
        Some(content) => (true, content),
        None => (false, source),
    }
}

pub(super) fn with_bom(bom: bool, mut content: String) -> String {
    if bom {
        content.insert(0, BOM);
    }
    content
}

/// For whole files, where ktlint treats every `\r` as ending a line.
pub(super) fn normalize_all(content: &str) -> String {
    content.replace("\r\n", "\n").replace('\r', "\n")
}

/// Keeps lines numbered as git numbers them.
pub(super) fn normalize_changed(content: &str) -> String {
    content.replace("\r\n", "\n")
}

/// The output of a whole file, with the terminator ktlint would choose.
pub(super) fn terminate_all(formatted: &str, original: &str, end_of_line: EndOfLine) -> String {
    let crlf = end_of_line == EndOfLine::CrLf
        || (end_of_line != EndOfLine::Lf && original.contains('\r'));
    if crlf {
        formatted.replace('\n', "\r\n")
    } else {
        formatted.to_string()
    }
}

/// Locked lines keep their original bytes; other lines get the terminator most
/// lines of the original have.
pub(super) fn terminate_changed(
    formatted: &str,
    original: &str,
    origins: &[Option<u32>],
) -> String {
    let originals: Vec<&str> = original.split_inclusive('\n').collect();
    let terminators = original.matches('\n').count();
    let crlf = original.matches("\r\n").count() * 2 > terminators;
    let mut output = String::with_capacity(original.len());
    let mut origins = origins.iter();
    for line in formatted.split_inclusive('\n') {
        let kept = origins
            .next()
            .copied()
            .flatten()
            .and_then(|origin| originals.get(origin as usize));
        match (kept, line.strip_suffix('\n')) {
            (Some(kept), _) => output.push_str(kept),
            (None, Some(body)) if crlf => {
                output.push_str(body);
                output.push_str("\r\n");
            }
            (None, _) => output.push_str(line),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_files_follow_end_of_line() {
        assert_eq!(terminate_all("a\n", "a\r\n", EndOfLine::Lf), "a\n");
        assert_eq!(terminate_all("a\n", "a\n", EndOfLine::CrLf), "a\r\n");
        assert_eq!(terminate_all("a\n", "a\r\n", EndOfLine::Cr), "a\r\n");
    }

    #[test]
    fn locked_lines_keep_their_terminator() {
        let original = "a\r\nb\nc\r\n";
        let origins = [Some(0), Some(1), None, None];
        assert_eq!(
            terminate_changed("a\nb\nx\ny\n", original, &origins),
            "a\r\nb\nx\r\ny\r\n"
        );
    }

    #[test]
    fn the_bom_is_put_back() {
        let (bom, content) = split_bom("\u{feff}a");
        assert_eq!(with_bom(bom, content.to_string()), "\u{feff}a");
    }
}
