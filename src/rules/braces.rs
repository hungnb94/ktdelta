//! Wrapping a branch or loop body in a block, as the brace rules of ktlint do.

use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree};

/// Puts the content of `node` in `{ }`, taking along the comments between the
/// `stop` token before it and the end of its line.
pub(super) fn wrap_in_block(tree: &mut Tree, node: NodeId, stop: KindSet, indent: &IndentConfig) {
    let mut before: Vec<NodeId> = tree
        .leaves_backward(node)
        .take_while(|&n| !stop.contains(tree.kind(n)))
        .collect();
    before.reverse();
    let last = tree.last_leaf_or_self(node);
    let mut after: Vec<NodeId> = tree
        .leaves_forward(last)
        .take_while(|&n| tree.is_white_space_without_newline(n) || tree.is_part_of_comment(n))
        .collect();
    while after
        .last()
        .is_some_and(|&n| tree.is_white_space_without_newline(n))
    {
        after.pop();
    }
    if let Some(&first) = before.first()
        && tree.is_white_space(first)
    {
        tree.replace_text(first, " ");
    }

    let previous = tree.first_child(node);
    let block = tree.new_node(BLOCK);
    tree.insert(node, block, previous);
    let open = tree.new_leaf(LBRACE, "{");
    tree.insert(block, open, None);
    if previous.is_some() {
        let text = indent.child_indent_of(tree, node);
        let space = tree.new_leaf(WHITE_SPACE, &text);
        tree.insert(block, space, None);
    }
    let moved = before.into_iter().skip_while(|&n| tree.is_white_space(n));
    for leaf in moved.collect::<Vec<_>>() {
        tree.insert(block, leaf, None);
    }
    if let Some(previous) = previous {
        tree.insert(block, previous, None);
    }
    for leaf in after {
        tree.insert(block, leaf, None);
    }
    if previous.is_some() {
        let text = tree.indent(node);
        let space = tree.new_leaf(WHITE_SPACE, &text);
        tree.insert(block, space, None);
    }
    let close = tree.new_leaf(RBRACE, "}");
    tree.insert(block, close, None);
}

/// Separates the brace of `node` from what follows it.
pub(super) fn space_after_block(tree: &mut Tree, node: NodeId) {
    let next = tree
        .next_siblings(node)
        .find(|&n| !tree.is_part_of_comment(n));
    if let Some(next) = next {
        tree.upsert_whitespace_before(next, " ");
    }
}
