//! ktlint's `multiline-loop`.

use super::braces::{space_after_block, wrap_in_block};
use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("multiline-loop"),
    create: || Box::new(MultilineLoop),
};

struct MultilineLoop;

impl Rule for MultilineLoop {
    fn interests(&self) -> KindSet {
        KindSet::new(&[BODY])
    }

    fn before_children(&mut self, body: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        let tree = cx.tree();
        let Some(first) = tree.first_child(body).filter(|&n| tree.kind(n) != BLOCK) else {
            return;
        };
        if !tree
            .parent(body)
            .is_some_and(|p| tree.text_contains(p, '\n'))
        {
            return;
        }
        let at = tree.start_offset(first);
        let _ = cx.fix(at, "Missing { ... }", |tree| {
            wrap_in_block(tree, body, KindSet::new(&[RPAR, DO_KEYWORD]), &indent);
            space_after_block(tree, body);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn bracing_a_locked_line_is_skipped() {
        let source = "fun a() {\n    while (b)\n        c()\n}\n";
        assert_eq!(format_line(ENTRY, source, 2), source);
    }
}
