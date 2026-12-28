//! ktlint's `double-colon-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("double-colon-spacing"),
    create: || Box::new(DoubleColonSpacing),
};

struct DoubleColonSpacing;

/// Removes the space, or only its last character.
fn remove_space(tree: &mut Tree, space: NodeId, keep_rest: bool) {
    if keep_rest {
        let mut text = tree.text(space).into_owned();
        text.pop();
        tree.replace_text(space, &text);
    } else {
        tree.remove(space);
    }
}

impl Rule for DoubleColonSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[COLONCOLON])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let previous = tree.prev_leaf(node).filter(|&n| tree.is_white_space(n));
        let next = tree.next_leaf(node).filter(|&n| tree.is_white_space(n));
        let mut keep_rest = false;
        let before = previous.filter(|&space| {
            if tree.is_part_of(node, CLASS_LITERAL_EXPRESSION) {
                true
            } else if !tree.is_part_of(node, CALLABLE_REFERENCE_EXPRESSION) {
                false
            } else if tree.prev_sibling(node).is_none() {
                keep_rest = true;
                tree.is_white_space_without_newline(space) && tree.text_len(space) > 1
            } else {
                tree.is_white_space_without_newline(space)
            }
        });
        let at = tree.start_offset(node);
        match (before, next) {
            (Some(before), Some(next)) => {
                let _ = cx.fix(at, "Unexpected spacing around \"::\"", |tree| {
                    remove_space(tree, before, keep_rest);
                    tree.remove(next);
                });
            }
            (Some(before), None) => {
                let at = tree.start_offset(before);
                let _ = cx.fix(at, "Unexpected spacing before \"::\"", |tree| {
                    remove_space(tree, before, keep_rest);
                });
            }
            (None, Some(next)) => {
                let at = tree.start_offset(next);
                let _ = cx.fix(at, "Unexpected spacing after \"::\"", |tree| {
                    tree.remove(next)
                });
            }
            (None, None) => {}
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
            format_line(ENTRY, "val a = Foo:: class\nval b = Foo ::class\n", 2),
            "val a = Foo:: class\nval b = Foo::class\n"
        );
    }
}
