//! ktlint's `argument-list-wrapping`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta, RunAfter};
use crate::syntax::SyntaxKind::*;
use crate::syntax::token_sets::CONTROL_FLOW_KEYWORDS;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("argument-list-wrapping").run_after(
        const {
            &[
                RunAfter::regardless("value-argument-comment"),
                RunAfter::regardless("wrapping"),
                RunAfter::regardless("class-signature"),
                RunAfter::regardless("function-signature"),
            ]
        },
    ),
    create: || Box::new(ArgumentListWrapping::default()),
};

#[derive(Default)]
struct ArgumentListWrapping {
    indent: IndentConfig,
    max_line_length: usize,
    ignore_from: usize,
}

/// Whether `node` holds a line break that is not inside a lambda.
fn has_newline_outside_lambdas(tree: &Tree, node: NodeId) -> bool {
    tree.children(node).any(|child| match tree.kind(child) {
        WHITE_SPACE | COLLECTION_LITERAL_EXPRESSION => tree.text_contains(child, '\n'),
        VALUE_ARGUMENT => tree
            .children(child)
            .any(|n| has_newline_outside_lambdas(tree, n)),
        _ => false,
    })
}

fn has_wrapped_type_arguments(tree: &Tree, list: NodeId) -> bool {
    tree.parent(list)
        .and_then(|parent| tree.child_of_kind(parent, TYPE_ARGUMENT_LIST))
        .is_some_and(|types| {
            tree.children(types)
                .any(|n| tree.is_white_space_with_newline(n))
        })
}

fn is_assigned_to_qualified_expression(tree: &Tree, list: NodeId) -> bool {
    tree.parent(list)
        .and_then(|n| tree.parent(n))
        .filter(|&n| tree.kind(n) == BINARY_EXPRESSION)
        .is_some_and(|binary| {
            tree.first_child(binary)
                .is_some_and(|n| tree.kind(n) == DOT_QUALIFIED_EXPRESSION)
                && tree
                    .child_of_kind(binary, OPERATION_REFERENCE)
                    .and_then(|n| tree.first_child(n))
                    .is_some_and(|n| tree.kind(n) == EQ)
        })
}

fn is_on_control_flow_line(tree: &Tree, list: NodeId) -> bool {
    for leaf in tree.leaves_backward(list) {
        if CONTROL_FLOW_KEYWORDS.contains(tree.kind(leaf)) {
            return true;
        }
        if tree.is_white_space_with_newline(leaf) {
            return false;
        }
    }
    false
}

fn line_break_before(tree: &Tree, node: NodeId) -> Option<NodeId> {
    tree.leaves_backward(node)
        .take_while(|&n| tree.is_white_space(n) || tree.is_part_of_comment(n))
        .find(|&n| tree.is_white_space_with_newline(n))
}

impl ArgumentListWrapping {
    fn needs_wrapping(&self, tree: &Tree, list: NodeId) -> bool {
        let empty = tree
            .first_child(list)
            .and_then(|n| tree.next_sibling(n))
            .is_some_and(|n| tree.kind(n) == RPAR);
        let arguments = tree
            .children(list)
            .filter(|&n| tree.kind(n) == VALUE_ARGUMENT)
            .count();
        if empty || tree.parent_kind(list) == Some(FUNCTION_LITERAL) || arguments > self.ignore_from
        {
            return false;
        }
        has_newline_outside_lambdas(tree, list) || self.exceeds_max_line_length(tree, list)
    }

    fn exceeds_max_line_length(&self, tree: &Tree, list: NodeId) -> bool {
        let line: Vec<NodeId> = tree
            .leaves_on_line(list)
            .into_iter()
            .take_while(|&n| {
                !(tree.is_white_space_without_newline(n)
                    && tree
                        .next_leaf(n)
                        .is_some_and(|next| tree.kind(next) == EOL_COMMENT))
                    && tree.kind(n) != EOL_COMMENT
            })
            .collect();
        tree.line_length(&line) > self.max_line_length && !tree.text_contains(list, '\n')
    }

    fn intended_indent(&self, tree: &Tree, child: NodeId) -> String {
        let list = tree.parent(child).unwrap_or(child);
        let mut fix: isize = if has_wrapped_type_arguments(tree, list)
            || is_assigned_to_qualified_expression(tree, list)
        {
            -1
        } else {
            0
        };
        if is_on_control_flow_line(tree, list) {
            fix += 1;
        }
        if tree.kind(child) == VALUE_ARGUMENT {
            fix += 1;
        }
        let level = self
            .indent
            .indent_level_from(&tree.indent_without_newline(list)) as isize
            + fix;
        format!("\n{}", self.indent.indent().repeat(level.max(0) as usize))
    }

    fn wrap_child(&self, child: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let at = tree.start_offset(child);
        let message = match tree.kind(child) {
            LPAR => {
                if let Some(space) = tree
                    .prev_leaf(child)
                    .filter(|&n| tree.is_white_space_with_newline(n))
                {
                    let message = "Unnecessary newline before \"(\"";
                    let _ = cx.fix(at, message, |tree| tree.remove(space));
                }
                return;
            }
            VALUE_ARGUMENT => {
                "Argument should be on a separate line (unless all arguments can fit a single line)"
            }
            RPAR => "Missing newline before \")\"",
            _ => return,
        };
        let indent = self.intended_indent(tree, child);
        let previous = line_break_before(tree, child).or_else(|| tree.prev_leaf(child));
        if tree.is_newline_space(previous) {
            return;
        }
        let space = previous.filter(|&n| tree.is_white_space(n));
        let _ = cx.fix(at, message, |tree| match space {
            Some(space) => tree.replace_text(space, &indent),
            None => {
                let new = tree.new_leaf(WHITE_SPACE, &indent);
                tree.insert_before(child, new);
            }
        });
    }
}

impl Rule for ArgumentListWrapping {
    fn interests(&self) -> KindSet {
        KindSet::new(&[VALUE_ARGUMENT_LIST])
    }

    fn before_first_node(&mut self, cx: &mut RuleContext<'_>) {
        self.max_line_length = cx.max_line_length();
        let config = cx.config();
        self.indent = config.indent_config();
        self.ignore_from = config.argument_list_wrapping_ignore_parameters;
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if self.indent.disabled()
            || tree.kind(node) != VALUE_ARGUMENT_LIST
            || !self.needs_wrapping(tree, node)
        {
            return;
        }
        let children: Vec<NodeId> = tree.children(node).collect();
        for child in children {
            self.wrap_child(child, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn splitting_a_locked_line_is_skipped() {
        let source = "val x = f(a,\n    b)\n\nval c = 1\n";
        assert_eq!(format_line(ENTRY, source, 4), source);
    }
}
