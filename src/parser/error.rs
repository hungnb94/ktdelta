//! Syntax errors with their position.

use std::fmt;

use crate::syntax::SyntaxKind::*;
use crate::syntax::lexer::Token;

/// The first syntax error of a file. Line and column are 1-based, and the
/// column counts characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl SyntaxError {
    pub(crate) fn new(source: &str, offset: usize, message: &str) -> SyntaxError {
        let before = &source.as_bytes()[..offset.min(source.len())];
        let line_start = before
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |newline| newline + 1);
        SyntaxError {
            line: before.iter().filter(|&&b| b == b'\n').count() + 1,
            column: String::from_utf8_lossy(&before[line_start..])
                .chars()
                .count()
                + 1,
            message: message.to_string(),
        }
    }
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for SyntaxError {}

fn is_closed_comment(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at..].starts_with(b"/*") {
            depth += 1;
            at += 2;
        } else if bytes[at..].starts_with(b"*/") {
            depth = depth.saturating_sub(1);
            at += 2;
        } else {
            at += 1;
        }
    }
    depth == 0
}

/// Errors visible in single tokens, including those the parser never reads.
pub(super) fn lexical_error(source: &str, tokens: &[Token]) -> Option<(usize, &'static str)> {
    tokens.iter().find_map(|token| {
        let message = match token.kind {
            ERROR_TOKEN => "unexpected character",
            DANGLING_NEWLINE => "missing closing quote",
            BLOCK_COMMENT | KDOC if !is_closed_comment(token.text(source)) => "unclosed comment",
            _ => return None,
        };
        Some((token.start as usize, message))
    })
}
