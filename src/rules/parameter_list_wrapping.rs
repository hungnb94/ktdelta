//! ktlint's `parameter-list-wrapping`.

use crate::editorconfig::CodeStyle;
use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree, utf16_len};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("parameter-list-wrapping"),
    create: || Box::new(ParameterListWrapping),
};

struct ParameterListWrapping;

fn visit_nullable_type(node: NodeId, indent: &IndentConfig, cx: &mut RuleContext<'_>) {
    let max_line_length = cx.max_line_length();
    let tree = cx.tree();
    let fits = tree.column(node) - 1 + utf16_len(&tree.text(node)) <= max_line_length;
    let has_parameters = tree
        .child_of_kind(node, FUNCTION_TYPE)
        .and_then(|n| tree.child_of_kind(n, VALUE_PARAMETER_LIST))
        .is_some_and(|n| tree.child_of_kind(n, VALUE_PARAMETER).is_some());
    if fits || !has_parameters {
        return;
    }
    if let Some(open) = tree.child_of_kind(node, LPAR)
        && !tree.is_newline_space(tree.next_leaf(open))
    {
        let text = indent.child_indent_of(tree, node);
        let at = tree.start_offset(open) + 1;
        let message = "Expected new line before function type as it does not fit on a single line";
        let _ = cx.fix(at, message, |tree| {
            tree.upsert_whitespace_after(open, &text);
        });
    }
    let tree = cx.tree();
    if let Some(close) = tree.child_of_kind(node, RPAR)
        && !tree.is_newline_space(tree.prev_leaf(close))
    {
        let text = indent.parent_indent_of(tree, node);
        let at = tree.start_offset(close);
        let message = "Expected new line after function type as it does not fit on a single line";
        let _ = cx.fix(at, message, |tree| {
            tree.upsert_whitespace_before(close, &text);
        });
    }
}

/// Whether the list belongs to a lambda passed on the line of the call's
/// last parenthesis.
fn is_lambda_after_call(tree: &Tree, list: NodeId) -> bool {
    let start = tree.first_leaf_or_self(list);
    tree.parent(list)
        .filter(|&p| tree.kind(p) == FUNCTION_LITERAL)
        .and_then(|literal| tree.prev_code_leaf(literal))
        .filter(|&leaf| {
            tree.parent(leaf).is_some_and(|arguments| {
                tree.kind(arguments) == VALUE_ARGUMENT_LIST
                    && tree.parent_kind(arguments) == Some(CALL_EXPRESSION)
            })
        })
        .is_some_and(|leaf| {
            !tree
                .leaves_forward(leaf)
                .take_while(|&n| n != start)
                .any(|n| tree.is_white_space_with_newline(n))
        })
}

fn line_is_too_long(tree: &Tree, list: NodeId, max_line_length: usize) -> bool {
    let stop = tree
        .next_leaf_where(list, |n| tree.is_white_space_with_newline(n))
        .and_then(|n| tree.next_leaf(n));
    let line: String = tree
        .leaves_on_line(list)
        .into_iter()
        .take_while(|&n| {
            let before_comment = tree.is_white_space_without_newline(n)
                && tree.is_kind(tree.next_leaf(n), EOL_COMMENT);
            !before_comment && tree.kind(n) != EOL_COMMENT
        })
        .take_while(|&n| stop.is_none() || tree.prev_leaf(n) != stop)
        .map(|n| tree.text(n).into_owned())
        .collect();
    let line = line
        .split_once('\n')
        .map_or(line.as_str(), |(_, rest)| rest);
    utf16_len(line.split('\n').next().unwrap_or(line)) > max_line_length
}

fn needs_wrapping(tree: &Tree, list: NodeId, style: CodeStyle, max_line_length: usize) -> bool {
    let empty = tree
        .first_child(list)
        .and_then(|n| tree.next_sibling(n))
        .is_some_and(|n| tree.kind(n) == RPAR);
    let official = style == CodeStyle::KtlintOfficial;
    if empty || (!official && tree.parent_kind(list) == Some(FUNCTION_LITERAL)) {
        return false;
    }
    let annotated = tree.children(list).any(|parameter| {
        tree.kind(parameter) == VALUE_PARAMETER
            && tree
                .child_of_kind(parameter, MODIFIER_LIST)
                .is_some_and(|m| tree.child_of_kind(m, ANNOTATION_ENTRY).is_some())
    });
    if official && annotated {
        return true;
    }
    if official && is_lambda_after_call(tree, list) {
        return false;
    }
    tree.text_contains(list, '\n') || line_is_too_long(tree, list, max_line_length)
}

/// The newline and indent in front of a parameter or the closing parenthesis.
fn intended_indent(tree: &Tree, list: NodeId, is_parameter: bool, indent: &IndentConfig) -> String {
    let level = indent.indent_level_from(&tree.indent_without_newline(list));
    let level = level + usize::from(is_parameter);
    format!("\n{}", indent.indent().repeat(level))
}

fn wrap_in_list(list: NodeId, child: NodeId, indent: &IndentConfig, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let kind = tree.kind(child);
    let at = tree.start_offset(child);
    match kind {
        LPAR => {
            if tree.parent_kind(list) != Some(FUNCTION_TYPE)
                && let Some(space) = tree.prev_leaf(list)
                && tree.is_white_space_with_newline(space)
            {
                let message = "Unnecessary newline before \"(\"";
                let _ = cx.fix(at, message, |tree| tree.remove(space));
            }
        }
        VALUE_PARAMETER | RPAR => {
            let previous = tree.prev_leaf(child);
            if tree.is_newline_space(previous) {
                return;
            }
            let is_parameter = kind == VALUE_PARAMETER;
            let message = if is_parameter {
                "Parameter should start on a newline"
            } else {
                "Missing newline before \")\""
            };
            let text = intended_indent(tree, list, is_parameter, indent);
            let space = previous.filter(|&n| tree.is_white_space(n));
            let _ = cx.fix(at, message, |tree| match space {
                Some(space) => tree.replace_text(space, &text),
                None => {
                    let space = tree.new_leaf(WHITE_SPACE, &text);
                    tree.insert_before(child, space);
                }
            });
        }
        _ => {}
    }
}

impl Rule for ParameterListWrapping {
    fn interests(&self) -> KindSet {
        KindSet::new(&[NULLABLE_TYPE, VALUE_PARAMETER_LIST])
    }

    fn before_first_node(&mut self, cx: &mut RuleContext<'_>) {
        if cx.config().indent_config().disabled() {
            cx.stop_traversal();
        }
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        let style = cx.config().code_style;
        let max_line_length = cx.max_line_length();
        let tree = cx.tree();
        if tree.kind(node) == NULLABLE_TYPE {
            visit_nullable_type(node, &indent, cx);
            return;
        }
        let commented = tree
            .prev_leaf_where(node, |n| !tree.is_white_space(n))
            .and_then(|n| tree.prev_leaf(n))
            .is_some_and(|n| tree.is_part_of_comment(n));
        if commented || !needs_wrapping(tree, node, style, max_line_length) {
            return;
        }
        let children: Vec<NodeId> = tree.children(node).collect();
        for child in children {
            wrap_in_list(node, child, &indent, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn wrapping_a_locked_line_is_skipped() {
        let source = "fun a(b: Int,\n      c: Int) = 1\n";
        assert_eq!(
            format_line(ENTRY, source, 2).lines().next(),
            Some("fun a(b: Int,")
        );
    }
}
