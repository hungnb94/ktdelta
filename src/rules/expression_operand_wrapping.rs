//! ktlint's `expression-operand-wrapping`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("expression-operand-wrapping").experimental(),
    create: || Box::new(ExpressionOperandWrapping),
};

struct ExpressionOperandWrapping;

const WRAPPABLE: KindSet = KindSet::new(&[ANDAND, OROR, PLUS, MINUS, MUL, DIV]);

fn is_wrappable(tree: &Tree, node: NodeId) -> bool {
    tree.kind(node) == BINARY_EXPRESSION
        && tree
            .child_of_kind(node, OPERATION_REFERENCE)
            .and_then(|n| tree.first_child(n))
            .is_some_and(|n| WRAPPABLE.contains(tree.kind(n)))
}

fn is_multiline(tree: &Tree, node: NodeId) -> bool {
    let operand_wraps = |operand: Option<NodeId>| {
        operand.is_some_and(|n| {
            tree.leaves_in_closed_range(n, n)
                .into_iter()
                .any(|leaf| tree.is_white_space_with_newline(leaf))
        })
    };
    let left = tree.children(node).find(|&n| tree.is_code(n));
    let right = tree.children(node).filter(|&n| tree.is_code(n)).last();
    operand_wraps(left)
        || operand_wraps(right)
        || tree
            .ancestors(node)
            .take_while(|&n| is_wrappable(tree, n))
            .any(|parent| {
                tree.children(parent)
                    .any(|n| tree.is_white_space_with_newline(n))
            })
}

impl Rule for ExpressionOperandWrapping {
    fn interests(&self) -> KindSet {
        KindSet::new(&[BINARY_EXPRESSION])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        let tree = cx.tree();
        if !is_wrappable(tree, node) || !is_multiline(tree, node) {
            return;
        }
        let Some(reference) = tree.child_of_kind(node, OPERATION_REFERENCE) else {
            return;
        };
        let next = tree.next_sibling(reference);
        let before_comment = next.is_some_and(|n| {
            tree.is_white_space_without_newline(n)
                && tree.is_kind(tree.next_sibling(n), EOL_COMMENT)
        });
        if tree.is_newline_space(next) || before_comment {
            return;
        }
        let at = tree.end_offset(reference)
            + next
                .filter(|&n| tree.is_white_space(n))
                .map_or(0, |n| tree.text_len(n));
        let text = indent.sibling_indent_of(tree, node);
        let message = "Newline expected before operand in multiline expression";
        let _ = cx.fix(at, message, |tree| {
            tree.upsert_whitespace_after(reference, &text);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn splitting_a_locked_line_is_skipped() {
        let source = "val a =\n    b + c +\n        d\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
    }
}
