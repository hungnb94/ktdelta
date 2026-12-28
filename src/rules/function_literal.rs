//! ktlint's `function-literal`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta, RunAfter};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree, utf16_len};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("function-literal")
        .run_after(const { &[RunAfter::regardless("chain-method-continuation")] }),
    create: || Box::new(FunctionLiteral::default()),
};

#[derive(Default)]
struct FunctionLiteral {
    indent: IndentConfig,
    max_line_length: usize,
}

fn parameters(tree: &Tree, list: NodeId) -> Vec<NodeId> {
    tree.children(list)
        .filter(|&n| tree.kind(n) == VALUE_PARAMETER)
        .collect()
}

/// The length of the line of `node` up to the leaf `last`, without a trailing
/// comment.
fn line_length_until(tree: &Tree, node: NodeId, last: Option<NodeId>) -> usize {
    let line: Vec<NodeId> = tree
        .leaves_on_line(node)
        .into_iter()
        .take_while(|&n| {
            !(tree.is_white_space_without_newline(n)
                && tree
                    .next_leaf(n)
                    .is_some_and(|next| tree.kind(next) == EOL_COMMENT))
                && tree.kind(n) != EOL_COMMENT
                && (last.is_none() || tree.prev_leaf(n) != last)
        })
        .collect();
    tree.line_length(&line)
}

/// The length of the parameters when written on one line.
fn single_line_length(tree: &Tree, list: NodeId) -> usize {
    let first = tree.first_leaf_or_self(list);
    let stop = tree.next_leaf(tree.last_leaf_or_self(list));
    std::iter::once(first)
        .chain(tree.leaves_forward(first))
        .take_while(|&n| Some(n) != stop)
        .map(|n| {
            if tree.is_white_space(n) {
                1
            } else {
                utf16_len(&tree.text(n))
            }
        })
        .sum()
}

fn newline_before(node: NodeId, text: &str, message: &str, cx: &mut RuleContext<'_>) {
    let at = cx.tree().start_offset(node);
    let _ = cx.fix(at, message, |tree| {
        tree.upsert_whitespace_before(node, text)
    });
}

impl FunctionLiteral {
    fn is_too_long_as_lambda_argument(&self, tree: &Tree, list: NodeId) -> bool {
        let is_lambda_argument = [FUNCTION_LITERAL, LAMBDA_EXPRESSION, LAMBDA_ARGUMENT]
            .into_iter()
            .try_fold(list, |node, kind| {
                tree.parent(node).filter(|&n| tree.kind(n) == kind)
            })
            .is_some();
        let Some(&parameter) = parameters(tree, list).first() else {
            return false;
        };
        if !is_lambda_argument {
            return false;
        }
        let stop = tree.next_leaf_where(tree.last_leaf_or_self(parameter), |n| {
            !tree.is_white_space_without_newline(n) && !tree.is_part_of_comment(n)
        });
        line_length_until(tree, list, stop) > self.max_line_length
    }

    fn fits_behind_brace(&self, tree: &Tree, list: NodeId) -> bool {
        let brace = tree
            .parent(list)
            .and_then(|n| tree.child_of_kind(n, LBRACE));
        let Some(brace) = brace else {
            return true;
        };
        // A space before the parameters and ` ->` after them.
        line_length_until(tree, brace, Some(brace)) + 1 + single_line_length(tree, list) + 3
            <= self.max_line_length
    }

    fn visit_parameter_list(&self, list: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let multiline = tree.text_contains(list, '\n');
        if parameters(tree, list).len() > 1 || self.is_too_long_as_lambda_argument(tree, list) {
            if multiline || !self.fits_behind_brace(tree, list) {
                self.wrap_parameter_list(list, cx);
            } else {
                join_parameter_list(list, cx);
            }
        } else if !multiline {
            join_parameter_list(list, cx);
        }
    }

    fn wrap_parameter_list(&self, list: NodeId, cx: &mut RuleContext<'_>) {
        for parameter in parameters(cx.tree(), list) {
            let tree = cx.tree();
            if tree.is_inline_space(tree.prev_leaf(parameter))
                && let Some(literal) = tree.find_parent(parameter, FUNCTION_LITERAL)
            {
                let text = self.indent.child_indent_of(tree, literal);
                newline_before(parameter, &text, "Newline expected before parameter", cx);
            }
        }
        let parent = cx.tree().parent(list);
        if let Some(arrow) = parent.and_then(|n| cx.tree().child_of_kind(n, ARROW)) {
            let tree = cx.tree();
            if tree.is_inline_space(tree.prev_leaf(arrow))
                && let Some(literal) = tree.parent(arrow)
            {
                let text = self.indent.child_indent_of(tree, literal);
                newline_before(arrow, &text, "Newline expected before arrow", cx);
            }
            self.wrap_after_arrow(arrow, cx);
        }
        if let Some(brace) = parent.and_then(|n| cx.tree().child_of_kind(n, RBRACE)) {
            self.wrap_before_brace(brace, cx);
        }
    }

    fn wrap_after_arrow(&self, arrow: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if tree.is_inline_space(tree.next_leaf(arrow)) {
            let text = self.indent.sibling_indent_of(tree, arrow);
            let at = tree.end_offset(arrow).saturating_sub(1);
            let _ = cx.fix(at, "Newline expected after arrow", |tree| {
                tree.upsert_whitespace_after(arrow, &text);
            });
        }
    }

    fn wrap_before_brace(&self, brace: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if tree.is_inline_space(tree.prev_leaf(brace)) {
            let text = self.indent.parent_indent_of(tree, brace);
            newline_before(brace, &text, "Newline expected before closing brace", cx);
        }
    }

    fn visit_block(&self, block: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if !tree.text_contains(block, '\n')
            && line_length_until(tree, block, None) <= self.max_line_length
        {
            return;
        }
        if let Some(previous) = tree.prev_code_sibling(block) {
            match tree.kind(previous) {
                ARROW => self.wrap_after_arrow(previous, cx),
                LBRACE => {
                    if tree
                        .next_leaf(previous)
                        .is_none_or(|n| !tree.is_white_space_with_newline(n))
                    {
                        let text = self.indent.child_indent_of(tree, previous);
                        let at = tree.start_offset(previous);
                        let _ = cx.fix(at, "Newline expected after opening brace", |tree| {
                            tree.upsert_whitespace_after(previous, &text);
                        });
                    }
                }
                _ => {}
            }
        }
        let tree = cx.tree();
        if let Some(brace) = tree
            .next_code_sibling(block)
            .filter(|&n| tree.kind(n) == RBRACE)
        {
            self.wrap_before_brace(brace, cx);
        }
    }
}

fn join_parameter_list(list: NodeId, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let after_comment = tree.prev_siblings(list).any(|n| tree.is_part_of_comment(n));
    let space_before = tree
        .prev_siblings(list)
        .find(|&n| tree.is_white_space_with_newline(n));
    if !after_comment && let Some(space) = space_before {
        let at = tree.start_offset(list);
        let _ = cx.fix(at, "No newline expected before parameter", |tree| {
            tree.upsert_whitespace_before(space, " ");
        });
    }
    let tree = cx.tree();
    let space_after = tree
        .next_siblings(list)
        .find(|&n| tree.is_white_space(n))
        .filter(|&n| tree.is_white_space_with_newline(n));
    if let Some(space) = space_after {
        let at = tree.end_offset(list);
        let _ = cx.fix(at, "No newline expected after parameter", |tree| {
            tree.upsert_whitespace_after(space, " ");
        });
    }
}

/// Removes the arrow behind an empty parameter list.
fn visit_arrow(arrow: NodeId, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let empty_list = tree
        .prev_siblings(arrow)
        .find(|&n| tree.kind(n) == VALUE_PARAMETER_LIST)
        .is_some_and(|list| parameters(tree, list).is_empty());
    let is_branch = tree
        .find_parent(arrow, LAMBDA_EXPRESSION)
        .and_then(|n| tree.parent_kind(n))
        .is_some_and(|kind| matches!(kind, WHEN_ENTRY | THEN | ELSE));
    let has_body = tree
        .next_siblings(arrow)
        .find(|&n| tree.kind(n) == BLOCK)
        .is_some_and(|block| tree.first_child(block).is_some());
    if !empty_list || is_branch || !has_body {
        return;
    }
    let at = tree.start_offset(arrow);
    let _ = cx.fix(
        at,
        "Arrow is redundant when parameter list is empty",
        |tree| {
            if let Some(space) = tree.next_sibling(arrow).filter(|&n| tree.is_white_space(n)) {
                tree.remove(space);
            }
            tree.remove(arrow);
        },
    );
}

impl Rule for FunctionLiteral {
    fn interests(&self) -> KindSet {
        KindSet::new(&[FUNCTION_LITERAL])
    }

    fn before_first_node(&mut self, cx: &mut RuleContext<'_>) {
        self.max_line_length = cx.max_line_length();
        self.indent = cx.config().indent_config();
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        if self.indent.disabled() || cx.tree().kind(node) != FUNCTION_LITERAL {
            return;
        }
        if let Some(list) = cx.tree().child_of_kind(node, VALUE_PARAMETER_LIST) {
            self.visit_parameter_list(list, cx);
        }
        if let Some(arrow) = cx.tree().child_of_kind(node, ARROW) {
            visit_arrow(arrow, cx);
        }
        if let Some(block) = cx.tree().child_of_kind(node, BLOCK) {
            self.visit_block(block, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn splitting_a_locked_line_is_skipped() {
        let source = "val x = foo { a ->\n    a }\n\nval y = 1\n";
        assert_eq!(format_line(ENTRY, source, 4), source);
    }
}
