//! ktlint's `wrapping`.

use super::line_wrapping::{newline_after, newline_before};
use crate::editorconfig::OFF;
use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta, RunAfter};
use crate::syntax::SyntaxKind::{self, *};
use crate::syntax::token_sets::COMMENTS;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree, utf16_len};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("wrapping").run_after(const { &[RunAfter::regardless("annotation")] }),
    create: || Box::new(Wrapping::default()),
};

#[derive(Default)]
struct Wrapping {
    indent: IndentConfig,
    max_line_length: usize,
}

const LEFT_TOKENS: KindSet = KindSet::new(&[LPAR, LBRACE, LBRACKET, LT]);

fn matching(left: SyntaxKind) -> SyntaxKind {
    match left {
        LPAR => RPAR,
        LBRACE => RBRACE,
        LBRACKET => RBRACKET,
        _ => GT,
    }
}

fn start_of_block(tree: &Tree, block: NodeId) -> Option<NodeId> {
    let brace = match tree.parent(block) {
        Some(parent) if tree.kind(parent) == FUNCTION_LITERAL => tree.child_of_kind(parent, LBRACE),
        _ => {
            let first = tree.first_leaf_or_self(block);
            if tree.kind(first) == LBRACE {
                Some(first)
            } else {
                tree.prev_code_sibling(block)
            }
        }
    };
    brace.filter(|&n| tree.kind(n) == LBRACE)
}

fn end_of_block(tree: &Tree, block: NodeId) -> Option<NodeId> {
    let brace = match tree.parent(block) {
        Some(parent) if tree.kind(parent) == FUNCTION_LITERAL => tree.child_of_kind(parent, RBRACE),
        _ => {
            let last = tree.last_leaf_or_self(block);
            if tree.kind(last) == RBRACE {
                Some(last)
            } else {
                tree.next_code_sibling(block)
            }
        }
    };
    brace.filter(|&n| tree.kind(n) == RBRACE)
}

fn is_followed_by_eol_comment(tree: &Tree, node: NodeId) -> bool {
    tree.leaves_forward(node)
        .take_while(|&n| tree.is_white_space_without_newline(n) || tree.kind(n) == EOL_COMMENT)
        .any(|n| tree.kind(n) == EOL_COMMENT)
}

fn is_followed_by_lambda_parameters(tree: &Tree, node: NodeId) -> bool {
    tree.parent_kind(node) == Some(FUNCTION_LITERAL)
        && tree.is_before_code_sibling(node, VALUE_PARAMETER_LIST)
}

/// Whether `node` holds a line break outside the children of the ignored kinds.
fn has_line_break(tree: &Tree, node: NodeId, ignored: &[SyntaxKind]) -> bool {
    if tree.is_white_space_with_newline(node) {
        return true;
    }
    if ignored.is_empty() {
        return tree.text_contains(node, '\n');
    }
    !ignored.contains(&tree.kind(node))
        && tree
            .children(node)
            .any(|n| tree.text_contains(n, '\n') && !ignored.contains(&tree.kind(n)))
}

/// Whether `node` is in the header of a `for` loop written on one line.
fn is_part_of_single_line_for_header(tree: &Tree, node: NodeId) -> bool {
    let Some(parent) = tree.parent(node).filter(|&n| tree.kind(n) == FOR) else {
        return false;
    };
    let Some(open) = tree.child_of_kind(parent, LPAR) else {
        return false;
    };
    !std::iter::once(open)
        .chain(tree.next_siblings(open))
        .take_while(|&n| tree.kind(n) != RPAR)
        .any(|n| tree.is_white_space_with_newline(n))
}

fn newline_after_with(node: NodeId, text: &str, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let at = tree.start_offset(node) + 1;
    let message = format!("Missing newline after \"{}\"", tree.text(node));
    let _ = cx.fix(at, message, |tree| tree.upsert_whitespace_after(node, text));
}

impl Wrapping {
    fn visit_block(&self, block: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let Some(open) = start_of_block(tree, block) else {
            return;
        };
        if tree.is_newline_space(tree.next_leaf(open))
            || is_followed_by_eol_comment(tree, open)
            || is_followed_by_lambda_parameters(tree, open)
            || tree.is_part_of(open, LONG_STRING_TEMPLATE_ENTRY)
        {
            return;
        }
        if tree.kind(tree.first_leaf_or_self(block)) != EOL_COMMENT
            && end_of_block(tree, block)
                .is_some_and(|close| tree.has_newline_in_closed_range(open, close))
        {
            newline_after(open, &self.indent, cx);
        }
        if self.max_line_length == OFF {
            return;
        }
        let tree = cx.tree();
        let length = |n: NodeId| utf16_len(&tree.text(n));
        let before: usize = tree
            .leaves_backward(block)
            .take_while(|&n| !tree.is_white_space_with_newline(n))
            .map(length)
            .sum();
        let first = tree.first_leaf_or_self(block);
        let after: usize = std::iter::once(first)
            .chain(tree.leaves_forward(first))
            .take_while(|&n| !tree.is_white_space_with_newline(n))
            .map(length)
            .sum();
        if before + after > self.max_line_length && !tree.is_newline_space(tree.next_leaf(open)) {
            newline_after(open, &self.indent, cx);
        }
    }

    fn visit_closing_brace(&self, block: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let (Some(open), Some(close)) = (start_of_block(tree, block), end_of_block(tree, block))
        else {
            return;
        };
        if !tree.is_newline_space(tree.prev_leaf(close))
            && tree.has_newline_in_closed_range(open, close)
        {
            let text = self.indent.parent_indent_of(tree, block);
            newline_before(close, &text, cx);
        }
    }

    fn visit_opening_bracket(&self, open: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let closing = matching(tree.kind(open));
        let mut newline_between = false;
        let mut arguments = Vec::new();
        let mut close = None;
        for sibling in tree.next_siblings(open) {
            let is_argument = tree.kind(sibling) == VALUE_ARGUMENT;
            let ignored: &[SyntaxKind] = if is_argument {
                &[LAMBDA_EXPRESSION, FUN]
            } else {
                &[]
            };
            newline_between |= has_line_break(tree, sibling, ignored);
            if is_argument {
                arguments.push(sibling);
            }
            if tree.kind(sibling) == closing {
                close = Some(sibling);
                break;
            }
        }
        let Some(close) = close else {
            return;
        };
        let single_block_argument = arguments.len() == 1
            && tree
                .first_child(arguments[0])
                .is_some_and(|n| matches!(tree.kind(n), OBJECT_LITERAL | LAMBDA_EXPRESSION));
        if !newline_between
            || single_block_argument
            || is_part_of_single_line_for_header(tree, open)
        {
            return;
        }
        let breaks_already = tree
            .next_code_leaf(open)
            .and_then(|code| {
                tree.prev_leaf_where(code, |n| {
                    !tree.is_part_of_comment(n) && !tree.is_white_space_without_newline(n)
                })
            })
            .is_some_and(|n| tree.is_white_space_with_newline(n));
        if !breaks_already
            && !tree
                .next_sibling(open)
                .is_some_and(|n| tree.kind(n) == CONDITION)
        {
            newline_after(open, &self.indent, cx);
        }
        if !cx.tree().is_newline_space(cx.tree().prev_leaf(close)) {
            let text = self.indent.parent_indent_of(cx.tree(), open);
            newline_before(close, &text, cx);
        }
    }

    fn visit_super_type_list(&self, list: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let entries: Vec<SyntaxKind> = tree
            .children(list)
            .map(|n| tree.kind(n))
            .filter(|&kind| {
                matches!(
                    kind,
                    SUPER_TYPE_ENTRY | SUPER_TYPE_CALL_ENTRY | DELEGATED_SUPER_TYPE_ENTRY
                )
            })
            .collect();
        let Some((&last, init)) = entries.split_last() else {
            return;
        };
        let call_comes_last =
            init.iter().all(|&kind| kind == SUPER_TYPE_ENTRY) && last == SUPER_TYPE_CALL_ENTRY;
        if !tree.text_contains(list, '\n') || init.is_empty() || call_comes_last {
            return;
        }
        if !tree.is_newline_space(tree.prev_leaf(list))
            && let Some(colon) = tree.prev_code_leaf(list)
            && !tree.is_newline_space(tree.prev_leaf(colon))
            && !tree
                .prev_code_leaf(colon)
                .is_some_and(|n| tree.kind(n) == RPAR && tree.is_newline_space(tree.prev_leaf(n)))
        {
            newline_after(colon, &self.indent, cx);
        }
        let commas: Vec<NodeId> = cx
            .tree()
            .children(list)
            .filter(|&n| cx.tree().kind(n) == COMMA)
            .collect();
        for comma in commas {
            let tree = cx.tree();
            let comment_follows = tree
                .next_leaf_where(comma, |n| !tree.is_white_space_without_newline(n))
                .is_some_and(|n| tree.is_part_of_comment(n));
            if !tree.is_newline_space(tree.next_sibling(comma)) && !comment_follows {
                let text = tree.indent(list);
                newline_after_with(comma, &text, cx);
            }
        }
    }

    fn visit_value_list(&self, list: NodeId, cx: &mut RuleContext<'_>) {
        let children: Vec<NodeId> = cx.tree().children(list).collect();
        for child in children {
            let tree = cx.tree();
            let wrapped = match tree.kind(child) {
                VALUE_ARGUMENT => has_line_break(tree, child, &[LAMBDA_EXPRESSION, FUN]),
                VALUE_PARAMETER | ANNOTATION => has_line_break(tree, child, &[]),
                _ => false,
            };
            if !wrapped {
                continue;
            }
            let previous = tree.prev_siblings(child).find(|&n| !tree.is_white_space(n));
            if let Some(previous) = previous
                && tree.kind(previous) == COMMA
                && !tree.is_newline_space(tree.next_sibling(previous))
            {
                newline_after(previous, &self.indent, cx);
            }
            let tree = cx.tree();
            let destructured_last = tree.kind(child) == VALUE_PARAMETER
                && !tree
                    .prev_siblings(child)
                    .chain(tree.next_siblings(child))
                    .any(|n| tree.kind(n) == VALUE_PARAMETER)
                && tree
                    .first_child(child)
                    .is_some_and(|n| tree.kind(n) == DESTRUCTURING_DECLARATION);
            let Some(comma) = tree
                .next_siblings(child)
                .find(|&n| !tree.is_white_space(n))
                .filter(|&n| tree.kind(n) == COMMA)
            else {
                continue;
            };
            let next = tree.next_sibling(comma);
            let comment_follows = next
                .and_then(|n| tree.next_sibling(n))
                .is_some_and(|n| COMMENTS.contains(tree.kind(n)));
            if !destructured_last && !tree.is_newline_space(next) && !comment_follows {
                newline_after(comma, &self.indent, cx);
            }
        }
    }

    fn visit_type_list(&self, list: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if !tree.text_contains(list, '\n') {
            return;
        }
        let types: Vec<NodeId> = tree
            .children(list)
            .filter(|&n| matches!(tree.kind(n), TYPE_PROJECTION | TYPE_PARAMETER))
            .collect();
        for entry in types {
            let tree = cx.tree();
            let previous = tree
                .prev_siblings(entry)
                .find(|&n| !tree.is_part_of_comment(n));
            if previous.is_some_and(|n| tree.kind(n) == LT)
                || previous.is_some_and(|n| tree.is_white_space_without_newline(n))
            {
                let text = self.indent.sibling_indent_of(tree, list);
                let at = tree.start_offset(entry);
                let message = format!("A newline was expected before '{}'", tree.text(entry));
                let _ = cx.fix(at, message, |tree| {
                    tree.upsert_whitespace_before(entry, &text);
                });
            }
        }
        let tree = cx.tree();
        if let Some(close) = tree.child_of_kind(list, GT)
            && !tree.is_newline_space(
                tree.prev_siblings(close)
                    .find(|&n| !tree.is_part_of_comment(n)),
            )
        {
            let text = self.indent.sibling_indent_of(tree, list);
            let at = tree.start_offset(close);
            let _ = cx.fix(at, "A newline was expected before '>'", |tree| {
                tree.upsert_whitespace_before(close, &text);
            });
        }
    }

    /// Whether the body of a `when` entry may stay behind its arrow.
    fn must_be_followed_by_newline(tree: &Tree, arrow: NodeId) -> bool {
        let next = tree.next_code_sibling(arrow);
        let mut left = next
            .and_then(|n| tree.next_leaf_where(n, |leaf| tree.is_white_space_with_newline(leaf)))
            .and_then(|n| tree.prev_code_leaf(n));
        if let Some(leaf) = left
            && !LEFT_TOKENS.contains(tree.kind(leaf))
        {
            left = tree.prev_leaf_where(leaf, |n| LEFT_TOKENS.contains(tree.kind(n)) || n == arrow);
        }
        if let Some(leaf) = left.filter(|&n| LEFT_TOKENS.contains(tree.kind(n))) {
            let closing = matching(tree.kind(leaf));
            let close = tree.next_siblings(leaf).find(|&n| tree.kind(n) == closing);
            return close.and_then(|n| tree.parent(n)) == tree.parent(leaf);
        }
        next.is_some_and(|n| !tree.text_contains(n, '\n'))
    }

    fn visit_arrow(&self, arrow: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let Some(parent) = tree.parent(arrow) else {
            return;
        };
        let kind = tree.kind(parent);
        if !matches!(kind, FUNCTION_LITERAL | WHEN_ENTRY) || !tree.text_contains(parent, '\n') {
            return;
        }
        if kind == WHEN_ENTRY
            && (Wrapping::must_be_followed_by_newline(tree, arrow)
                || tree.is_newline_space(tree.prev_leaf(arrow)))
        {
            return;
        }
        let next_is_wrapped = tree
            .next_code_leaf(arrow)
            .is_some_and(|n| tree.is_newline_space(tree.prev_leaf(n)));
        if !next_is_wrapped {
            newline_after(arrow, &self.indent, cx);
        }
        let tree = cx.tree();
        let close = tree.next_siblings(arrow).find(|&n| tree.kind(n) == RBRACE);
        if let Some(close) = close
            && !tree.is_newline_space(tree.prev_leaf(close))
        {
            let text = tree.indent(arrow);
            newline_before(close, &text, cx);
        }
    }

    fn visit_closing_quote(&self, quote: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let Some(template) = tree
            .parent(quote)
            .filter(|&n| tree.kind(n) == STRING_TEMPLATE)
        else {
            return;
        };
        let multiline = tree
            .children(template)
            .any(|n| tree.kind(n) == LITERAL_STRING_TEMPLATE_ENTRY && tree.text(n) == "\n");
        let trimmed = tree
            .next_siblings(template)
            .find(|&n| tree.kind(n) != DOT)
            .is_some_and(|n| {
                tree.kind(n) == CALL_EXPRESSION
                    && matches!(tree.text(n).as_ref(), "trimIndent()" | "trimMargin()")
            });
        let blank = tree
            .prev_sibling(quote)
            .is_none_or(|n| tree.text(n).trim().is_empty());
        if !multiline || !trimmed || blank {
            return;
        }
        let at = tree.start_offset(quote);
        let _ = cx.fix(at, "Missing newline before \"\"\"", |tree| {
            let newline = tree.new_leaf(LITERAL_STRING_TEMPLATE_ENTRY, "\n");
            tree.insert_before(quote, newline);
        });
    }
}

impl Rule for Wrapping {
    fn interests(&self) -> KindSet {
        KindSet::new(&[
            BLOCK,
            LPAR,
            LBRACKET,
            SUPER_TYPE_LIST,
            VALUE_PARAMETER_LIST,
            VALUE_ARGUMENT_LIST,
            TYPE_ARGUMENT_LIST,
            TYPE_PARAMETER_LIST,
            ARROW,
            CLOSING_QUOTE,
        ])
    }

    fn before_first_node(&mut self, cx: &mut RuleContext<'_>) {
        self.indent = cx.config().indent_config();
        self.max_line_length = cx.max_line_length();
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        match cx.tree().kind(node) {
            BLOCK => self.visit_block(node, cx),
            LPAR | LBRACKET => self.visit_opening_bracket(node, cx),
            SUPER_TYPE_LIST => self.visit_super_type_list(node, cx),
            VALUE_PARAMETER_LIST | VALUE_ARGUMENT_LIST => self.visit_value_list(node, cx),
            TYPE_ARGUMENT_LIST | TYPE_PARAMETER_LIST => self.visit_type_list(node, cx),
            ARROW => self.visit_arrow(node, cx),
            CLOSING_QUOTE => self.visit_closing_quote(node, cx),
            _ => {}
        }
    }

    fn after_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        if cx.tree().kind(node) == BLOCK {
            self.visit_closing_brace(node, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn splitting_a_locked_line_is_skipped() {
        let source = "fun a() { f(b,\n    c) }\n\nval d = 1\n";
        assert_eq!(format_line(ENTRY, source, 4), source);
    }
}
