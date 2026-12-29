//! ktlint's `spacing-between-declarations-with-comments`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::token_sets::COMMENTS;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("spacing-between-declarations-with-comments"),
    create: || Box::new(CommentedDeclarationSpacing),
};

struct CommentedDeclarationSpacing;

impl Rule for CommentedDeclarationSpacing {
    fn interests(&self) -> KindSet {
        COMMENTS
    }

    fn before_children(&mut self, comment: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let Some(node) = tree.parent(comment) else {
            return;
        };
        let is_tail = tree.start_offset(comment) > tree.start_offset(node);
        let follows_declaration = tree
            .prev_code_sibling(node)
            .is_some_and(|n| tree.is_declaration(n));
        if is_tail || !tree.is_declaration(node) || !follows_declaration {
            return;
        }
        let Some(space) = tree
            .prev_sibling(node)
            .filter(|&n| !(tree.is_white_space(n) && tree.text(n).starts_with("\n\n")))
        else {
            return;
        };
        let indent = tree
            .prev_leaf(node)
            .map(|n| tree.text(n).trim_matches('\n').to_string())
            .unwrap_or_default();
        let at = tree.start_offset(node);
        let message =
            "Declarations and declarations with comments should have an empty space between.";
        let _ = cx.fix(at, message, |tree| {
            tree.replace_text(space, &format!("\n\n{indent}"));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn a_blank_line_is_not_added_between_locked_lines() {
        let source = "val a = 1\n// b\nval b = 2\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
    }

    #[test]
    fn a_blank_line_is_added_next_to_a_changed_line() {
        let source = "val a = 1\n// b\nval b = 2\n";
        for changed in [1, 2] {
            assert_eq!(
                format_line(ENTRY, source, changed),
                "val a = 1\n\n// b\nval b = 2\n"
            );
        }
    }
}
