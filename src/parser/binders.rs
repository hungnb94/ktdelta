//! Which declarations own the comments around them, as in the Kotlin parser.

use crate::syntax::SyntaxKind::{self, *};
use crate::syntax::lexer::Token;

pub(super) fn binds_preceding(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        CLASS
            | OBJECT_DECLARATION
            | FUN
            | PROPERTY
            | TYPEALIAS
            | ENUM_ENTRY
            | SECONDARY_CONSTRUCTOR
            | CLASS_INITIALIZER
            | DESTRUCTURING_DECLARATION
            | PROPERTY_ACCESSOR
            | VALUE_PARAMETER
    )
}

/// Whether a parameter is one of a parenthesized list, not of a lambda or a
/// `for` loop.
pub(super) fn is_declared_parameter(list: Option<SyntaxKind>, owner: Option<SyntaxKind>) -> bool {
    list == Some(VALUE_PARAMETER_LIST) && owner != Some(FUNCTION_LITERAL)
}

pub(super) fn binds_trailing(kind: SyntaxKind) -> bool {
    kind == IMPORT_DIRECTIVE || (binds_preceding(kind) && kind != VALUE_PARAMETER)
}

pub(super) fn binds_doc_comment_only(kind: SyntaxKind, parent: Option<SyntaxKind>) -> bool {
    matches!(kind, PROPERTY | DESTRUCTURING_DECLARATION) && parent == Some(BLOCK)
}

/// The body of a lambda takes every comment at its edges.
pub(super) fn binds_all_comments(kind: SyntaxKind, parent: Option<SyntaxKind>) -> bool {
    kind == BLOCK && parent == Some(FUNCTION_LITERAL)
}

fn is_comment(kind: SyntaxKind) -> bool {
    matches!(kind, EOL_COMMENT | BLOCK_COMMENT | KDOC)
}

pub(super) fn first_comment(trivia: &[Token]) -> Option<usize> {
    trivia.iter().position(|t| is_comment(t.kind))
}

/// How many of the following tokens reach up to the last comment before code.
pub(super) fn all_comments_count(following: &[Token]) -> usize {
    following
        .iter()
        .take_while(|t| t.kind == WHITE_SPACE || is_comment(t.kind))
        .enumerate()
        .filter(|(_, t)| is_comment(t.kind))
        .last()
        .map_or(0, |(index, _)| index + 1)
}

pub(super) fn doc_split(trivia: &[Token]) -> Option<usize> {
    trivia.iter().rposition(|t| t.kind == KDOC)
}

/// The index in `trivia` from which it belongs to the declaration that follows.
pub(super) fn preceding_split(source: &str, trivia: &[Token], has_previous: bool) -> usize {
    if let Some(doc) = doc_split(trivia) {
        return doc;
    }
    let mut split = trivia.len();
    for (index, token) in trivia.iter().enumerate().rev() {
        if token.kind == WHITE_SPACE {
            if token.text(source).matches('\n').count() > 1 {
                break;
            }
            continue;
        }
        let trails_previous_line = has_previous
            && !trivia[..index]
                .iter()
                .any(|t| t.text(source).contains('\n'));
        if trails_previous_line || token.kind == SHEBANG_COMMENT {
            break;
        }
        split = index;
    }
    split
}

/// How many of the following tokens are comments on the same line.
pub(super) fn trailing_count(source: &str, following: &[Token]) -> usize {
    let mut count = 0;
    for (index, token) in following.iter().enumerate() {
        match token.kind {
            WHITE_SPACE if !token.text(source).contains('\n') => {}
            EOL_COMMENT | BLOCK_COMMENT => count = index + 1,
            _ => break,
        }
    }
    count
}
