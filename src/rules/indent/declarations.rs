//! The indent levels declarations, blocks, lists and KDoc open.

use super::Indent;
use super::context::Span;
use crate::editorconfig::CodeStyle;
use crate::syntax::SyntaxKind::*;
use crate::syntax::{NodeId, Tree};

const TYPE_CONSTRAINT_INDENT: &str = "      ";

/// The first node of a parameter or constructor behind its annotations.
fn skip_annotations(tree: &Tree, node: NodeId) -> NodeId {
    tree.child_of_kind(node, MODIFIER_LIST)
        .and_then(|list| {
            tree.children(list)
                .find(|&n| tree.is_code(n) && tree.kind(n) != ANNOTATION_ENTRY)
                .or_else(|| tree.next_code_sibling(list))
        })
        .or_else(|| tree.children(node).find(|&n| tree.is_code(n)))
        .unwrap_or(node)
}

fn including_leading_trivia(tree: &Tree, node: NodeId) -> NodeId {
    tree.leaves_backward(node)
        .take_while(|&n| tree.is_white_space(n) || tree.is_part_of_comment(n))
        .last()
        .unwrap_or(node)
}

impl Indent {
    pub(super) fn open(&mut self, tree: &Tree, span: Span) -> NodeId {
        self.stack.open(tree, self.config.indent(), span)
    }

    /// Opens a context and returns the code leaf in front of it, where the
    /// enclosing context ends.
    pub(super) fn open_before(&mut self, tree: &Tree, span: Span) -> NodeId {
        let from = self.open(tree, span);
        tree.prev_code_leaf(from).unwrap_or(from)
    }

    pub(super) fn visit_secondary_constructor(&mut self, tree: &Tree, node: NodeId) {
        let Some(call) = tree.child_of_kind(node, CONSTRUCTOR_DELEGATION_CALL) else {
            return;
        };
        let first = skip_annotations(tree, node);
        let end = self.open_before(tree, Span::from(call));
        if Some(first) != tree.next_leaf(node) {
            self.open(tree, Span::from(node).to(end).child(""));
        }
    }

    pub(super) fn visit_value_parameter(&mut self, tree: &Tree, node: NodeId) {
        let mut end = tree.last_leaf_or_self(node);
        if let Some(equals) = tree.child_of_kind(node, EQ) {
            end = self.open_before(tree, Span::from(equals).to(end));
        }
        if self.code_style == CodeStyle::KtlintOfficial
            && let Some(colon) = tree.child_of_kind(node, COLON)
        {
            end = self.open_before(tree, Span::from(colon).to(end));
        }
        let first = skip_annotations(tree, node);
        let is_first_parameter = tree
            .parent(node)
            .and_then(|list| tree.child_of_kind(list, VALUE_PARAMETER))
            == Some(node);
        if Some(first) != tree.first_child(node)
            && !tree
                .prev_siblings(node)
                .any(|n| tree.is_white_space_with_newline(n))
            && is_first_parameter
        {
            self.open(tree, Span::from(first).to(end));
        } else {
            self.open(tree, Span::from(node).to(end).child(""));
        }
    }

    pub(super) fn visit_function(&mut self, tree: &Tree, node: NodeId) {
        let mut end = tree.last_leaf_or_self(node);
        if let Some(body) = tree
            .child_of_kind(node, EQ)
            .or_else(|| tree.child_of_kind(node, BLOCK))
        {
            end = self.open_before(tree, Span::from(body).to(end));
        }
        if let Some(keyword) = tree.child_of_kind(node, WHERE_KEYWORD)
            && let Some(constraints) = tree.next_code_sibling(keyword)
        {
            let width = tree
                .column(keyword)
                .saturating_sub(1 + tree.indent_without_newline(node).len());
            let span = Span::from(including_leading_trivia(tree, keyword))
                .to(tree.last_leaf_or_self(constraints))
                .child(&" ".repeat(width));
            end = self.open_before(tree, span);
        }
        if let Some(return_type) = tree.child_of_kind(node, TYPE_REFERENCE) {
            let span = Span::from(including_leading_trivia(tree, return_type)).to(end);
            end = self.open_before(tree, span);
        }
        self.open(tree, Span::from(node).to(end).child(""));
    }

    pub(super) fn visit_class(&mut self, tree: &Tree, node: NodeId) {
        let mut end = tree.last_leaf_or_self(node);
        if let Some(keyword) = tree.child_of_kind(node, WHERE_KEYWORD)
            && let Some(constraints) = tree.next_code_sibling(keyword)
        {
            let span = Span::from(including_leading_trivia(tree, keyword))
                .to(tree.last_leaf_or_self(constraints));
            end = self.open_before(tree, span);
        }
        let constructor = tree
            .child_of_kind(node, PRIMARY_CONSTRUCTOR)
            .filter(|&n| tree.child_of_kind(n, CONSTRUCTOR_KEYWORD).is_some());
        match constructor {
            Some(constructor) if self.code_style == CodeStyle::KtlintOfficial => {
                let span = Span::from(including_leading_trivia(tree, constructor)).to(end);
                end = self.open_before(tree, span);
            }
            _ => {
                if let Some(end_of_types) = self.open_super_types(tree, node) {
                    end = end_of_types;
                }
            }
        }
        self.open(tree, Span::from(node).to(end).child(""));
    }

    fn open_super_types(&mut self, tree: &Tree, node: NodeId) -> Option<NodeId> {
        let types = tree.child_of_kind(node, SUPER_TYPE_LIST)?;
        let span = Span::from(including_leading_trivia(tree, types))
            .to(tree.last_leaf_or_self(types));
        Some(self.open_before(tree, span))
    }

    pub(super) fn visit_object(&mut self, tree: &Tree, node: NodeId) {
        let end = self
            .open_super_types(tree, node)
            .unwrap_or_else(|| tree.last_leaf_or_self(node));
        self.open(tree, Span::from(node).to(end).child(""));
    }

    pub(super) fn visit_brace(&mut self, tree: &Tree, brace: NodeId) {
        let Some(closing) = tree.next_siblings(brace).find(|&n| tree.kind(n) == RBRACE) else {
            return;
        };
        self.open(tree, Span::from(brace).to(closing).first("").last(""));
        let Some(arrow) = tree
            .parent(brace)
            .filter(|&n| tree.kind(n) == FUNCTION_LITERAL)
            .and_then(|n| tree.child_of_kind(n, ARROW))
        else {
            return;
        };
        self.open(tree, Span::from(arrow).to(closing).last(""));
        let parameters = self.lambda_parameter_indent(tree, arrow);
        let end = tree.prev_code_leaf(arrow).unwrap_or(arrow);
        self.open(tree, Span::from(brace).to(end).child(&parameters));
    }

    fn lambda_parameter_indent(&self, tree: &Tree, arrow: NodeId) -> String {
        let unit = self.config.indent();
        let starts_on_new_line = tree
            .find_parent(arrow, FUNCTION_LITERAL)
            .and_then(|n| tree.child_of_kind(n, VALUE_PARAMETER_LIST))
            .is_some_and(|list| {
                tree.prev_siblings(list)
                    .any(|n| tree.text_contains(n, '\n'))
            });
        if starts_on_new_line {
            return if self.code_style == CodeStyle::KtlintOfficial {
                unit.to_string()
            } else {
                unit.repeat(2)
            };
        }
        match tree.parent(arrow) {
            Some(literal) if tree.is_part_of(arrow, CALL_EXPRESSION) => {
                let width: usize = tree
                    .leaves_backward(literal)
                    .take_while(|&n| !tree.is_white_space_with_newline(n))
                    .map(|n| crate::syntax::utf16_len(&tree.text(n)))
                    .sum();
                // Two more for the `{ ` in front of the parameters.
                " ".repeat(width + 2)
            }
            _ => unit.repeat(2),
        }
    }

    pub(super) fn visit_bracket(&mut self, tree: &Tree, bracket: NodeId) {
        let Some(closing) = tree
            .parent(bracket)
            .filter(|&n| tree.kind(n) != ANNOTATION)
            .and_then(|n| tree.child_of_kind(n, RBRACKET))
        else {
            return;
        };
        self.open(tree, Span::from(bracket).to(closing).first("").last(""));
    }

    pub(super) fn visit_where(&mut self, tree: &Tree, keyword: NodeId) {
        let Some(constraints) = tree.next_code_sibling(keyword) else {
            return;
        };
        if !tree.is_newline_space(tree.prev_leaf(keyword)) {
            self.stack.activate();
        }
        let span = Span::from(keyword)
            .to(tree.last_leaf_or_self(constraints))
            .child(TYPE_CONSTRAINT_INDENT);
        self.open(tree, span);
    }

    pub(super) fn visit_kdoc(&mut self, tree: &Tree, kdoc: NodeId) {
        if let Some(from) = tree
            .child_of_kind(kdoc, KDOC_START)
            .and_then(|n| tree.next_leaf(n))
        {
            let span = Span::from(from).to(tree.last_leaf_or_self(kdoc)).child(" ");
            self.open(tree, span);
        }
    }

    /// Property accessors and type aliases.
    pub(super) fn visit_accessor(&mut self, tree: &Tree, node: NodeId) {
        let mut end = tree.last_leaf_or_self(node);
        if let Some(equals) = tree.child_of_kind(node, EQ) {
            end = self.open_before(tree, Span::from(equals).to(end));
        }
        self.open(tree, Span::from(node).to(end).child(""));
    }

    pub(super) fn visit_destructuring(&mut self, tree: &Tree, node: NodeId) {
        let mut end = tree.last_leaf_or_self(node);
        if let Some(equals) = tree.child_of_kind(node, EQ) {
            end = self.open_before(tree, Span::from(equals).to(end));
        }
        if tree.child_of_kind(node, RPAR).is_some() {
            self.open(tree, Span::from(node).to(end).last(""));
        }
    }
}
