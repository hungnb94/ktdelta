//! ktlint's `block-comment-initial-star-alignment`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta, RunAfter};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("block-comment-initial-star-alignment")
        .run_after(const { &[RunAfter::regardless("indent")] }),
    create: || Box::new(BlockCommentInitialStarAlignment),
};

struct BlockCommentInitialStarAlignment;

/// The indent and `*` of a continuation line, and what follows them.
fn split_star(line: &str) -> Option<(&str, &str)> {
    let after_indent = line.trim_start_matches(['\t', ' ']);
    let indent = line.len() - after_indent.len();
    (indent > 0 && after_indent.starts_with('*')).then(|| line.split_at(indent + 1))
}

impl Rule for BlockCommentInitialStarAlignment {
    fn interests(&self) -> KindSet {
        KindSet::new(&[BLOCK_COMMENT])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if tree.kind(node) != BLOCK_COMMENT {
            return;
        }
        let expected = format!("{} *", tree.indent_without_newline(node));
        let text = tree.text(node).into_owned();
        let mut offset = tree.start_offset(node);
        let mut first_wrong = None;
        let lines: Vec<String> = text
            .split('\n')
            .map(|line| {
                let start = offset;
                offset += line.len() + 1;
                match split_star(line) {
                    Some((prefix, content)) if prefix != expected => {
                        first_wrong.get_or_insert(start + prefix.len());
                        format!("{expected}{content}")
                    }
                    _ => line.to_string(),
                }
            })
            .collect();
        if let Some(at) = first_wrong {
            let new = lines.join("\n");
            let message = "Initial star should align with start of block comment";
            let _ = cx.fix(at, message, |tree| tree.replace_text(node, &new));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn a_comment_with_a_locked_wrong_line_is_skipped() {
        let source = "/*\n  * a\n   * b\n */\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
    }
}
