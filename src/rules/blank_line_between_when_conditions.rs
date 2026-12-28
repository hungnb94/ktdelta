//! ktlint's `blank-line-between-when-conditions`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("blank-line-between-when-conditions"),
    create: || Box::new(BlankLineBetweenWhenConditions),
};

struct BlankLineBetweenWhenConditions;

fn space_before_entry(tree: &Tree, entry: NodeId) -> Option<NodeId> {
    let previous = tree.prev_code_sibling(entry)?;
    let last = tree.last_leaf_or_self(previous);
    tree.next_leaf_where(last, |n| tree.is_white_space(n))
}

fn is_multiline_or_commented(tree: &Tree, entry: NodeId) -> bool {
    tree.text_contains(entry, '\n')
        || tree
            .prev_siblings(entry)
            .find(|&n| !tree.is_white_space(n))
            .is_some_and(|n| tree.is_part_of_comment(n))
}

impl Rule for BlankLineBetweenWhenConditions {
    fn interests(&self) -> KindSet {
        KindSet::new(&[WHEN])
    }

    fn before_children(&mut self, when: NodeId, cx: &mut RuleContext<'_>) {
        let wanted = cx.config().line_break_after_multiline_when_entry;
        let tree = cx.tree();
        let entries: Vec<NodeId> = tree
            .children(when)
            .filter(|&n| tree.kind(n) == WHEN_ENTRY)
            .collect();
        let add = wanted && entries.iter().any(|&n| is_multiline_or_commented(tree, n));
        for &entry in entries.iter().skip(1) {
            let tree = cx.tree();
            let Some(space) = space_before_entry(tree, entry) else {
                continue;
            };
            let blank = tree.text(space).matches('\n').count() > 1;
            if blank == add {
                continue;
            }
            let text = format!("\n{}", tree.indent_without_newline(entry));
            let at = tree.start_offset(space) + 1;
            let (message, text) = if add {
                (
                    "Add a blank line between all when-conditions in case at least one multiline \
                     when-condition is found in the statement",
                    format!("\n{text}"),
                )
            } else {
                (
                    "Unexpected blank lines between when-condition if all when-conditions are \
                     single lines",
                    text,
                )
            };
            let _ = cx.fix(at, message, |tree| {
                tree.upsert_whitespace_before(space, &text);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn a_locked_blank_line_stays() {
        let source = "val a = when (b) {\n    1 -> 2\n\n    else -> 3\n}\n";
        assert_eq!(format_line(ENTRY, source, 2), source);
        assert_eq!(
            format_line(ENTRY, source, 3),
            "val a = when (b) {\n    1 -> 2\n    else -> 3\n}\n"
        );
    }
}
