//! ktlint's `type-argument-list-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("type-argument-list-spacing"),
    create: || Box::new(TypeArgumentListSpacing),
};

struct TypeArgumentListSpacing;

fn no_whitespace_expected(space: NodeId, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    if tree.text_len(space) == 0 {
        return;
    }
    let at = tree.start_offset(space);
    let _ = cx.fix(at, "No whitespace expected at this position", |tree| {
        tree.remove(space);
    });
}

fn visit_around(list: NodeId, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    if let Some(space) = tree.prev_leaf(list)
        && tree.is_white_space(space)
    {
        no_whitespace_expected(space, cx);
    }
    let tree = cx.tree();
    let before_lambda = tree
        .find_parent(list, CALL_EXPRESSION)
        .is_some_and(|call| tree.child_of_kind(call, LAMBDA_ARGUMENT).is_some());
    if tree.is_part_of(list, TYPE_REFERENCE) || before_lambda {
        return;
    }
    if let Some(space) = tree.last_child(list).and_then(|n| tree.next_leaf(n))
        && tree.is_white_space(space)
    {
        no_whitespace_expected(space, cx);
    }
}

/// Checks the space just inside the bracket of kind `LT` or `GT`.
fn visit_inside(list: NodeId, opening: bool, cx: &mut RuleContext<'_>) {
    let indent_config = cx.config().indent_config();
    let tree = cx.tree();
    let multiline = tree.text_contains(list, '\n');
    let expected = if multiline {
        indent_config.child_indent_of(tree, list)
    } else {
        indent_config.sibling_indent_of(tree, list)
    };
    let space = if opening {
        tree.child_of_kind(list, LT)
            .and_then(|n| tree.next_sibling(n))
    } else {
        tree.child_of_kind(list, GT)
            .and_then(|n| tree.prev_sibling(n))
    };
    let Some(space) = space else {
        return;
    };
    if multiline {
        if tree.is_white_space_without_newline(space) && tree.text(space) != expected {
            let at = tree.start_offset(space);
            let _ = cx.fix(at, "Expected newline", |tree| {
                tree.replace_text(space, &expected);
            });
        }
    } else if tree.is_white_space(space) {
        no_whitespace_expected(space, cx);
    }
}

impl Rule for TypeArgumentListSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[TYPE_ARGUMENT_LIST, SUPER_TYPE_LIST, SUPER_EXPRESSION])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        if cx.tree().kind(node) == TYPE_ARGUMENT_LIST {
            visit_around(node, cx);
        }
        visit_inside(node, true, cx);
        visit_inside(node, false, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn only_the_changed_line_is_fixed() {
        assert_eq!(
            format_line(
                ENTRY,
                "val a = listOf <Int >()\nval b = listOf <Int >()\n",
                2
            ),
            "val a = listOf <Int >()\nval b = listOf<Int>()\n"
        );
    }
}
