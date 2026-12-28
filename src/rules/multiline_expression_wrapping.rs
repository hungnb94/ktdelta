//! ktlint's `multiline-expression-wrapping`.

use crate::editorconfig::BodyExpressionWrapping;
use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("multiline-expression-wrapping").official_code_style_only(),
    create: || Box::new(MultilineExpressionWrapping),
};

struct MultilineExpressionWrapping;

const CHAINABLE: KindSet = KindSet::new(&[
    ARRAY_ACCESS_EXPRESSION,
    BINARY_WITH_TYPE,
    CALL_EXPRESSION,
    DOT_QUALIFIED_EXPRESSION,
    IF,
    IS_EXPRESSION,
    OBJECT_LITERAL,
    PREFIX_EXPRESSION,
    POSTFIX_EXPRESSION,
    REFERENCE_EXPRESSION,
    SAFE_ACCESS_EXPRESSION,
    TRY,
    WHEN,
]);

fn spans_lines(tree: &Tree, node: NodeId) -> bool {
    let first = tree.first_leaf_or_self(node);
    let last = tree.last_leaf_or_self(node);
    std::iter::once(first)
        .chain(tree.leaves_forward(first))
        .take_while(|&n| n != last)
        .any(|n| {
            tree.is_white_space_with_newline(n)
                || (tree.kind(n) == REGULAR_STRING_PART && tree.text(n).starts_with('\n'))
        })
}

fn is_assigned_value(tree: &Tree, node: NodeId, default_body_wrapping: bool) -> bool {
    let Some(operator) = tree
        .prev_code_sibling(node)
        .filter(|&n| matches!(tree.kind(n), EQ | OPERATION_REFERENCE))
    else {
        return false;
    };
    let in_function = tree.parent_kind(operator) == Some(FUN);
    let elvis = tree.kind(operator) == OPERATION_REFERENCE
        && tree.is_kind(tree.first_child(operator), ELVIS);
    let after_wrapped_parameters = in_function
        && tree
            .prev_code_leaf(operator)
            .filter(|&n| tree.kind(n) == RPAR)
            .is_some_and(|n| tree.is_newline_space(tree.prev_leaf(n)));
    !(default_body_wrapping && in_function) && !elvis && !after_wrapped_parameters
}

fn is_in_wrapping_position(tree: &Tree, node: NodeId, default_body_wrapping: bool) -> bool {
    let lambda_body = tree.parent(node).is_some_and(|block| {
        tree.kind(block) == BLOCK
            && tree.first_child(block) == Some(node)
            && tree.parent(block).is_some_and(|literal| {
                tree.kind(literal) == FUNCTION_LITERAL
                    && tree.parent_kind(literal) == Some(LAMBDA_EXPRESSION)
            })
    });
    is_assigned_value(tree, node, default_body_wrapping)
        || lambda_body
        || tree.parent_kind(node) == Some(VALUE_ARGUMENT)
        || tree
            .prev_code_leaf(node)
            .is_some_and(|n| tree.kind(n) == ARROW)
}

/// Puts `node` and whatever follows it on the same line on new lines.
fn wrap(tree: &mut Tree, node: NodeId, indent: &IndentConfig) {
    let text = indent.sibling_indent_of(tree, node);
    tree.upsert_whitespace_before(node, &text);
    let last = tree.last_leaf_or_self(node);
    let Some(following) = tree
        .next_leaf_where(last, |n| {
            !tree.is_white_space_without_newline(n) && !tree.is_part_of_comment(n)
        })
        .filter(|&n| !tree.is_white_space_with_newline(n))
    else {
        return;
    };
    if tree.parent_kind(following) == Some(OPERATION_REFERENCE) {
        return;
    }
    let list_comma = tree.kind(following) == COMMA
        && matches!(
            tree.parent_kind(following),
            Some(VALUE_ARGUMENT_LIST | VALUE_PARAMETER_LIST)
        );
    let target = if list_comma {
        tree.next_leaf(following)
    } else {
        Some(following)
    };
    if let Some(target) = target {
        let text = indent.sibling_indent_of(tree, node);
        tree.upsert_whitespace_before(target, &text);
    }
}

impl Rule for MultilineExpressionWrapping {
    fn interests(&self) -> KindSet {
        CHAINABLE.union(KindSet::new(&[BINARY_EXPRESSION]))
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        let default_body_wrapping = cx.config().function_signature_body_expression_wrapping
            == BodyExpressionWrapping::Default;
        let tree = cx.tree();
        let applies = if tree.kind(node) == BINARY_EXPRESSION {
            tree.parent_kind(node) != Some(BINARY_EXPRESSION)
        } else {
            let spread = tree
                .prev_code_leaf(node)
                .is_some_and(|n| tree.kind(n) == MUL)
                && tree.parent_kind(node) == Some(VALUE_ARGUMENT);
            let right_side = tree.parent_kind(node) == Some(BINARY_EXPRESSION)
                && tree.is_after_code_sibling(node, OPERATION_REFERENCE);
            !spread
                && (!tree
                    .parent_kind(node)
                    .is_some_and(|k| CHAINABLE.contains(k))
                    || right_side)
        };
        if !applies
            || !spans_lines(tree, node)
            || !is_in_wrapping_position(tree, node, default_body_wrapping)
        {
            return;
        }
        if tree
            .prev_leaf_where(node, |n| !tree.is_part_of_comment(n))
            .is_some_and(|n| tree.is_white_space_with_newline(n))
        {
            return;
        }
        let at = tree.start_offset(node);
        let message = "A multiline expression should start on a new line";
        let _ = cx.fix(at, message, |tree| wrap(tree, node, &indent));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn splitting_a_locked_line_is_skipped() {
        let source = "val a = foo(\n    1,\n)\n";
        assert_eq!(format_line(ENTRY, source, 2), source);
    }
}
