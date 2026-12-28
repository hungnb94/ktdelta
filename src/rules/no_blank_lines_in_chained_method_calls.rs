//! ktlint's `no-blank-lines-in-chained-method-calls`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("no-blank-lines-in-chained-method-calls"),
    create: || Box::new(NoBlankLinesInChain),
};

struct NoBlankLinesInChain;

impl Rule for NoBlankLinesInChain {
    fn interests(&self) -> KindSet {
        KindSet::new(&[WHITE_SPACE])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if !tree.is_white_space(node) || tree.parent_kind(node) != Some(DOT_QUALIFIED_EXPRESSION) {
            return;
        }
        let text = tree.text(node).into_owned();
        if let Some(rest) = text.split("\n\n").nth(1) {
            let new = format!("\n{rest}");
            let at = tree.start_offset(node) + 1;
            let _ = cx.fix(at, "Needless blank line(s)", |tree| {
                tree.replace_text(node, &new)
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
        let source = "val a = b\n\n    .c()\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
        assert_eq!(format_line(ENTRY, source, 2), "val a = b\n    .c()\n");
    }
}
