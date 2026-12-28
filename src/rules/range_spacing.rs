//! ktlint's `range-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("range-spacing"),
    create: || Box::new(RangeSpacing),
};

struct RangeSpacing;

impl Rule for RangeSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[RANGE, RANGE_UNTIL])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let operator = tree.text(node).into_owned();
        let previous = tree.prev_leaf(node).filter(|&n| tree.is_white_space(n));
        let next = tree.next_leaf(node).filter(|&n| tree.is_white_space(n));
        let (place, at) = match (previous, next) {
            (Some(_), Some(_)) => ("around", tree.start_offset(node)),
            (Some(previous), None) => ("before", tree.start_offset(previous)),
            (None, Some(next)) => ("after", tree.start_offset(next)),
            (None, None) => return,
        };
        let message = format!("Unexpected spacing {place} \"{operator}\"");
        let _ = cx.fix(at, message, |tree| {
            for space in [previous, next].into_iter().flatten() {
                tree.remove(space);
            }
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
            format_line(ENTRY, "val a = 1 .. 2\nval b = 1 ..< 2\n", 2),
            "val a = 1 .. 2\nval b = 1..<2\n"
        );
    }
}
