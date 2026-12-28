//! ktlint's `indent`.

mod context;
mod declarations;

use self::context::{ContextStack, Span};
use crate::editorconfig::CodeStyle;
use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta, RunAfter};
use crate::syntax::SyntaxKind::*;
use crate::syntax::token_sets::COMMENTS;
use crate::syntax::{IndentConfig, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("indent")
        .run_after(const { &[
            RunAfter::regardless("class-signature"),
            RunAfter::regardless("function-signature"),
            RunAfter::regardless("trailing-comma-on-call-site"),
            RunAfter::regardless("trailing-comma-on-declaration-site"),
        ] })
        .run_as_late_as_possible(),
    create: || Box::new(Indent::default()),
};

#[derive(Default)]
struct Indent {
    code_style: CodeStyle,
    config: IndentConfig,
    stack: ContextStack,
}

impl Indent {
    fn open_context(&mut self, tree: &Tree, node: NodeId) {
        let official = self.code_style == CodeStyle::KtlintOfficial;
        let kind = tree.kind(node);
        let parent = tree.parent_kind(node);
        let comment_before_super_types = tree.is_part_of_comment(node)
            && tree
                .next_code_sibling(node)
                .is_some_and(|n| tree.kind(n) == SUPER_TYPE_LIST);
        match kind {
            CONTEXT_RECEIVER_LIST | LONG_STRING_TEMPLATE_ENTRY | STRING_TEMPLATE
            | VALUE_ARGUMENT_LIST => {
                self.open(tree, Span::from(node).last(""));
            }
            SUPER_TYPE_LIST if !follows_comment(tree, node) => {
                if official {
                    self.visit_super_types(tree, node, node);
                }
            }
            _ if comment_before_super_types => {
                if official && let Some(types) = tree.next_code_leaf(node) {
                    self.visit_super_types(tree, node, types);
                }
            }
            VALUE_ARGUMENT => {
                if official || self.code_style == CodeStyle::AndroidStudio {
                    self.open(tree, Span::from(node).last(""));
                }
            }
            SECONDARY_CONSTRUCTOR => self.visit_secondary_constructor(tree, node),
            PARENTHESIZED => {
                if official {
                    self.open(tree, Span::from(node).last(""));
                } else if tree.parent(node).and_then(|n| tree.parent_kind(n)) != Some(IF) {
                    self.open(tree, Span::from(node));
                }
            }
            TYPE_ARGUMENT_LIST | TYPE_PARAMETER_LIST => {
                let span = Span::from(node);
                self.open(tree, if official { span.last("") } else { span });
            }
            BINARY_WITH_TYPE | USER_TYPE | IS_EXPRESSION | PREFIX_EXPRESSION
            | POSTFIX_EXPRESSION => {
                self.open(tree, Span::from(node));
            }
            DELEGATED_SUPER_TYPE_ENTRY | ANNOTATED_EXPRESSION | TYPE_REFERENCE => {
                self.open(tree, Span::from(node).child(""));
            }
            LBRACE => self.visit_brace(tree, node),
            VALUE_PARAMETER_LIST if parent != Some(FUNCTION_LITERAL) => {
                self.open(tree, Span::from(node).last(""));
            }
            VALUE_PARAMETER => self.visit_value_parameter(tree, node),
            FUN => self.visit_function(tree, node),
            CLASS => self.visit_class(tree, node),
            OBJECT_DECLARATION => self.visit_object(tree, node),
            IDENTIFIER if parent == Some(PROPERTY) => {
                if let Some(property) = tree.parent(node) {
                    let end = tree.last_leaf_or_self(property);
                    self.open(tree, Span::from(node).to(end));
                }
            }
            WHERE_KEYWORD
                if tree
                    .next_code_sibling(node)
                    .is_some_and(|n| tree.kind(n) == TYPE_CONSTRAINT_LIST) =>
            {
                self.visit_where(tree, node);
            }
            KDOC => self.visit_kdoc(tree, node),
            PROPERTY_ACCESSOR | TYPEALIAS => self.visit_accessor(tree, node),
            LBRACKET => self.visit_bracket(tree, node),
            DESTRUCTURING_DECLARATION => self.visit_destructuring(tree, node),
            _ => {}
        }
    }

    fn visit_super_types(&mut self, tree: &Tree, node: NodeId, types: NodeId) {
        let after_multiline_constructor = tree
            .parent(types)
            .filter(|&n| tree.kind(n) == CLASS)
            .and_then(|n| tree.child_of_kind(n, PRIMARY_CONSTRUCTOR))
            .is_some_and(|n| tree.text_contains(n, '\n'));
        if after_multiline_constructor {
            self.open(tree, Span::from(node).activated());
        }
    }

    /// The indent the line that `space` ends has to get.
    fn expected_indent(&self, tree: &Tree, space: NodeId) -> String {
        let Some(context) = self.stack.top() else {
            return String::new();
        };
        let next = tree.next_leaf(space);
        let first = tree.first_leaf_or_self(context.from);
        let child = if space == first || next == Some(first) {
            &context.first_child_indent
        } else if space == context.to || next == Some(context.to) {
            &context.last_child_indent
        } else {
            &context.child_indent
        };
        format!("{}{child}", context.node_indent)
    }

    fn visit_new_line(&self, space: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if ignores_indent(tree, space) {
            return;
        }
        let text = tree.text(space).into_owned();
        let (lines, actual) = text.rsplit_once('\n').unwrap_or((text.as_str(), ""));
        let expected = self.expected_indent(tree, space);
        if actual == expected {
            return;
        }
        let at = tree.start_offset(space) + text.len() - actual.len();
        let message = format!(
            "Unexpected indentation ({}) (should be {})",
            actual.len(),
            expected.len()
        );
        let new = format!("{lines}\n{expected}");
        let _ = cx.fix(at, message, |tree| tree.replace_text(space, &new));
    }
}

fn follows_comment(tree: &Tree, node: NodeId) -> bool {
    tree.prev_siblings(node)
        .find(|&n| !tree.is_white_space(n))
        .is_some_and(|n| tree.is_part_of_comment(n))
}

/// Raw strings and comments may start at column 0.
fn ignores_indent(tree: &Tree, space: NodeId) -> bool {
    let Some(next) = tree.next_leaf(space) else {
        return false;
    };
    let ends_in_newline = tree.text(space).ends_with('\n');
    if ends_in_newline && tree.kind(next) == OPEN_QUOTE && tree.text(next) == "\"\"\"" {
        return true;
    }
    tree.is_part_of_any(next, &COMMENTS)
        && (ends_in_newline
            || (tree.kind(next) == BLOCK_COMMENT && tree.text_contains(next, '\n')))
}

impl Rule for Indent {
    fn before_first_node(&mut self, cx: &mut RuleContext<'_>) {
        let config = cx.config();
        self.code_style = config.code_style;
        self.config = config.indent_config();
        self.stack.clear();
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        if self.config.disabled() {
            return;
        }
        let tree = cx.tree();
        if tree.kind(node) == FILE {
            if let Some(space) = tree
                .next_leaf(node)
                .filter(|&n| tree.is_white_space_without_newline(n))
            {
                let at = tree.start_offset(node);
                let _ = cx.fix(at, "Unexpected indentation", |tree| tree.remove(space));
            }
            let span = Span::from(node)
                .node_indent("")
                .child("")
                .activated();
            self.open(cx.tree(), span);
        }
        let tree = cx.tree();
        if tree.is_white_space_with_newline(node) {
            self.stack.activate();
            self.visit_new_line(node, cx);
        } else {
            self.open_context(tree, node);
        }
    }

    fn after_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        self.stack.close(cx.tree(), node);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn a_locked_line_keeps_its_indent() {
        let source = "fun a() {\n  b()\n  c()\n}\n";
        assert_eq!(
            format_line(ENTRY, source, 2),
            "fun a() {\n    b()\n  c()\n}\n"
        );
    }
}
