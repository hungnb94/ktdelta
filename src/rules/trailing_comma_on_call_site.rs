//! ktlint's `trailing-comma-on-call-site`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta, RunAfter};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("trailing-comma-on-call-site")
        .run_after(const { &[RunAfter::only_when_enabled("wrapping")] })
        .run_as_late_as_possible(),
    create: || Box::new(TrailingCommaOnCallSite::default()),
};

#[derive(Default)]
struct TrailingCommaOnCallSite {
    allow: bool,
}

/// The comma that ends the list whose last leaf is `leaf`.
pub(super) fn trailing_comma(tree: &Tree, leaf: NodeId) -> Option<NodeId> {
    let code = if tree.is_code(leaf) {
        Some(leaf)
    } else {
        tree.prev_code_leaf(leaf)
    };
    code.filter(|&n| tree.kind(n) == COMMA)
}

fn is_multiline(tree: &Tree, node: NodeId) -> bool {
    if tree.kind(node) != VALUE_ARGUMENT_LIST {
        return tree.text_contains(node, '\n');
    }
    tree.child_of_kind(node, VALUE_ARGUMENT)
        .is_some_and(|first| {
            tree.next_siblings(first)
                .any(|n| tree.is_white_space_with_newline(n))
        })
}

impl TrailingCommaOnCallSite {
    fn visit_list(&self, list: NodeId, closing: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let comma = tree
            .prev_leaf(closing)
            .and_then(|n| trailing_comma(tree, n));
        let multiline = is_multiline(tree, list);
        match comma {
            Some(comma) if !multiline || !self.allow => {
                let at = tree.start_offset(comma);
                let message = format!(
                    "Unnecessary trailing comma before \"{}\"",
                    tree.text(closing)
                );
                let _ = cx.fix(at, message, |tree| tree.remove(comma));
            }
            None if multiline && self.allow => {
                let Some(previous) = tree.prev_code_leaf(closing) else {
                    return;
                };
                let Some(before) = tree
                    .prev_code_sibling(closing)
                    .and_then(|n| tree.next_sibling(n))
                else {
                    return;
                };
                let at = tree.end_offset(previous);
                let message =
                    format!("Missing trailing comma before \"{}\"", tree.text(closing));
                let _ = cx.fix(at, message, |tree| {
                    let comma = tree.new_leaf(COMMA, ",");
                    tree.insert_before(before, comma);
                });
            }
            _ => {}
        }
    }
}

impl Rule for TrailingCommaOnCallSite {
    fn interests(&self) -> KindSet {
        KindSet::new(&[
            COLLECTION_LITERAL_EXPRESSION,
            INDICES,
            TYPE_ARGUMENT_LIST,
            VALUE_ARGUMENT_LIST,
        ])
    }

    fn before_first_node(&mut self, cx: &mut RuleContext<'_>) {
        self.allow = cx.config().allow_trailing_comma_on_call_site;
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let last = |kind| tree.children(node).filter(|&n| tree.kind(n) == kind).last();
        let closing = match tree.kind(node) {
            COLLECTION_LITERAL_EXPRESSION | INDICES => last(RBRACKET),
            TYPE_ARGUMENT_LIST => tree.child_of_kind(node, GT),
            VALUE_ARGUMENT_LIST if tree.parent_kind(node) != Some(FUNCTION_LITERAL) => last(RPAR),
            _ => None,
        };
        if let Some(closing) = closing {
            self.visit_list(node, closing, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn a_comma_for_a_locked_line_is_not_added() {
        let source = "val x =\n    foo(\n        a\n    )\n";
        assert_eq!(format_line(ENTRY, source, 1), source);
    }
}
