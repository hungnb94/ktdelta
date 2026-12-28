//! ktlint's `curly-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("curly-spacing"),
    create: || Box::new(CurlySpacing),
};

/// Tokens a closing brace is not separated from.
const GLUED_AFTER_BRACE: KindSet = KindSet::new(&[
    DOT,
    COMMA,
    RBRACKET,
    RPAR,
    SEMICOLON,
    SAFE_ACCESS,
    EXCLEXCL,
    LBRACKET,
    LPAR,
    COLONCOLON,
    RANGE,
    RANGE_UNTIL,
]);

struct CurlySpacing;

/// Puts a brace that starts a line behind the previous code, moving the
/// comments in between into the braces.
fn join_brace(tree: &mut Tree, brace: NodeId, newline: NodeId) {
    if tree
        .prev_leaf(newline)
        .is_some_and(|n| tree.is_part_of_comment(n))
    {
        let mut first = newline;
        while let Some(previous) = tree.prev_leaf(first)
            && !tree.is_code(previous)
        {
            first = previous;
        }
        let moved: Vec<NodeId> = std::iter::successors(Some(first), |&n| tree.next_sibling(n))
            .take_while(|&n| n != newline)
            .collect();
        let anchor = tree.next_sibling(brace);
        if let Some(parent) = tree.parent(brace) {
            for node in moved {
                tree.insert(parent, node, anchor);
            }
        }
    }
    tree.replace_text(newline, " ");
}

impl Rule for CurlySpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[LBRACE, RBRACE])
    }

    fn before_first_node(&mut self, cx: &mut RuleContext<'_>) {
        if cx.config().indent_config().disabled() {
            cx.stop_traversal();
        }
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if tree.is_part_of_string(node) {
            return;
        }
        let previous = tree.prev_leaf(node);
        let next = tree.next_leaf(node);
        let text = tree.text(node).into_owned();
        let at = tree.start_offset(node);
        let space_before;
        let space_after;
        if tree.kind(node) == LBRACE {
            let in_lambda = tree.parent_kind(node) == Some(LAMBDA_EXPRESSION)
                || tree.parent(node).and_then(|p| tree.parent_kind(p)) == Some(LAMBDA_EXPRESSION);
            space_before = tree.is_kind(previous, WHITE_SPACE)
                || tree.is_kind(previous, AT)
                || ((tree.is_kind(previous, LPAR) || tree.is_kind(previous, LBRACKET))
                    && in_lambda);
            space_after = tree.is_kind(next, WHITE_SPACE) || tree.is_kind(next, RBRACE);
            if let Some(space) = previous
                && tree.is_white_space_without_newline(space)
                && tree
                    .prev_leaf(space)
                    .is_some_and(|n| matches!(tree.kind(n), LPAR | AT))
            {
                let message = format!("Unexpected space before \"{text}\"");
                let _ = cx.fix(at, message, |tree| tree.remove(space));
            }
            let tree = cx.tree();
            if let Some(space) = previous
                && tree.is_white_space_with_newline(space)
                && matches!(tree.parent_kind(node), Some(CLASS_BODY | BLOCK))
            {
                let message = format!("Unexpected newline before \"{text}\"");
                let _ = cx.fix(at, message, |tree| join_brace(tree, node, space));
            }
        } else {
            space_before =
                tree.is_kind(previous, WHITE_SPACE) || tree.is_kind(previous, LBRACE);
            space_after = next.is_none_or(|n| {
                tree.kind(n) == WHITE_SPACE || GLUED_AFTER_BRACE.contains(tree.kind(n))
            });
            if let Some(space) = next
                && tree.is_white_space_without_newline(space)
                && tree
                    .next_leaf(space)
                    .is_some_and(|n| GLUED_AFTER_BRACE.contains(tree.kind(n)))
            {
                let message = format!("Unexpected space after \"{text}\"");
                let _ = cx.fix(at, message, |tree| tree.remove(space));
            }
        }
        if !space_before && !space_after {
            let message = format!("Missing spacing around \"{text}\"");
            let _ = cx.fix(at, message, |tree| {
                tree.upsert_whitespace_before(node, " ");
                tree.upsert_whitespace_after(node, " ");
            });
        } else if !space_before {
            let message = format!("Missing spacing before \"{text}\"");
            let _ = cx.fix(at, message, |tree| tree.upsert_whitespace_before(node, " "));
        } else if !space_after {
            let message = format!("Missing spacing after \"{text}\"");
            let _ = cx.fix(at + 1, message, |tree| {
                tree.upsert_whitespace_after(node, " ");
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
            format_line(ENTRY, "val a = run{1}\nval b = run{1}\n", 2),
            "val a = run{1}\nval b = run { 1 }\n"
        );
    }

    #[test]
    fn joining_the_brace_with_a_locked_line_is_skipped() {
        let source = "class A\n{\n}\n";
        assert_eq!(format_line(ENTRY, source, 2), source);
    }
}
