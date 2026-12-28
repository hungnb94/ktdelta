//! ktlint's `final-newline`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("final-newline"),
    create: || Box::new(FinalNewline),
};

struct FinalNewline;

impl Rule for FinalNewline {
    fn interests(&self) -> KindSet {
        KindSet::new(&[FILE])
    }

    fn before_children(&mut self, root: NodeId, cx: &mut RuleContext<'_>) {
        let wanted = cx.config().insert_final_newline;
        let tree = cx.tree();
        let length = tree.text_len(root);
        cx.stop_traversal();
        if length == 0 {
            return;
        }
        let tree = cx.tree();
        let last = tree.last_leaf_or_self(root);
        if wanted && !tree.is_white_space_with_newline(last) {
            let _ = cx.fix(length - 1, "File must end with a newline (\\n)", |tree| {
                let newline = tree.new_leaf(WHITE_SPACE, "\n");
                tree.insert(root, newline, None);
            });
        } else if !wanted && tree.is_white_space_with_newline(last) {
            let at = tree.start_offset(last);
            let message = "Redundant newline (\\n) at the end of file";
            let _ = cx.fix(at, message, |tree| tree.remove(last));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn a_locked_last_line_gets_no_newline() {
        assert_eq!(
            format_line(ENTRY, "val a = 1\nval b = 2", 1),
            "val a = 1\nval b = 2"
        );
        assert_eq!(
            format_line(ENTRY, "val a = 1\nval b = 2", 2),
            "val a = 1\nval b = 2\n"
        );
    }
}
