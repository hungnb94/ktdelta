//! ktlint's `no-consecutive-blank-lines`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("no-consecutive-blank-lines"),
    create: || Box::new(NoConsecutiveBlankLines),
};

struct NoConsecutiveBlankLines;

impl Rule for NoConsecutiveBlankLines {
    fn interests(&self) -> KindSet {
        KindSet::new(&[WHITE_SPACE])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if !tree.is_white_space(node) || tree.prev_sibling(node).is_none() {
            return;
        }
        let text = tree.text(node).into_owned();
        let split: Vec<&str> = text.split('\n').collect();
        let newlines = split.len() - 1;
        if newlines < 2 {
            return;
        }
        let eof = tree.next_leaf(node).is_none();
        let before_constructor = tree.prev_code_leaf(node).is_some_and(|n| {
            tree.kind(n) == IDENTIFIER
                && tree.parent_kind(n) == Some(CLASS)
                && tree.is_kind(tree.next_sibling(node), PRIMARY_CONSTRUCTOR)
        });
        if newlines == 2 && !eof && !before_constructor {
            return;
        }
        let at = tree.start_offset(node)
            + split[0].len()
            + split[1].len()
            + if before_constructor { 1 } else { 2 };
        let blank = if eof || before_constructor { "" } else { "\n" };
        let new = format!("{}\n{blank}{}", split[0], split[newlines]);
        let _ = cx.fix(at, "Needless blank line(s)", |tree| {
            tree.replace_text(node, &new)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn locked_blank_lines_stay() {
        let source = "val a = 1\n\n\nval b = 2\n";
        assert_eq!(format_line(ENTRY, source, 1), source);
        assert_eq!(format_line(ENTRY, source, 3), "val a = 1\n\nval b = 2\n");
    }
}
