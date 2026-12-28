//! ktlint's `comment-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("comment-spacing"),
    create: || Box::new(CommentSpacing),
};

struct CommentSpacing;

impl Rule for CommentSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[EOL_COMMENT])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if tree
            .prev_leaf(node)
            .is_some_and(|n| !tree.is_white_space(n))
        {
            let at = tree.start_offset(node);
            let _ = cx.fix(at, "Missing space before //", |tree| {
                tree.upsert_whitespace_before(node, " ");
            });
        }
        let tree = cx.tree();
        let text = tree.text(node).into_owned();
        let allowed = [
            "// ",
            "//noinspection",
            "//region",
            "//endregion",
            "//language=",
        ];
        if text.len() != 2 && !allowed.iter().any(|prefix| text.starts_with(prefix)) {
            let at = tree.start_offset(node);
            let new = format!("// {}", text.strip_prefix("//").unwrap_or(&text));
            let _ = cx.fix(at, "Missing space after //", |tree| {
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
        assert_eq!(format_line(ENTRY, "//a\n//b\n", 2), "//a\n// b\n");
    }
}
