//! ktlint's `no-empty-first-line-in-class-body`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("no-empty-first-line-in-class-body").official_code_style_only(),
    create: || Box::new(NoEmptyFirstClassLine),
};

struct NoEmptyFirstClassLine;

impl Rule for NoEmptyFirstClassLine {
    fn interests(&self) -> KindSet {
        KindSet::new(&[CLASS_BODY])
    }

    fn before_children(&mut self, body: NodeId, cx: &mut RuleContext<'_>) {
        let indent_config = cx.config().indent_config();
        let tree = cx.tree();
        let Some(space) = tree
            .first_child(body)
            .and_then(|brace| tree.next_leaf(brace))
            .filter(|&n| tree.is_white_space_with_newline(n))
        else {
            return;
        };
        if tree.text(space).matches('\n').count() > 1 {
            let new = indent_config.child_indent_of(tree, body);
            let at = tree.start_offset(space) + 1;
            let message = "Class body should not start with blank line";
            let _ = cx.fix(at, message, |tree| tree.replace_text(space, &new));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn a_locked_blank_line_stays() {
        let source = "class A {\n\n    val a = 1\n}\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
        assert_eq!(
            format_line(ENTRY, source, 2),
            "class A {\n    val a = 1\n}\n"
        );
    }
}
