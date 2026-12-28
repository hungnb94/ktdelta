//! ktlint's `no-multi-spaces`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("no-multi-spaces"),
    create: || Box::new(NoMultiSpaces),
};

struct NoMultiSpaces;

impl Rule for NoMultiSpaces {
    fn interests(&self) -> KindSet {
        KindSet::new(&[WHITE_SPACE])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let aligned_kdoc_tag = tree.is_kind(tree.prev_sibling(node), KDOC_MARKDOWN_LINK)
            && tree.parent_kind(node) == Some(KDOC_TAG);
        if !tree.is_white_space(node) || aligned_kdoc_tag {
            return;
        }
        let text = tree.text(node).into_owned();
        let before_indent = text.find('\n').unwrap_or(text.len());
        if before_indent > 1 {
            let new = format!(" {}", &text[before_indent..]);
            let at = tree.start_offset(node) + 1;
            let _ = cx.fix(at, "Unnecessary long whitespace", |tree| {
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
    fn only_the_changed_line_is_fixed() {
        assert_eq!(
            format_line(ENTRY, "val a  = 1\nval b  = 2\n", 2),
            "val a  = 1\nval b = 2\n"
        );
    }
}
