//! ktlint's `no-empty-class-body`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("no-empty-class-body"),
    create: || Box::new(NoEmptyClassBody),
};

struct NoEmptyClassBody;

impl Rule for NoEmptyClassBody {
    fn interests(&self) -> KindSet {
        KindSet::new(&[CLASS_BODY])
    }

    fn before_children(&mut self, body: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let empty = tree
            .first_child(body)
            .filter(|&n| tree.kind(n) == LBRACE)
            .and_then(|brace| tree.next_leaf_where(brace, |n| !tree.is_white_space(n)))
            .is_some_and(|n| tree.kind(n) == RBRACE);
        let companion = tree
            .parent(body)
            .and_then(|parent| tree.first_child(parent))
            .is_some_and(|first| tree.children(first).any(|n| tree.text(n) == "companion"));
        if !empty || companion || tree.is_part_of(body, OBJECT_LITERAL) {
            return;
        }
        let at = tree.start_offset(body);
        let _ = cx.fix(at, "Unnecessary block (\"{}\")", |tree| {
            if let Some(space) = tree.prev_sibling(body)
                && tree.is_white_space(space)
            {
                tree.remove(space);
            }
            tree.remove(body);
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
            format_line(ENTRY, "class A {}\nclass B {}\n", 2),
            "class A {}\nclass B\n"
        );
    }
}
