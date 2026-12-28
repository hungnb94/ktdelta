//! ktlint's `parameter-wrapping`.

use super::line_wrapping::{length_until, line_start, newline_after, newline_before};
use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree, utf16_len};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("parameter-wrapping"),
    create: || Box::new(ParameterWrapping),
};

struct ParameterWrapping;

fn or_trailing_comma(tree: &Tree, node: NodeId) -> NodeId {
    tree.next_code_leaf(tree.last_leaf_or_self(node))
        .filter(|&n| tree.kind(n) == COMMA)
        .unwrap_or(node)
}

impl Rule for ParameterWrapping {
    fn interests(&self) -> KindSet {
        KindSet::new(&[VALUE_PARAMETER])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        let max_line_length = cx.max_line_length();
        let tree = cx.tree();
        let base = utf16_len(&tree.indent_without_newline(node));
        let from = line_start(tree, node);
        let too_long = |to: NodeId| base + length_until(tree, from, to) > max_line_length;
        if let Some(colon) = tree.child_of_kind(node, COLON)
            && too_long(colon)
        {
            newline_after(colon, &indent, cx);
        } else if let Some(reference) = tree.child_of_kind(node, TYPE_REFERENCE)
            && too_long(or_trailing_comma(tree, reference))
        {
            let text = tree.indent(reference);
            newline_before(reference, &text, cx);
        } else if let Some(equal) = tree.child_of_kind(node, EQ)
            && too_long(or_trailing_comma(tree, equal))
        {
            newline_after(equal, &indent, cx);
        } else if let Some(call) = tree.child_of_kind(node, CALL_EXPRESSION)
            && too_long(or_trailing_comma(tree, call))
        {
            let text = tree.indent(call);
            newline_before(call, &text, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn splitting_a_locked_line_is_skipped() {
        let long = "a".repeat(140);
        let source = format!("fun b(\n    {long}: Int,\n) = 1\n");
        assert_eq!(format_line(ENTRY, &source, 1), source);
    }
}
