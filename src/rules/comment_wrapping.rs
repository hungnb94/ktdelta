//! ktlint's `comment-wrapping`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("comment-wrapping"),
    create: || Box::new(CommentWrapping),
};

struct CommentWrapping;

impl Rule for CommentWrapping {
    fn interests(&self) -> KindSet {
        KindSet::new(&[BLOCK_COMMENT])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let before = tree
            .leaves_backward(node)
            .next()
            .filter(|&n| tree.is_white_space_without_newline(n))
            .unwrap_or(node);
        let after = tree
            .leaves_forward(node)
            .next()
            .filter(|&n| tree.is_white_space_without_newline(n))
            .unwrap_or(node);
        let starts_line = tree
            .prev_leaf(before)
            .is_none_or(|n| tree.is_white_space_with_newline(n));
        // Only code following the comment on its line can be corrected.
        let Some(next) = tree
            .next_leaf(after)
            .filter(|&n| starts_line && !tree.is_white_space_with_newline(n))
        else {
            return;
        };
        let indent = tree.indent(node);
        let at = tree.start_offset(next);
        let message = "A block comment may not be followed by any other element on that same line";
        let _ = cx.fix(at, message, |tree| {
            tree.upsert_whitespace_before(next, &indent);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn only_the_changed_line_is_fixed() {
        assert_eq!(
            format_line(ENTRY, "/* a */ val a = 1\n/* b */ val b = 2\n", 2),
            "/* a */ val a = 1\n/* b */\nval b = 2\n"
        );
    }
}
