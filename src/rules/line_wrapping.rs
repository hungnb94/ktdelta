//! What the parameter and property wrapping rules of ktlint share.

use crate::engine::RuleContext;
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, NodeId, Tree, utf16_len};

/// The leaf from which the line of `node` is measured.
pub(super) fn line_start(tree: &Tree, node: NodeId) -> NodeId {
    let first = tree.first_leaf_or_self(node);
    tree.child_of_kind(node, IDENTIFIER)
        .and_then(|name| {
            std::iter::once(name)
                .chain(tree.leaves_backward(name))
                .find(|&n| tree.is_newline_space(tree.prev_leaf(n)) || n == first)
        })
        .unwrap_or(node)
}

/// The length from the leaf `from` to the end of `to`, or of the line.
pub(super) fn length_until(tree: &Tree, from: NodeId, to: NodeId) -> usize {
    let stop = tree.last_leaf_or_self(to);
    std::iter::once(from)
        .filter(|&n| tree.is_leaf(n))
        .chain(tree.leaves_forward(tree.last_leaf_or_self(from)))
        .take_while(|&n| !tree.is_white_space_with_newline(n) && tree.prev_leaf(n) != Some(stop))
        .map(|n| utf16_len(&tree.text(n)))
        .sum()
}

pub(super) fn newline_after(node: NodeId, indent: &IndentConfig, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let text = indent.child_indent_of(tree, node);
    let at = tree.start_offset(node) + 1;
    let message = format!("Missing newline after \"{}\"", tree.text(node));
    let _ = cx.fix(at, message, |tree| {
        tree.upsert_whitespace_after(node, &text)
    });
}

pub(super) fn newline_before(node: NodeId, text: &str, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let at = tree.start_offset(node).saturating_sub(1);
    let message = format!("Missing newline before \"{}\"", tree.text(node));
    let _ = cx.fix(at, message, |tree| {
        tree.upsert_whitespace_before(node, text)
    });
}
