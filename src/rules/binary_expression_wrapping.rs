//! ktlint's `binary-expression-wrapping`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("binary-expression-wrapping"),
    create: || Box::new(BinaryExpressionWrapping),
};

struct BinaryExpressionWrapping;

/// The line of `node` without its trailing comment.
fn code_line(tree: &Tree, node: NodeId) -> Vec<NodeId> {
    tree.leaves_on_line(node)
        .into_iter()
        .take_while(|&n| {
            let before_comment = tree.is_white_space_without_newline(n)
                && tree.is_kind(tree.next_leaf(n), EOL_COMMENT);
            !before_comment && tree.kind(n) != EOL_COMMENT
        })
        .collect()
}

/// Whether the line up to the end of `node` is too long.
fn ends_too_far(tree: &Tree, node: NodeId, max_line_length: usize) -> bool {
    let last = tree.last_leaf_or_self(node);
    let line: Vec<NodeId> = code_line(tree, node)
        .into_iter()
        .take_while(|&n| tree.prev_leaf(n) != Some(last))
        .collect();
    tree.line_length(&line) > max_line_length
}

fn newline_before(node: NodeId, message: &str, indent: &IndentConfig, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let text = indent.child_indent_of(tree, node);
    let at = tree.start_offset(node);
    let _ = cx.fix(at, message, |tree| {
        tree.upsert_whitespace_before(node, &text);
    });
}

fn visit_call(call: NodeId, expression: NodeId, indent: &IndentConfig, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let Some(literal) = tree
        .child_of_kind(call, LAMBDA_ARGUMENT)
        .and_then(|n| tree.child_of_kind(n, LAMBDA_EXPRESSION))
        .and_then(|n| tree.child_of_kind(n, FUNCTION_LITERAL))
    else {
        return;
    };
    if let Some(open) = tree.child_of_kind(literal, LBRACE) {
        let text = indent.child_indent_of(tree, literal);
        let at = tree.start_offset(open) + 1;
        let _ = cx.fix(at, "Newline expected after '{'", |tree| {
            tree.upsert_whitespace_after(open, &text);
        });
    }
    let tree = cx.tree();
    if let Some(close) = tree.child_of_kind(literal, RBRACE) {
        let parent = tree.parent(expression).unwrap_or(expression);
        let text = indent.sibling_indent_of(tree, parent);
        let at = tree.start_offset(close);
        let _ = cx.fix(at, "Newline expected before '}'", |tree| {
            tree.upsert_whitespace_before(close, &text);
        });
    }
}

fn visit_operator(reference: NodeId, indent: &IndentConfig, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    if tree.is_newline_space(tree.next_sibling(reference))
        || tree.parent_kind(reference) != Some(BINARY_EXPRESSION)
        || tree
            .find_parent(reference, LONG_STRING_TEMPLATE_ENTRY)
            .is_some()
    {
        return;
    }
    let text = indent.child_indent_of(tree, reference);
    if tree.is_kind(tree.first_child(reference), ELVIS) {
        let wrapped = tree
            .prev_leaf_where(reference, |n| tree.is_white_space(n))
            .is_some_and(|n| tree.is_white_space_with_newline(n));
        if !wrapped {
            let at = tree.start_offset(reference);
            let message = "Line is exceeding max line length. Break line before '?:'";
            let _ = cx.fix(at, message, |tree| {
                tree.upsert_whitespace_before(reference, &text);
            });
        }
    } else if let Some(next) = tree.next_sibling(reference) {
        let at = tree.start_offset(next);
        let message = format!(
            "Line is exceeding max line length. Break line after '{}' in binary expression",
            tree.text(reference)
        );
        let _ = cx.fix(at, message, |tree| {
            tree.upsert_whitespace_before(next, &text);
        });
    }
}

impl Rule for BinaryExpressionWrapping {
    fn interests(&self) -> KindSet {
        KindSet::new(&[BINARY_EXPRESSION])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        let max = cx.max_line_length();
        let tree = cx.tree();
        let after_assignment = matches!(tree.parent_kind(node), Some(PROPERTY | FUN))
            && tree
                .prev_siblings(node)
                .find(|&n| tree.kind(n) == EQ)
                .is_some_and(|equal| {
                    !tree.has_newline_in_closed_range(equal, tree.first_leaf_or_self(node))
                });
        if after_assignment && max < tree.line_length(&code_line(tree, node)) {
            let message =
                "Line is exceeding max line length. Break line between assignment and expression";
            newline_before(node, message, &indent, cx);
        }
        let tree = cx.tree();
        if tree.parent_kind(node) == Some(VALUE_ARGUMENT)
            && !tree.is_newline_space(tree.prev_leaf(node))
            && ends_too_far(tree, node, max)
        {
            let message = "Line is exceeding max line length. Break line before expression";
            newline_before(node, message, &indent, cx);
        }
        let tree = cx.tree();
        let call = tree
            .children(node)
            .find(|&n| !tree.is_leaf(n) || !tree.is_code(n))
            .filter(|&n| tree.kind(n) == CALL_EXPRESSION && ends_too_far(tree, n, max));
        if let Some(call) = call
            && tree.parent_kind(call) == Some(BINARY_EXPRESSION)
        {
            visit_call(call, node, &indent, cx);
        }
        let tree = cx.tree();
        let long_condition = tree
            .parent(node)
            .filter(|&p| tree.kind(p) == CONDITION)
            .and_then(|p| {
                let last = tree.last_leaf_or_self(p);
                tree.next_leaf_where(last, |n| tree.is_white_space_with_newline(n))
            })
            .and_then(|n| tree.prev_leaf(n))
            .is_some_and(|n| ends_too_far(tree, n, max));
        let long = tree
            .last_child(node)
            .is_some_and(|n| ends_too_far(tree, n, max));
        if (long || long_condition)
            && let Some(reference) = tree.child_of_kind(node, OPERATION_REFERENCE)
        {
            visit_operator(reference, &indent, cx);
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
        let source = format!("val b = {long} + 1\nval c = 2\n");
        assert_eq!(format_line(ENTRY, &source, 2), source);
    }
}
