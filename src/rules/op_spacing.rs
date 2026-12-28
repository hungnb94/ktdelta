//! ktlint's `op-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("op-spacing"),
    create: || Box::new(OpSpacing),
};

const OPERATORS: KindSet = KindSet::new(&[
    ANDAND, ARROW, DIV, DIVEQ, ELVIS, EQ, EQEQ, EQEQEQ, EXCLEQ, EXCLEQEQEQ, GT, GTEQ, LT, LTEQ,
    MINUS, MINUSEQ, MUL, MULTEQ, OROR, PERC, PERCEQ, PLUS, PLUSEQ,
]);

struct OpSpacing;

fn is_binary_operator(tree: &Tree, node: NodeId) -> bool {
    let kind = tree.kind(node);
    let unary = tree
        .find_parent(node, OPERATION_REFERENCE)
        .and_then(|reference| tree.parent_kind(reference))
        == Some(PREFIX_EXPRESSION);
    let spread = kind == MUL && tree.parent_kind(node) == Some(VALUE_ARGUMENT);
    if unary || spread || tree.is_part_of(node, IMPORT_DIRECTIVE) {
        return false;
    }
    let in_reference = tree.parent_kind(node) == Some(OPERATION_REFERENCE);
    if matches!(kind, LT | GT | MUL) && !in_reference {
        return false;
    }
    OPERATORS.contains(kind) || (kind == IDENTIFIER && in_reference)
}

impl Rule for OpSpacing {
    fn interests(&self) -> KindSet {
        OPERATORS.union(KindSet::new(&[IDENTIFIER]))
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if !is_binary_operator(tree, node) {
            return;
        }
        let before = tree.is_kind(tree.prev_leaf(node), WHITE_SPACE);
        let after = tree.is_kind(tree.next_leaf(node), WHITE_SPACE);
        let text = tree.text(node).into_owned();
        let at = tree.start_offset(node);
        if !before && !after {
            let message = format!("Missing spacing around \"{text}\"");
            let _ = cx.fix(at, message, |tree| {
                tree.upsert_whitespace_before(node, " ");
                tree.upsert_whitespace_after(node, " ");
            });
        } else if !before {
            let message = format!("Missing spacing before \"{text}\"");
            let _ = cx.fix(at, message, |tree| tree.upsert_whitespace_before(node, " "));
        } else if !after {
            let message = format!("Missing spacing after \"{text}\"");
            let _ = cx.fix(at + text.len(), message, |tree| {
                tree.upsert_whitespace_after(node, " ");
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn only_the_changed_line_is_fixed() {
        assert_eq!(
            format_line(ENTRY, "val a = 1+2\nval b = 1+2\n", 2),
            "val a = 1+2\nval b = 1 + 2\n"
        );
    }
}
