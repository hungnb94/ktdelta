//! ktlint's `chain-wrapping`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("chain-wrapping"),
    create: || Box::new(ChainWrapping),
};

/// Tokens that may not end a line.
const NEXT_LINE: KindSet = KindSet::new(&[DOT, SAFE_ACCESS, ELVIS]);
/// Tokens that may not start a line.
const SAME_LINE: KindSet = KindSet::new(&[MUL, DIV, PERC, ANDAND, OROR]);
const PREFIX: KindSet = KindSet::new(&[PLUS, MINUS]);
/// After one of these a `*` spreads an array.
const BEFORE_SPREAD: KindSet = KindSet::new(&[
    LPAR,
    COMMA,
    LBRACE,
    ELSE_KEYWORD,
    AS_KEYWORD,
    AS_SAFE,
    IS_KEYWORD,
    IN_KEYWORD,
    DOT,
    PLUSPLUS,
    MINUSMINUS,
    EXCLEXCL,
    MUL,
    PLUS,
    MINUS,
    EXCL,
    DIV,
    PERC,
    LT,
    GT,
    LTEQ,
    GTEQ,
    EQEQEQ,
    EXCLEQEQEQ,
    EQEQ,
    EXCLEQ,
    ANDAND,
    OROR,
    SAFE_ACCESS,
    ELVIS,
    RANGE,
    RANGE_UNTIL,
    COLON,
    EQ,
    MULTEQ,
    DIVEQ,
    PERCEQ,
    PLUSEQ,
    MINUSEQ,
    NOT_IN,
    NOT_IS,
    IDENTIFIER,
]);

struct ChainWrapping;

fn move_to_next_line(tree: &mut Tree, node: NodeId, newline: NodeId, child_indent: &str) {
    if tree.kind(node) == ELVIS {
        tree.upsert_whitespace_before(node, child_indent);
        tree.upsert_whitespace_after(node, " ");
    } else {
        tree.remove(node);
        tree.insert_after(newline, node);
    }
}

fn move_to_previous_line(tree: &mut Tree, node: NodeId, newline: NodeId) {
    let dropped = tree.next_leaf(node).and_then(|next| {
        if tree.is_white_space_with_newline(next) {
            Some(newline)
        } else if tree.is_white_space(next) {
            Some(next)
        } else {
            None
        }
    });
    match tree.parent(node) {
        Some(reference) if tree.kind(reference) == OPERATION_REFERENCE => {
            let anchor = tree
                .prev_code_sibling(reference)
                .and_then(|n| tree.next_sibling(n));
            if let Some(anchor) = anchor.filter(|&n| n != reference) {
                tree.insert_before(anchor, reference);
                tree.upsert_whitespace_before(reference, " ");
            }
        }
        _ => {
            if let Some(point) = tree.prev_code_leaf(newline) {
                tree.remove(node);
                tree.insert_after(point, node);
                tree.upsert_whitespace_after(point, " ");
            }
        }
    }
    if let Some(space) = dropped {
        tree.remove(space);
    }
}

impl Rule for ChainWrapping {
    fn interests(&self) -> KindSet {
        NEXT_LINE.union(SAME_LINE).union(PREFIX)
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let indent_config = cx.config().indent_config();
        let tree = cx.tree();
        if tree.is_part_of_comment(node) {
            return;
        }
        let kind = tree.kind(node);
        let text = tree.text(node).into_owned();
        let at = tree.start_offset(node);
        if NEXT_LINE.contains(kind) {
            let Some(newline) = tree
                .next_code_leaf(node)
                .and_then(|n| tree.prev_leaf(n))
                .filter(|&n| tree.is_white_space_with_newline(n))
            else {
                return;
            };
            let elvis_with_comment = kind == ELVIS
                && tree.next_leaf(node).is_some_and(|n| {
                    tree.is_white_space_without_newline(n) || tree.is_part_of_comment(n)
                });
            if elvis_with_comment {
                return;
            }
            let child_indent = indent_config.child_indent_of(tree, node);
            let message = format!("Line must not end with \"{text}\"");
            let _ = cx.fix(at, message, |tree| {
                move_to_next_line(tree, node, newline, &child_indent);
            });
            return;
        }
        let spread = kind == MUL
            && tree
                .prev_code_leaf(node)
                .is_some_and(|n| BEFORE_SPREAD.contains(tree.kind(n)));
        let prefix = PREFIX.contains(kind)
            && tree.parent(node).and_then(|p| tree.parent_kind(p)) == Some(PREFIX_EXPRESSION);
        if spread || prefix {
            return;
        }
        if let Some(newline) = tree
            .prev_leaf(node)
            .filter(|&n| tree.is_white_space_with_newline(n))
        {
            let message = format!("Line must not begin with \"{text}\"");
            let _ = cx.fix(at, message, |tree| {
                move_to_previous_line(tree, node, newline);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn moving_an_operator_to_a_locked_line_is_skipped() {
        let source = "val a = b\n    || c\n";
        assert_eq!(format_line(ENTRY, source, 2), source);
    }
}
