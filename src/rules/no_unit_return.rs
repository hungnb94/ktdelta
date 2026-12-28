//! ktlint's `no-unit-return`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("no-unit-return"),
    create: || Box::new(NoUnitReturn),
};

struct NoUnitReturn;

fn remove_return_type(tree: &mut Tree, function: NodeId, reference: NodeId) {
    if let Some(colon) = tree.child_of_kind(function, COLON) {
        if let Some(space) = tree.next_leaf(reference)
            && tree.is_white_space(space)
            && tree.next_leaf(space) != Some(reference)
        {
            tree.remove(space);
        }
        tree.remove(colon);
    }
    if let Some(space) = tree.prev_leaf(reference)
        && tree.is_white_space(space)
        && !tree.is_kind(tree.prev_leaf(space), COLON)
    {
        tree.remove(space);
    }
    tree.remove(reference);
}

impl Rule for NoUnitReturn {
    fn interests(&self) -> KindSet {
        KindSet::new(&[TYPE_REFERENCE])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let Some(function) = tree.parent(node).filter(|&p| tree.kind(p) == FUN) else {
            return;
        };
        let block_body = tree
            .next_code_sibling(node)
            .and_then(|n| tree.first_child(n))
            .is_some_and(|n| tree.kind(n) == LBRACE);
        if tree.text(node) != "Unit" || !block_body {
            return;
        }
        let at = tree.start_offset(node);
        let _ = cx.fix(at, "Unnecessary \"Unit\" return type", |tree| {
            remove_return_type(tree, function, node);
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
            format_line(ENTRY, "fun a(): Unit {}\nfun b(): Unit {}\n", 2),
            "fun a(): Unit {}\nfun b() {}\n"
        );
    }
}
