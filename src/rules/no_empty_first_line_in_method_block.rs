//! ktlint's `no-empty-first-line-in-method-block`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("no-empty-first-line-in-method-block"),
    create: || Box::new(NoEmptyFirstMethodLine),
};

struct NoEmptyFirstMethodLine;

impl Rule for NoEmptyFirstMethodLine {
    fn interests(&self) -> KindSet {
        KindSet::new(&[WHITE_SPACE])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if !tree.is_white_space_with_newline(node)
            || !tree.is_kind(tree.prev_leaf(node), LBRACE)
            || !tree.is_part_of(node, FUN)
            || tree.parent_kind(node) == Some(CLASS_BODY)
        {
            return;
        }
        let text = tree.text(node).into_owned();
        let split: Vec<&str> = text.split('\n').collect();
        if split.len() > 2 {
            let new = format!("{}\n{}", split[0], split[split.len() - 1]);
            let at = tree.start_offset(node) + 1;
            let message = "First line in a method block should not be empty";
            let _ = cx.fix(at, message, |tree| tree.replace_text(node, &new));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn a_locked_blank_line_stays() {
        let source = "fun a() {\n\n    b()\n}\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
        assert_eq!(format_line(ENTRY, source, 2), "fun a() {\n    b()\n}\n");
    }
}
