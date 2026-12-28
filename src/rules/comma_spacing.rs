//! ktlint's `comma-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("comma-spacing"),
    create: || Box::new(CommaSpacing),
};

struct CommaSpacing;

fn remove_space_before(tree: &mut Tree, comma: NodeId, space: NodeId) {
    let commented = std::iter::successors(tree.prev_leaf(space), |&n| tree.prev_leaf(n))
        .find(|&n| !tree.is_white_space(n))
        .is_some_and(|n| tree.is_part_of_comment(n));
    if commented && tree.is_white_space_with_newline(space) {
        let Some(previous) = tree.prev_code_leaf(comma) else {
            return;
        };
        let moved = tree.new_leaf(COMMA, ",");
        tree.insert_after(previous, moved);
        if let Some(next) = tree.next_leaf(comma)
            && tree.is_white_space(next)
        {
            tree.remove(next);
        }
        tree.remove(comma);
    } else {
        tree.remove(space);
    }
}

impl Rule for CommaSpacing {
    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if !tree.is_leaf(node) || tree.text(node) != "," || tree.is_part_of_string(node) {
            return;
        }
        if let Some(previous) = tree.prev_leaf(node)
            && tree.is_white_space(previous)
        {
            let at = tree.start_offset(previous);
            let _ = cx.fix(at, "Unexpected spacing before \",\"", |tree| {
                remove_space_before(tree, node, previous);
            });
        }
        let tree = cx.tree();
        if tree
            .next_leaf(node)
            .is_some_and(|n| !matches!(tree.kind(n), WHITE_SPACE | RPAR | RBRACKET | GT))
        {
            let at = tree.start_offset(node) + 1;
            let _ = cx.fix(at, "Missing spacing after \",\"", |tree| {
                tree.upsert_whitespace_after(node, " ");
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
            format_line(ENTRY, "val a = f(1,2)\nval b = f(1 ,2)\n", 2),
            "val a = f(1,2)\nval b = f(1, 2)\n"
        );
    }
}
