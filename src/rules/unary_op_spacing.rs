//! ktlint's `unary-op-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("unary-op-spacing"),
    create: || Box::new(UnaryOpSpacing),
};

struct UnaryOpSpacing;

impl Rule for UnaryOpSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[PREFIX_EXPRESSION, POSTFIX_EXPRESSION])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if tree.children(node).any(|n| tree.is_part_of_comment(n)) {
            return;
        }
        let Some(space) = tree.children(node).find(|&n| tree.is_white_space(n)) else {
            return;
        };
        let message = format!(
            "Unexpected spacing in {}",
            tree.text(node).replace('\n', "\\n")
        );
        let at = tree.start_offset(space);
        let _ = cx.fix(at, message, |tree| tree.remove(space));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn only_the_changed_line_is_fixed() {
        assert_eq!(
            format_line(ENTRY, "val a = - 1\nval b = ! c\n", 2),
            "val a = - 1\nval b = !c\n"
        );
    }
}
