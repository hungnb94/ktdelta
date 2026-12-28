//! The indent levels expressions and control flow open, the closing quotes of
//! multiline strings, and the characters an indent is made of.

use super::Indent;
use super::context::Span;
use crate::editorconfig::CodeStyle;
use crate::engine::RuleContext;
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, IndentStyle, KindSet, NodeId, Tree};

const CHAINABLE: KindSet = KindSet::new(&[DOT_QUALIFIED_EXPRESSION, SAFE_ACCESS_EXPRESSION]);

fn is_elvis(tree: &Tree, node: NodeId) -> bool {
    tree.kind(node) == OPERATION_REFERENCE
        && tree
            .first_child(node)
            .is_some_and(|n| tree.kind(n) == ELVIS)
}

fn is_wrapped_in_condition(tree: &Tree, node: NodeId) -> bool {
    tree.ancestors(node)
        .take_while(|&n| matches!(tree.kind(n), BINARY_EXPRESSION | CONDITION))
        .last()
        .is_some_and(|n| tree.kind(n) == CONDITION)
}

impl Indent {
    pub(super) fn visit_if(&mut self, tree: &Tree, node: NodeId) {
        let mut end = tree.last_leaf_or_self(node);
        if let Some(branch) = tree.child_of_kind(node, ELSE) {
            end = self.open_before(tree, Span::from(branch).to(end));
        }
        if let Some(after_then) = tree
            .child_of_kind(node, THEN)
            .and_then(|n| tree.next_leaf(tree.last_leaf_or_self(n)))
        {
            end = self.open_before(tree, Span::from(after_then).to(end).child(""));
        }
        if let Some(body) = tree
            .child_of_kind(node, RPAR)
            .and_then(|n| tree.next_code_leaf(n))
        {
            end = self.open_before(tree, Span::from(body).to(end));
        }
        self.open(tree, Span::from(node).to(end).last(""));
    }

    pub(super) fn visit_condition_parenthesis(&mut self, tree: &Tree, parenthesis: NodeId) {
        let (Some(from), Some(condition)) = (
            tree.next_leaf(parenthesis),
            tree.next_code_sibling(parenthesis),
        ) else {
            return;
        };
        let indent = self.stack.current_indent() + self.config.indent();
        let span = Span::from(from)
            .to(tree.last_leaf_or_self(condition))
            .node_indent(&indent)
            .child("");
        self.open(tree, span);
    }

    pub(super) fn visit_binary(&mut self, tree: &Tree, node: NodeId) {
        let operation = tree.child_of_kind(node, OPERATION_REFERENCE);
        if is_wrapped_in_condition(tree, node) {
            let outer = self
                .stack
                .nearest_not(|from| tree.kind(from) == BINARY_EXPRESSION)
                .map(|c| (c.node_indent.clone(), c.child_indent.clone()));
            if let (Some((indent, child)), Some(operation)) = (outer, operation) {
                let span = Span::from(operation)
                    .to(tree.last_leaf_or_self(node))
                    .node_indent(&indent)
                    .child(&child);
                self.open(tree, span);
            }
            if let Some(first) = tree.first_child(node) {
                self.open(tree, Span::from(first));
            }
        } else if tree.parent_kind(node) != Some(BINARY_EXPRESSION)
            || operation
                .and_then(|n| tree.first_child(n))
                .is_some_and(|n| tree.kind(n) == ELVIS)
        {
            self.open(tree, Span::from(node));
        }
    }

    pub(super) fn visit_qualified(&mut self, tree: &Tree, node: NodeId) {
        let parent = tree.parent(node);
        let call = parent
            .filter(|&n| tree.kind(n) == ARRAY_ACCESS_EXPRESSION)
            .and_then(|n| tree.parent(n))
            .filter(|&n| tree.kind(n) == CALL_EXPRESSION);
        if self.code_style == CodeStyle::KtlintOfficial
            && tree.kind(node) == DOT_QUALIFIED_EXPRESSION
            && let (Some(parent), Some(call)) = (parent, call)
        {
            self.open(tree, Span::from(parent).to(tree.last_leaf_or_self(call)));
        } else if tree
            .prev_code_sibling(node)
            .is_some_and(|n| is_elvis(tree, n))
            || !parent.is_some_and(|n| CHAINABLE.contains(tree.kind(n)))
        {
            self.open(tree, Span::from(node));
        }
    }

    pub(super) fn visit_when(&mut self, tree: &Tree, node: NodeId) {
        let mut end = tree.last_leaf_or_self(node);
        if let (Some(open), Some(close)) = (
            tree.child_of_kind(node, LPAR),
            tree.child_of_kind(node, RPAR),
        ) {
            end = self.open_before(tree, Span::from(open).to(close).last(""));
        }
        self.open(tree, Span::from(node).to(end));
    }

    pub(super) fn visit_when_entry(&mut self, tree: &Tree, node: NodeId) {
        let Some(arrow) = tree.child_of_kind(node, ARROW) else {
            return;
        };
        let Some(after_arrow) = tree.next_leaf(arrow) else {
            return;
        };
        let end = tree.last_leaf_or_self(node);
        let line_break = tree
            .prev_siblings(arrow)
            .find(|&n| !tree.is_part_of_comment(n))
            .filter(|&n| self.indent_arrow && tree.is_white_space_with_newline(n));
        let Some(line_break) = line_break else {
            self.open(tree, Span::from(after_arrow).to(end));
            self.open(tree, Span::from(node).to(arrow).child(""));
            return;
        };
        let has_block = tree
            .next_code_sibling(arrow)
            .is_some_and(|n| tree.kind(n) == BLOCK);
        if has_block && self.code_style != CodeStyle::KtlintOfficial {
            let unit = self.config.indent().to_string();
            self.open(tree, Span::from(line_break).to(end).first(&unit).child(""));
        } else {
            self.open(tree, Span::from(after_arrow).to(end));
            if let Some(before) = tree.prev_leaf(line_break) {
                self.open(tree, Span::from(node).to(before).child(""));
            }
        }
    }

    pub(super) fn visit_loop(&mut self, tree: &Tree, node: NodeId) {
        if let Some(body) = tree.child_of_kind(node, BODY).filter(|&n| {
            tree.next_code_leaf(n)
                .is_none_or(|leaf| tree.kind(leaf) != LBRACE)
        }) {
            self.open(tree, Span::from(body).to(tree.last_leaf_or_self(node)));
        }
        if let Some(condition) = tree.child_of_kind(node, CONDITION) {
            self.open(tree, Span::from(condition));
        }
    }

    pub(super) fn visit_nullable_type(&mut self, tree: &Tree, node: NodeId) {
        let mut end = tree.last_leaf_or_self(node);
        if let Some(close) = tree.child_of_kind(node, RPAR) {
            end = self.open_before(tree, Span::from(close).to(end).child(""));
        }
        self.open(tree, Span::from(node).to(end));
    }

    pub(super) fn visit_try(&mut self, tree: &Tree, node: NodeId) {
        let mut end = tree.last_leaf_or_self(node);
        for kind in [FINALLY, CATCH] {
            if let Some(clause) = tree.child_of_kind(node, kind) {
                end = self.open_before(tree, Span::from(clause).to(end).child(""));
            }
        }
        self.open(tree, Span::from(node).to(end).last(""));
    }

    /// Aligns the closing quotes of a `trimIndent` or `trimMargin` string.
    pub(super) fn visit_closing_quote(&self, entry: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let Some(template) = tree.parent(entry) else {
            return;
        };
        let trimmed = tree
            .next_siblings(template)
            .find(|&n| tree.kind(n) != DOT)
            .is_some_and(|n| {
                tree.kind(n) == CALL_EXPRESSION
                    && matches!(tree.text(n).as_ref(), "trimIndent()" | "trimMargin()")
            });
        let multiline = tree
            .children(template)
            .any(|n| tree.kind(n) == LITERAL_STRING_TEMPLATE_ENTRY && tree.text(n) == "\n");
        if !trimmed || !multiline || has_mixed_indentation(&tree.text(template)) {
            return;
        }
        let expected = if self.code_style == CodeStyle::KtlintOfficial
            && (is_returned(tree, template) || is_function_body(tree, template))
        {
            tree.indent_without_newline(template) + self.config.indent()
        } else if tree
            .prev_leaf(template)
            .is_some_and(|n| tree.text(n) == "\n")
        {
            String::new()
        } else {
            self.stack.current_indent()
        };
        let closing: Vec<NodeId> = tree
            .children(template)
            .filter(|&n| {
                tree.kind(n) == CLOSING_QUOTE
                    || (tree.text(n).trim().is_empty()
                        && tree
                            .next_code_sibling(n)
                            .is_some_and(|next| tree.kind(next) == CLOSING_QUOTE))
            })
            .collect();
        for node in closing {
            let tree = cx.tree();
            if !tree.prev_leaf(node).is_some_and(|n| tree.text(n) == "\n") {
                continue;
            }
            let text = tree.text(node).into_owned();
            let split = if text == "\n" {
                0
            } else {
                text.len() - text.trim_start().len()
            };
            let (actual, content) = if text == "\n" {
                ("", "")
            } else {
                text.split_at(split)
            };
            if actual == expected {
                continue;
            }
            let replacement = format!("{expected}{content}");
            let first_child = tree.first_child(node);
            let at = tree.start_offset(node);
            let message = "Unexpected indent of multiline string closing quotes";
            let _ = cx.fix(at, message, |tree| match first_child {
                Some(child) => tree.replace_text(child, &replacement),
                None => {
                    let part = tree.new_leaf(REGULAR_STRING_PART, &expected);
                    tree.insert_before(node, part);
                }
            });
        }
    }
}

fn is_returned(tree: &Tree, template: NodeId) -> bool {
    tree.prev_code_leaf(template)
        .is_some_and(|n| tree.kind(n) == RETURN_KEYWORD)
}

fn is_function_body(tree: &Tree, template: NodeId) -> bool {
    let same_line = tree
        .prev_leaf(template)
        .is_none_or(|n| !tree.is_white_space(n) || tree.text(n) == " ");
    same_line
        && tree
            .prev_code_leaf(template)
            .filter(|&n| tree.kind(n) == EQ)
            .and_then(|n| tree.parent_kind(n))
            == Some(FUN)
}

/// Whether the lines of a multiline string are indented with tabs and spaces.
fn has_mixed_indentation(text: &str) -> bool {
    let lines: Vec<&str> = text
        .split('\n')
        .filter(|line| !line.starts_with("\"\"\""))
        .filter(|line| !line.ends_with("\"\"\""))
        .filter(|line| !line.trim().is_empty())
        .collect();
    let indent_of = |line: &str| line.len() - line.trim_start().len();
    let prefix = lines.iter().map(|line| indent_of(line)).min().unwrap_or(0);
    let mut characters = lines
        .iter()
        .flat_map(|line| line.chars().take(prefix));
    let first = characters.next();
    characters.any(|c| Some(c) != first)
}

/// `indent` rewritten with the configured indent character.
pub(super) fn normalized_indent(
    tree: &Tree,
    config: &IndentConfig,
    space: NodeId,
    indent: &str,
) -> String {
    match config.style {
        IndentStyle::Space => {
            if indent.contains('\t') {
                config.to_normalized_indent(indent)
            } else {
                indent.to_string()
            }
        }
        IndentStyle::Tab => {
            let aligned = match tree.next_leaf(space).map(|n| tree.kind(n)) {
                Some(KDOC_LEADING_ASTERISK | KDOC_END) => " ",
                Some(TYPE_CONSTRAINT) => "      ",
                _ => "",
            };
            let (rest, kept) = match indent.strip_suffix(aligned) {
                Some(rest) => (rest, aligned),
                None => (indent, ""),
            };
            if rest.contains(' ') {
                config.to_normalized_indent(rest) + kept
            } else {
                indent.to_string()
            }
        }
    }
}
