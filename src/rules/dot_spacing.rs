//! ktlint's `dot-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::NodeId;

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("dot-spacing"),
    create: || Box::new(DotSpacing),
};

struct DotSpacing;

impl Rule for DotSpacing {
    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if !tree.is_leaf(node) || !tree.is_code(node) || tree.text(node) != "." {
            return;
        }
        if let Some(previous) = tree.prev_leaf(node)
            && tree.is_white_space_without_newline(previous)
        {
            let at = tree.start_offset(previous);
            let _ = cx.fix(at, "Unexpected spacing before \".\"", |tree| {
                tree.remove(previous)
            });
        }
        let tree = cx.tree();
        if let Some(next) = tree.next_leaf(node)
            && tree.is_white_space(next)
        {
            let at = tree.start_offset(next);
            let _ = cx.fix(at, "Unexpected spacing after \".\"", |tree| {
                tree.remove(next)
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
        let source = "val a = b.\n    c\n";
        assert_eq!(format_line(ENTRY, source, 1), source);
        assert_eq!(format_line(ENTRY, "val a = b . c\n", 1), "val a = b.c\n");
    }
}
