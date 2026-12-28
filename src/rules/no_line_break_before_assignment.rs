//! ktlint's `no-line-break-before-assignment`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("no-line-break-before-assignment"),
    create: || Box::new(NoLineBreakBeforeAssignment),
};

struct NoLineBreakBeforeAssignment;

/// Puts `=` right behind the code that precedes it.
fn move_assignment(tree: &mut Tree, assignment: NodeId) {
    let Some(before) = tree
        .prev_siblings(assignment)
        .take_while(|&n| !tree.is_code(n))
        .last()
    else {
        return;
    };
    if !tree.is_kind(tree.prev_sibling(before), WHITE_SPACE) {
        let space = tree.new_leaf(WHITE_SPACE, " ");
        tree.insert_before(before, space);
    }
    let moved = tree.new_leaf(EQ, "=");
    tree.insert_before(before, moved);
    if !tree.is_white_space(before) {
        let space = tree.new_leaf(WHITE_SPACE, " ");
        tree.insert_before(before, space);
    }
    if let Some(next) = tree.next_sibling(assignment)
        && tree.is_white_space(next)
    {
        tree.remove(next);
    }
    tree.remove(assignment);
}

impl Rule for NoLineBreakBeforeAssignment {
    fn interests(&self) -> KindSet {
        KindSet::new(&[EQ])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if let Some(space) = tree.prev_sibling(node)
            && tree.is_white_space_with_newline(space)
        {
            let at = tree.start_offset(space);
            let _ = cx.fix(at, "Line break before assignment is not allowed", |tree| {
                move_assignment(tree, node);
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
        let source = "val a\n    = 1\n";
        assert_eq!(format_line(ENTRY, source, 2), source);
    }
}
