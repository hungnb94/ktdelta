//! ktlint's `nullable-type-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("nullable-type-spacing"),
    create: || Box::new(NullableTypeSpacing),
};

struct NullableTypeSpacing;

impl Rule for NullableTypeSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[QUEST])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if let Some(space) = tree.prev_leaf(node)
            && tree.is_white_space(space)
        {
            let at = tree.start_offset(space);
            let _ = cx.fix(at, "Unexpected whitespace", |tree| tree.remove(space));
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
            format_line(ENTRY, "val a: Int ? = null\nval b: Int ? = null\n", 2),
            "val a: Int ? = null\nval b: Int? = null\n"
        );
    }
}
