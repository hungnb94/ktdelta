//! ktlint's `then-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("then-spacing"),
    create: || Box::new(ThenSpacing),
};

struct ThenSpacing;

impl Rule for ThenSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[THEN])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if !tree.is_kind(tree.prev_sibling(node), WHITE_SPACE)
            && let Some(previous) = tree.prev_leaf(node)
        {
            let at = tree.start_offset(node);
            let _ = cx.fix(at, "Expected a whitespace before 'then' block", |tree| {
                tree.upsert_whitespace_after(previous, " ");
            });
        }
        let tree = cx.tree();
        if tree
            .next_sibling(node)
            .is_some_and(|n| !tree.is_white_space(n))
        {
            let last = tree.last_leaf_or_self(node);
            let at = tree.end_offset(last);
            let _ = cx.fix(at, "Expected a whitespace after 'then' block", |tree| {
                tree.upsert_whitespace_after(last, " ");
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
            format_line(ENTRY, "val a = if (b)c else d\nval e = if (b)c else d\n", 2),
            "val a = if (b)c else d\nval e = if (b) c else d\n"
        );
    }
}
