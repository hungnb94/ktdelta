//! ktlint's `square-brackets-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("square-brackets-spacing"),
    create: || Box::new(SquareBrackets),
};

struct SquareBrackets;

impl Rule for SquareBrackets {
    fn interests(&self) -> KindSet {
        KindSet::new(&[LBRACKET, RBRACKET])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let kind = tree.kind(node);
        let previous = tree
            .prev_leaf(node)
            .filter(|&n| tree.is_white_space_without_newline(n));
        let next = tree
            .next_leaf(node)
            .filter(|&n| tree.is_white_space_without_newline(n));
        let before = previous.filter(|_| match tree.parent_kind(node) {
            Some(KDOC_MARKDOWN_LINK) => false,
            Some(COLLECTION_LITERAL_EXPRESSION) => kind == RBRACKET,
            _ => true,
        });
        let after = next.filter(|_| kind == LBRACKET);
        let bracket = tree.text(node).into_owned();
        let at = tree.start_offset(node);
        let (place, at) = match (before, after) {
            (Some(_), Some(_)) => ("around", at),
            (Some(before), None) => ("before", tree.start_offset(before)),
            (None, Some(_)) => ("after", at + 1),
            (None, None) => return,
        };
        let message = format!("Unexpected spacing {place} '{bracket}'");
        let _ = cx.fix(at, message, |tree| {
            for space in [before, after].into_iter().flatten() {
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
            format_line(ENTRY, "val a = b [0]\nval c = b [ 0 ]\n", 2),
            "val a = b [0]\nval c = b[0]\n"
        );
    }
}
