//! ktlint's `if-else-wrapping`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("if-else-wrapping").official_code_style_only(),
    create: || Box::new(IfElseWrapping),
};

struct IfElseWrapping;

/// The first node of the block of `node` that needs its own line.
fn first_in_block(tree: &Tree, node: NodeId) -> Option<NodeId> {
    let block = tree.child_of_kind(node, BLOCK)?;
    tree.children(block).find(|&n| {
        let before_comment = tree.is_white_space_without_newline(n)
            && tree
                .next_leaf(n)
                .is_some_and(|next| tree.is_part_of_comment(next));
        tree.kind(n) != LBRACE && !before_comment && !tree.is_part_of_comment(n)
    })
}

fn visit_branch(node: NodeId, multiline: bool, indent: &IndentConfig, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let kind = tree.kind(node);
    let next_is_if = tree
        .next_code_leaf(node)
        .is_some_and(|n| tree.kind(n) == IF_KEYWORD);
    if multiline {
        let else_if = match kind {
            ELSE | ELSE_KEYWORD => next_is_if,
            _ => false,
        };
        let else_block = kind == ELSE_KEYWORD
            && tree
                .next_code_leaf(node)
                .is_some_and(|n| tree.kind(n) == LBRACE);
        if else_if || else_block {
            return;
        }
    } else if kind == ELSE && next_is_if {
        return;
    }
    let target = first_in_block(tree, node).unwrap_or(node);
    let expected = if tree.is_kind(tree.next_sibling(target), RBRACE) {
        tree.indent(node)
    } else {
        indent.sibling_indent_of(tree, node)
    };
    let checked = if matches!(tree.kind(target), THEN | ELSE | ELSE_KEYWORD) {
        tree.prev_leaf(target)
    } else {
        Some(target)
    };
    if checked.is_some_and(|n| !tree.is_white_space_with_newline(n)) {
        let at = tree.start_offset(target);
        let _ = cx.fix(at, "Expected a newline", |tree| {
            tree.upsert_whitespace_before(target, &expected);
        });
    }
}

impl Rule for IfElseWrapping {
    fn interests(&self) -> KindSet {
        KindSet::new(&[IF])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        let tree = cx.tree();
        let outer = tree
            .ancestors(node)
            .take_while(|&n| matches!(tree.kind(n), IF | THEN | ELSE))
            .last()
            .unwrap_or(node);
        let multiline = tree.text_contains(outer, '\n');
        let nested = [THEN, ELSE].into_iter().any(|kind| {
            tree.child_of_kind(outer, kind)
                .and_then(|n| tree.first_child(n))
                .is_some_and(|n| tree.kind(n) == IF)
        });
        if !multiline && !nested {
            return;
        }
        for kind in [THEN, ELSE_KEYWORD, ELSE] {
            if let Some(child) = cx.tree().child_of_kind(node, kind) {
                visit_branch(child, multiline, &indent, cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn wrapping_a_locked_line_is_skipped() {
        let source = "val a =\n    if (b) c else\n        d\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
    }
}
