//! ktlint's `blank-line-before-declaration`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("blank-line-before-declaration").official_code_style_only(),
    create: || Box::new(BlankLineBeforeDeclaration),
};

struct BlankLineBeforeDeclaration;

fn is_property_related(tree: &Tree, node: NodeId) -> bool {
    matches!(tree.kind(node), PROPERTY | PROPERTY_ACCESSOR)
}

fn is_first_code_in(tree: &Tree, node: NodeId, container: crate::syntax::SyntaxKind) -> bool {
    tree.parent(node)
        .filter(|&p| tree.kind(p) == container)
        .and_then(|p| tree.child_of_kind(p, LBRACE))
        .and_then(|brace| tree.next_code_sibling(brace))
        == Some(node)
}

fn is_first_in_lambda_body(tree: &Tree, node: NodeId) -> bool {
    tree.parent(node).is_some_and(|block| {
        tree.kind(block) == BLOCK
            && tree.parent_kind(block) == Some(FUNCTION_LITERAL)
            && tree.first_child(block) == Some(node)
    })
}

/// Whether the declaration may follow the previous line directly.
fn is_exempt(tree: &Tree, node: NodeId) -> bool {
    let kind = tree.kind(node);
    let parent = tree.parent_kind(node);
    let previous = tree.prev_code_sibling(node);
    let property = is_property_related(tree, node);
    let consecutive_property = property
        && previous.is_some_and(|previous| {
            is_property_related(tree, previous)
                || tree
                    .parent(previous)
                    .is_some_and(|p| is_property_related(tree, p))
        });
    is_first_code_in(tree, node, CLASS_BODY)
        || is_first_code_in(tree, node, BLOCK)
        || is_first_in_lambda_body(tree, node)
        || consecutive_property
        || (property && parent == Some(BLOCK))
        || (kind == PROPERTY && parent == Some(WHEN))
        || (kind == FUN && previous.is_some_and(|n| matches!(tree.kind(n), EQ | RETURN_KEYWORD)))
        || (kind == FUN && parent == Some(VALUE_ARGUMENT))
        || (kind == OBJECT_DECLARATION && parent == Some(OBJECT_LITERAL))
}

impl Rule for BlankLineBeforeDeclaration {
    fn interests(&self) -> KindSet {
        KindSet::new(&[CLASS, CLASS_INITIALIZER, FUN, OBJECT_DECLARATION, PROPERTY])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if is_exempt(tree, node) || !tree.is_declaration(node) {
            return;
        }
        let blank = tree
            .prev_leaf(node)
            .is_none_or(|n| tree.text(n).starts_with("\n\n"));
        if blank {
            return;
        }
        let text = format!("\n{}", tree.indent(node));
        let at = tree.start_offset(node);
        let _ = cx.fix(at, "Expected a blank line for this declaration", |tree| {
            tree.upsert_whitespace_before(node, &text);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn a_blank_line_is_not_added_between_locked_lines() {
        let source = "val a = 1\nfun b() =\n    2\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
    }

    #[test]
    fn a_blank_line_is_added_next_to_a_changed_line() {
        let source = "val a = 1\nfun b() =\n    2\n";
        for changed in [1, 2] {
            assert_eq!(
                format_line(ENTRY, source, changed),
                "val a = 1\n\nfun b() =\n    2\n"
            );
        }
    }
}
