//! ktlint's `spacing-between-declarations-with-annotations`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("spacing-between-declarations-with-annotations"),
    create: || Box::new(AnnotatedDeclarationSpacing),
};

struct AnnotatedDeclarationSpacing;

fn is_declaration_or_accessor(tree: &Tree, node: NodeId) -> bool {
    tree.is_declaration(node) || tree.kind(node) == PROPERTY_ACCESSOR
}

impl Rule for AnnotatedDeclarationSpacing {
    fn interests(&self) -> KindSet {
        crate::syntax::token_sets::DECLARATION_TYPES.union(KindSet::new(&[PROPERTY_ACCESSOR]))
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let annotated = tree
            .child_of_kind(node, MODIFIER_LIST)
            .is_some_and(|list| tree.child_of_kind(list, ANNOTATION_ENTRY).is_some());
        if !annotated {
            return;
        }
        let Some(previous) = tree
            .prev_code_sibling(node)
            .filter(|&n| is_declaration_or_accessor(tree, n))
        else {
            return;
        };
        let blank = tree
            .leaves_backward(node)
            .take_while(|&n| !tree.is_code(n))
            .take_while(|&n| n != previous)
            .any(|n| tree.is_white_space(n) && tree.text(n).matches('\n').count() > 1);
        if blank {
            return;
        }
        let Some(space) = tree
            .prev_code_leaf(node)
            .and_then(|leaf| tree.next_leaf_where(leaf, |n| tree.is_white_space(n)))
        else {
            return;
        };
        let text = format!("\n{}", tree.indent(node));
        let at = tree.start_offset(space) + 1;
        let message =
            "Declarations and declarations with annotations should have an empty space between.";
        let _ = cx.fix(at, message, |tree| {
            tree.upsert_whitespace_before(space, &text);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn a_blank_line_is_not_added_between_locked_lines() {
        let source = "val a = 1\n@Foo\nval b = 2\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
    }

    #[test]
    fn a_blank_line_is_added_next_to_a_changed_line() {
        let source = "val a = 1\n@Foo\nval b = 2\n";
        for changed in [1, 2] {
            assert_eq!(
                format_line(ENTRY, source, changed),
                "val a = 1\n\n@Foo\nval b = 2\n"
            );
        }
    }
}
