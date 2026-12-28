//! ktlint's `when-entry-bracing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("when-entry-bracing").official_code_style_only(),
    create: || Box::new(WhenEntryBracing),
};

struct WhenEntryBracing;

fn after_arrow(tree: &Tree, entry: NodeId) -> impl Iterator<Item = NodeId> + '_ {
    tree.child_of_kind(entry, ARROW)
        .into_iter()
        .flat_map(|arrow| tree.next_siblings(arrow))
}

fn has_block(tree: &Tree, entry: NodeId) -> bool {
    after_arrow(tree, entry).any(|n| tree.kind(n) == BLOCK)
}

fn surround_with_braces(tree: &mut Tree, entry: NodeId, arrow: NodeId, indent: &IndentConfig) {
    let closing_indent = indent.parent_indent_of(tree, arrow);
    let body_indent = indent.child_indent_of(tree, arrow);
    let rest: Vec<NodeId> = tree.next_siblings(arrow).collect();
    let open = tree.new_leaf(LBRACE, "{");
    let first_space = tree.new_leaf(WHITE_SPACE, &body_indent);
    let block = tree.new_composite(BLOCK, &[open, first_space]);
    let mut leading = true;
    for node in rest {
        leading = leading && tree.is_white_space(node);
        if leading {
            tree.remove(node);
        } else {
            tree.insert(block, node, None);
        }
    }
    let last_space = tree.new_leaf(WHITE_SPACE, &closing_indent);
    tree.insert(block, last_space, None);
    let close = tree.new_leaf(RBRACE, "}");
    tree.insert(block, close, None);
    let space = tree.new_leaf(WHITE_SPACE, " ");
    tree.insert(entry, space, None);
    tree.insert(entry, block, None);
}

impl Rule for WhenEntryBracing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[WHEN])
    }

    fn before_children(&mut self, when: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        let tree = cx.tree();
        let entries: Vec<NodeId> = tree
            .children(when)
            .filter(|&n| tree.kind(n) == WHEN_ENTRY)
            .collect();
        let braces_wanted = entries.iter().any(|&entry| {
            has_block(tree, entry)
                || after_arrow(tree, entry).any(|n| tree.is_white_space_with_newline(n))
        });
        if !braces_wanted {
            return;
        }
        for entry in entries {
            let tree = cx.tree();
            if has_block(tree, entry) {
                continue;
            }
            let Some(arrow) = tree.child_of_kind(entry, ARROW) else {
                continue;
            };
            let body = tree
                .next_siblings(arrow)
                .find(|&n| !tree.is_white_space(n))
                .unwrap_or(arrow);
            let at = tree.start_offset(body);
            let message = "Body of when entry should be surrounded by braces if any when entry \
                           body is surrounded by braces or has a multiline body";
            let _ = cx.fix(at, message, |tree| {
                surround_with_braces(tree, entry, arrow, &indent);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn bracing_a_locked_line_is_skipped() {
        let source = "val a =\n    when (b) {\n        1 -> {\n            c\n        }\n        else -> d\n    }\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
    }
}
