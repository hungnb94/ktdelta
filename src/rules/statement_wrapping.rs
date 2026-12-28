//! ktlint's `statement-wrapping`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("statement-wrapping"),
    create: || Box::new(StatementWrapping),
};

struct StatementWrapping;

fn is_single_line_lambda_with_one_statement(tree: &Tree, node: NodeId) -> bool {
    tree.kind(node) == FUNCTION_LITERAL
        && !tree.text_contains(node, '\n')
        && tree.child_of_kind(node, BLOCK).is_some_and(|block| {
            tree.children(block)
                .filter(|&n| !matches!(tree.kind(n), VALUE_PARAMETER_LIST | ARROW))
                .count()
                <= 1
        })
}

fn is_single_line_enum(tree: &Tree, node: NodeId) -> bool {
    if tree.kind(node) != CLASS || !tree.has_modifier(node, ENUM_KEYWORD) {
        return false;
    }
    let first = tree
        .child_of_kind(node, MODIFIER_LIST)
        .and_then(|list| {
            tree.children(list)
                .find(|&n| tree.kind(n) != ANNOTATION_ENTRY && !tree.is_white_space(n))
        })
        .map(|n| tree.first_leaf_or_self(n));
    first.is_some_and(|n| !tree.has_newline_in_closed_range(n, tree.last_leaf_or_self(node)))
}

fn visit_block(node: NodeId, indent: &IndentConfig, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let brace = tree.child_of_kind(node, LBRACE);
    let empty = brace
        .and_then(|n| tree.next_code_leaf(n))
        .is_some_and(|n| tree.kind(n) == RBRACE);
    if empty
        || is_single_line_lambda_with_one_statement(tree, node)
        || tree
            .parent(node)
            .is_some_and(|p| is_single_line_enum(tree, p))
    {
        return;
    }
    let Some(brace) = brace else {
        return;
    };
    let has_parameters = tree.kind(node) == FUNCTION_LITERAL
        && tree.child_of_kind(node, VALUE_PARAMETER_LIST).is_some();
    let opening = if has_parameters {
        tree.child_of_kind(node, ARROW)
    } else {
        Some(brace)
    };
    let Some(opening) = opening else {
        return;
    };
    if let Some(next) = tree.next_code_leaf(opening)
        && !tree.has_newline_in_closed_range(opening, next)
    {
        let base = if tree.kind(node) == WHEN {
            tree.indent(opening)
        } else {
            tree.indent(tree.parent(opening).unwrap_or(opening))
        };
        let text = base + indent.indent();
        let message = format!("Missing newline after '{}'", tree.text(opening));
        let at = tree.start_offset(next);
        let _ = cx.fix(at, message, |tree| {
            tree.upsert_whitespace_after(opening, &text);
        });
    }
    let tree = cx.tree();
    if let Some(closing) = tree.child_of_kind(node, RBRACE)
        && let Some(previous) = tree.prev_code_leaf(closing)
        && !tree.has_newline_in_closed_range(previous, closing)
    {
        let text = indent.parent_indent_of(tree, closing);
        let at = tree.start_offset(closing);
        let _ = cx.fix(at, "Missing newline before '}'", |tree| {
            tree.upsert_whitespace_before(closing, &text);
        });
    }
}

fn visit_semicolon(node: NodeId, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let (Some(previous), Some(next)) = (tree.prev_code_leaf(node), tree.next_code_leaf(node))
    else {
        return;
    };
    let after_enum_entry =
        tree.parent_kind(previous) == Some(ENUM_ENTRY) && tree.kind(next) == RBRACE;
    if after_enum_entry || tree.has_newline_in_closed_range(previous, next) {
        return;
    }
    let text = tree.indent(previous);
    let at = tree.start_offset(node) + 1;
    let message = format!("Missing newline after '{}'", tree.text(node));
    let _ = cx.fix(at, message, |tree| {
        tree.upsert_whitespace_after(node, &text);
    });
}

impl Rule for StatementWrapping {
    fn interests(&self) -> KindSet {
        KindSet::new(&[BLOCK, CLASS_BODY, WHEN, SEMICOLON])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        let tree = cx.tree();
        match tree.kind(node) {
            SEMICOLON => visit_semicolon(node, cx),
            BLOCK => {
                let literal = tree
                    .parent(node)
                    .filter(|&p| tree.kind(p) == FUNCTION_LITERAL);
                visit_block(literal.unwrap_or(node), &indent, cx);
            }
            _ => visit_block(node, &indent, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn splitting_a_locked_line_is_skipped() {
        let source = "fun a() {\n    b(); c()\n}\n";
        assert_eq!(format_line(ENTRY, source, 1), source);
    }
}
