//! ktlint's `no-single-line-block-comment`.

use crate::engine::RunAfter;
use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("no-single-line-block-comment")
        .official_code_style_only()
        .run_after(const { &[RunAfter::regardless("comment-wrapping")] }),
    create: || Box::new(NoSingleLineBlockComment),
};

struct NoSingleLineBlockComment;

fn replace_with_eol_comment(tree: &mut Tree, node: NodeId) {
    let before = tree
        .leaves_backward(node)
        .next()
        .filter(|&n| tree.is_white_space_without_newline(n))
        .unwrap_or(node);
    if tree
        .prev_leaf(before)
        .is_some_and(|n| !tree.is_white_space_with_newline(n))
    {
        tree.upsert_whitespace_before(node, " ");
    }
    let text = tree.text(node).into_owned();
    let content = text.strip_prefix("/*").unwrap_or(&text);
    let content = content.strip_suffix("*/").unwrap_or(content).trim();
    let comment = tree.new_leaf(EOL_COMMENT, &format!("// {content}"));
    tree.replace(node, comment);
}

impl Rule for NoSingleLineBlockComment {
    fn interests(&self) -> KindSet {
        KindSet::new(&[BLOCK_COMMENT])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let after = tree
            .leaves_forward(node)
            .next()
            .filter(|&n| tree.is_white_space_without_newline(n))
            .unwrap_or(node);
        let ends_line = tree
            .next_leaf(after)
            .is_none_or(|n| tree.is_white_space_with_newline(n));
        if tree.text_contains(node, '\n') || !ends_line {
            return;
        }
        let at = tree.start_offset(node);
        let _ = cx.fix(
            at,
            "Replace the block comment with an EOL comment",
            |tree| {
                replace_with_eol_comment(tree, node);
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn only_the_changed_line_is_fixed() {
        assert_eq!(
            format_line(ENTRY, "val a = 1 /* a */\nval b = 2 /* b */\n", 2),
            "val a = 1 /* a */\nval b = 2 // b\n"
        );
    }
}
