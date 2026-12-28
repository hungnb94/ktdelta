//! ktlint's `no-blank-line-before-rbrace`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("no-blank-line-before-rbrace"),
    create: || Box::new(NoBlankLineBeforeRbrace),
};

struct NoBlankLineBeforeRbrace;

impl Rule for NoBlankLineBeforeRbrace {
    fn interests(&self) -> KindSet {
        KindSet::new(&[WHITE_SPACE])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if !tree.is_white_space_with_newline(node) || !tree.is_kind(tree.next_leaf(node), RBRACE) {
            return;
        }
        let text = tree.text(node).into_owned();
        let split: Vec<&str> = text.split('\n').collect();
        if split.len() > 2 {
            let at = tree.start_offset(node) + split[0].len() + split[1].len() + 1;
            let new = format!("{}\n{}", split[0], split[split.len() - 1]);
            let _ = cx.fix(at, "Unexpected blank line(s) before \"}\"", |tree| {
                tree.replace_text(node, &new);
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
        let source = "fun a() {\n    b()\n\n}\n";
        assert_eq!(format_line(ENTRY, source, 2), source);
        assert_eq!(format_line(ENTRY, source, 3), "fun a() {\n    b()\n}\n");
    }
}
