//! ktlint's `no-line-break-after-else`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("no-line-break-after-else"),
    create: || Box::new(NoLineBreakAfterElse),
};

struct NoLineBreakAfterElse;

impl Rule for NoLineBreakAfterElse {
    fn interests(&self) -> KindSet {
        KindSet::new(&[WHITE_SPACE])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if tree.is_white_space_with_newline(node)
            && tree.is_kind(tree.prev_leaf(node), ELSE_KEYWORD)
            && tree
                .next_leaf(node)
                .is_some_and(|n| matches!(tree.kind(n), IF_KEYWORD | LBRACE))
        {
            let at = tree.start_offset(node) + 1;
            let _ = cx.fix(at, "Unexpected line break after \"else\"", |tree| {
                tree.replace_text(node, " ");
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn joining_with_a_locked_line_is_skipped() {
        let source = "val a = if (b) c else\n    if (d) e else f\n";
        assert_eq!(format_line(ENTRY, source, 1), source);
    }
}
