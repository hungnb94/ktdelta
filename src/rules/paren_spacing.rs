//! ktlint's `paren-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("paren-spacing"),
    create: || Box::new(ParenSpacing),
};

struct ParenSpacing;

/// No line break between the `(` of this list and the one before `rpar`.
fn has_no_newline_after_lpar(tree: &Tree, rpar: NodeId) -> bool {
    tree.prev_sibling(rpar)
        .filter(|&space| tree.is_white_space_with_newline(space))
        .filter(|&space| !tree.is_kind(tree.prev_sibling(space), LPAR))
        .is_some_and(|space| {
            !tree
                .prev_siblings(space)
                .take_while(|&n| tree.kind(n) != LPAR)
                .any(|n| tree.text_contains(n, '\n'))
        })
}

fn unexpected_space_before(tree: &Tree, node: NodeId) -> bool {
    let previous = tree.prev_leaf(node);
    if tree.is_newline_space(previous) && has_no_newline_after_lpar(tree, node) {
        return true;
    }
    let Some(space) = previous.filter(|&n| tree.is_white_space_without_newline(n)) else {
        return false;
    };
    if tree.kind(node) == RPAR {
        return !tree.is_kind(tree.prev_sibling(space), LPAR);
    }
    let Some(list) = tree
        .parent(node)
        .filter(|&p| matches!(tree.kind(p), VALUE_PARAMETER_LIST | VALUE_ARGUMENT_LIST))
    else {
        return false;
    };
    let owner_kind = tree.parent_kind(list);
    let before_space = tree.prev_leaf(space);
    (tree.is_kind(before_space, IDENTIFIER) && owner_kind != Some(FUNCTION_TYPE))
        || tree.is_kind(before_space, SUPER_KEYWORD)
        || before_space.and_then(|n| tree.parent_kind(n)) == Some(PRIMARY_CONSTRUCTOR)
        || (owner_kind == Some(SUPER_TYPE_CALL_ENTRY)
            && tree.is_kind(tree.prev_sibling(space), CONSTRUCTOR_CALLEE))
}

fn unexpected_space_after(tree: &Tree, node: NodeId) -> bool {
    if tree.kind(node) != LPAR {
        return false;
    }
    if let Some(space) = tree.next_sibling(node)
        && tree.is_white_space_with_newline(space)
        && !tree
            .next_siblings(space)
            .take_while(|&n| tree.kind(n) != RPAR)
            .any(|n| tree.is_white_space_with_newline(n))
    {
        return true;
    }
    tree.next_leaf(node).is_some_and(|next| {
        let after = tree.next_leaf(next);
        let before_comment = after.is_some_and(|n| {
            matches!(tree.kind(n), EOL_COMMENT | BLOCK_COMMENT | KDOC_START)
        });
        !before_comment
            && (tree.is_white_space_without_newline(next)
                || (tree.is_white_space_with_newline(next) && tree.is_kind(after, RPAR)))
    })
}

impl Rule for ParenSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[LPAR, RPAR])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let paren = tree.text(node).into_owned();
        let at = tree.start_offset(node);
        let before = unexpected_space_before(tree, node)
            .then(|| tree.prev_leaf(node))
            .flatten();
        let after = unexpected_space_after(tree, node)
            .then(|| tree.next_leaf(node))
            .flatten();
        let (place, at) = match (before, after) {
            (Some(_), Some(_)) => ("around", at),
            (Some(before), None) => ("before", tree.start_offset(before)),
            (None, Some(_)) => ("after", at + 1),
            (None, None) => return,
        };
        let message = format!("Unexpected spacing {place} \"{paren}\"");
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
            format_line(ENTRY, "val a = f( 1 )\nval b = f ( 1 )\n", 2),
            "val a = f( 1 )\nval b = f(1)\n"
        );
    }

    #[test]
    fn joining_with_a_locked_line_is_skipped() {
        let source = "val a = f(\n)\n";
        assert_eq!(format_line(ENTRY, source, 1), source);
    }
}
