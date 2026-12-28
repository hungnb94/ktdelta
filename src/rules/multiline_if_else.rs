//! ktlint's `multiline-if-else`.

use super::braces::{space_after_block, wrap_in_block};
use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("multiline-if-else"),
    create: || Box::new(MultilineIfElse),
};

struct MultilineIfElse;

impl Rule for MultilineIfElse {
    fn interests(&self) -> KindSet {
        KindSet::new(&[THEN, ELSE])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        let tree = cx.tree();
        let Some(first) = tree.first_child(node) else {
            return;
        };
        if tree.kind(first) == BLOCK {
            return;
        }
        let chained_if = tree.kind(node) == ELSE
            && matches!(
                tree.kind(first),
                BINARY_EXPRESSION | DOT_QUALIFIED_EXPRESSION
            )
            && tree.is_kind(tree.first_child(first), IF);
        if chained_if {
            return;
        }
        let own_line = tree
            .prev_sibling(node)
            .is_some_and(|n| tree.text_contains(n, '\n'));
        if !own_line {
            if tree.kind(first) == IF {
                return;
            }
            let single_line = tree
                .parent(node)
                .is_some_and(|p| !tree.text_contains(p, '\n') && tree.parent_kind(p) != Some(ELSE));
            if single_line {
                return;
            }
        }
        let at = tree.start_offset(first);
        let _ = cx.fix(at, "Missing { ... }", |tree| {
            wrap_in_block(tree, node, KindSet::new(&[RPAR, ELSE_KEYWORD]), &indent);
            if tree.kind(node) == THEN {
                space_after_block(tree, node);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn bracing_a_locked_line_is_skipped() {
        let source = "val a =\n    if (b)\n        c\n    else {\n        d\n    }\n";
        assert_eq!(format_line(ENTRY, source, 2), source);
    }
}
