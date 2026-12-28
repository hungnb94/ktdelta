//! ktlint's `annotation`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use std::collections::HashSet;

use crate::editorconfig::CodeStyle;
use crate::engine::RunAfter;
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("annotation").run_after(const { &[RunAfter::regardless("enum-wrapping")] }),
    create: || Box::new(Annotation::default()),
};

#[derive(Default)]
struct Annotation {
    official: bool,
    indent: IndentConfig,
    /// Names of annotations whose parameters do not force a line.
    exempt: HashSet<String>,
}

fn annotation_entries(tree: &Tree, list: NodeId) -> Vec<NodeId> {
    tree.children(list)
        .filter(|&n| tree.kind(n) == ANNOTATION_ENTRY)
        .collect()
}

/// Whether an entry precedes `node` with no line break between them.
fn follows_entry_on_line(tree: &Tree, node: NodeId) -> bool {
    tree.prev_siblings(node)
        .take_while(|&n| !tree.is_white_space_with_newline(n))
        .any(|n| tree.kind(n) == ANNOTATION_ENTRY)
}

/// A newline with the indent of what precedes the owner of the list.
fn newline_with_indent(tree: &Tree, list: NodeId) -> String {
    let text = tree
        .parent(list)
        .and_then(|owner| tree.prev_sibling(owner))
        .map(|n| tree.text(n).into_owned())
        .unwrap_or_default();
    format!("\n{}", text.rsplit('\n').next().unwrap_or_default())
}

/// Whether the space in front of `node` holds no line break.
fn is_inline_before(tree: &Tree, node: NodeId) -> bool {
    !tree.is_newline_space(tree.prev_leaf(node))
}

impl Annotation {
    fn has_wrapping_parameters(&self, tree: &Tree, entry: NodeId) -> bool {
        if self.exempt.contains("*") || tree.kind(entry) != ANNOTATION_ENTRY {
            return false;
        }
        if tree.child_of_kind(entry, VALUE_ARGUMENT_LIST).is_none() {
            return false;
        }
        let name = tree
            .child_of_kind(entry, CONSTRUCTOR_CALLEE)
            .and_then(|n| tree.child_of_kind(n, TYPE_REFERENCE))
            .and_then(|n| tree.child_of_kind(n, USER_TYPE))
            .and_then(|n| tree.child_of_kind(n, REFERENCE_EXPRESSION))
            .map(|n| tree.text(n).into_owned());
        name.is_none_or(|name| !self.exempt.contains(&name))
    }

    fn is_before_constructor(&self, tree: &Tree, list: NodeId) -> bool {
        self.official
            && tree.child_of_kind(list, ANNOTATION_ENTRY).is_some()
            && tree.is_before_code_sibling(list, CONSTRUCTOR_KEYWORD)
    }

    fn should_wrap(&self, tree: &Tree, list: NodeId) -> bool {
        let in_parameter_or_argument = matches!(
            tree.parent_kind(list),
            Some(VALUE_PARAMETER | VALUE_ARGUMENT)
        );
        let with_parameters = !in_parameter_or_argument
            && tree.children(list).any(|entry| {
                let receiver = tree
                    .child_of_kind(entry, ANNOTATION_TARGET)
                    .is_some_and(|n| tree.text(n) == "receiver");
                self.has_wrapping_parameters(tree, entry) && !receiver
            });
        let several_on_line = !in_parameter_or_argument
            && tree.kind(list) != ANNOTATION
            && annotation_entries(tree, list)
                .last()
                .is_some_and(|&last| follows_entry_on_line(tree, last));
        with_parameters || several_on_line || self.is_before_constructor(tree, list)
    }

    fn visit_list(&self, list: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if !self.should_wrap(tree, list) {
            return;
        }
        let kind = tree.kind(list);
        let expected = if kind == ANNOTATED_EXPRESSION {
            self.indent.sibling_indent_of(tree, list)
        } else if self.is_before_constructor(tree, list) {
            self.indent
                .sibling_indent_of(tree, tree.parent(list).unwrap_or(list))
        } else {
            self.indent.parent_indent_of(tree, list)
        };
        let wrapped: Vec<NodeId> = annotation_entries(tree, list)
            .into_iter()
            .filter(|&entry| {
                let shares_line = tree
                    .prev_siblings(entry)
                    .take_while(|&n| {
                        !tree.is_white_space_with_newline(n)
                            && !self.has_wrapping_parameters(tree, n)
                    })
                    .any(|n| tree.kind(n) == ANNOTATION_ENTRY);
                self.has_wrapping_parameters(tree, entry) || !shares_line
            })
            .collect();
        for (index, entry) in wrapped.into_iter().enumerate() {
            let tree = cx.tree();
            let Some(previous) = tree.prev_leaf(entry) else {
                continue;
            };
            let after_class_parameters = index == 0
                && self.official
                && tree.parent_kind(previous) == Some(CLASS)
                && tree
                    .prev_code_sibling(previous)
                    .filter(|&n| tree.kind(n) == COLON)
                    .and_then(|n| tree.prev_code_leaf(n))
                    .filter(|&n| tree.kind(n) == RPAR)
                    .is_some_and(|n| tree.is_newline_space(tree.prev_leaf(n)));
            if after_class_parameters || tree.is_white_space_with_newline(previous) {
                continue;
            }
            let before = tree.text(previous).into_owned();
            let lines = before.rfind('\n').map_or("", |at| &before[..at]);
            let text = format!("{lines}{expected}");
            let at = tree.start_offset(previous);
            let _ = cx.fix(at, "Expected newline before annotation", |tree| {
                tree.upsert_whitespace_before(previous, &text);
            });
        }
        let tree = cx.tree();
        if let Some(previous) = annotation_entries(tree, list)
            .last()
            .and_then(|&last| tree.next_code_leaf(tree.last_leaf_or_self(last)))
            .and_then(|n| tree.prev_leaf(n))
            .filter(|&n| !tree.is_white_space_with_newline(n))
        {
            let at = tree.start_offset(previous);
            let _ = cx.fix(at, "Expected newline after last annotation", |tree| {
                tree.upsert_whitespace_after(previous, &expected);
            });
        }
        let tree = cx.tree();
        if kind != ANNOTATED_EXPRESSION
            || tree.is_before_code_sibling(list, OPERATION_REFERENCE)
        {
            return;
        }
        if let Some(leaf) = tree
            .next_code_leaf(tree.last_leaf_or_self(list))
            .and_then(|n| tree.prev_leaf(n))
            .filter(|&n| !tree.is_white_space_with_newline(n))
        {
            let text = tree.indent(list);
            let at = tree.start_offset(leaf);
            let _ = cx.fix(at, "Expected newline", |tree| {
                tree.upsert_whitespace_before(leaf, &text);
            });
        }
    }

    fn visit_type_arguments(&self, list: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let projections: Vec<NodeId> = tree
            .children(list)
            .filter(|&n| tree.kind(n) == TYPE_PROJECTION)
            .collect();
        let wanted = projections.iter().any(|&projection| {
            tree.child_of_kind(projection, TYPE_REFERENCE)
                .and_then(|n| tree.child_of_kind(n, MODIFIER_LIST))
                .is_some_and(|modifiers| self.should_wrap(tree, modifiers))
        });
        if !wanted {
            return;
        }
        for projection in projections {
            let tree = cx.tree();
            if is_inline_before(tree, projection) {
                let text = self.indent.child_indent_of(tree, list);
                let at = tree.start_offset(projection).saturating_sub(1);
                let _ = cx.fix(at, "Expected newline", |tree| {
                    tree.upsert_whitespace_before(projection, &text);
                });
            }
        }
        let tree = cx.tree();
        if let Some(close) = tree
            .child_of_kind(list, GT)
            .filter(|&n| is_inline_before(tree, n))
        {
            let text = self.indent.child_indent_of(tree, list);
            let at = tree.start_offset(close);
            let _ = cx.fix(at, "Expected newline", |tree| {
                tree.upsert_whitespace_before(close, &text);
            });
        }
    }

    fn visit_entry(&self, entry: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let Some(list) = tree.parent(entry) else {
            return;
        };
        let first = tree.child_of_kind(list, ANNOTATION_ENTRY);
        let after_other_line = tree
            .prev_siblings(entry)
            .take_while(|&n| Some(n) != first)
            .any(|n| tree.is_white_space_with_newline(n));
        if !follows_entry_on_line(tree, entry) || !after_other_line {
            return;
        }
        let text = newline_with_indent(tree, list);
        let leaf = tree.first_leaf_or_self(entry);
        let at = tree.start_offset(entry);
        let message = "All annotations should either be on a single line or all annotations \
                       should be on a separate line";
        let _ = cx.fix(at, message, |tree| {
            tree.upsert_whitespace_before(leaf, &text);
        });
    }

    fn visit_file_list(&self, list: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let Some(code) = tree.next_code_leaf(tree.last_leaf_or_self(list)) else {
            return;
        };
        let separated = tree
            .prev_leaf_where(code, |n| tree.is_white_space(n))
            .is_some_and(|n| tree.text(n) == "\n\n");
        if !separated {
            let at = tree.start_offset(code);
            let message = "File annotations should be separated from file contents with a blank \
                           line";
            let _ = cx.fix(at, message, |tree| {
                tree.upsert_whitespace_before(code, "\n\n");
            });
        }
    }

    /// `@[...]` annotations stand on their own line.
    fn visit_bracketed(&self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let is_entry = |n: NodeId| tree.kind(n) == ANNOTATION_ENTRY;
        let followed = tree.next_siblings(node).any(is_entry);
        let preceded = tree.prev_siblings(node).any(is_entry);
        let shares_next = followed
            && !tree
                .next_siblings(node)
                .take_while(|&n| !is_entry(n))
                .any(|n| tree.is_white_space_with_newline(n));
        let shares_previous = preceded
            && !tree
                .prev_siblings(node)
                .take_while(|&n| !is_entry(n))
                .any(|n| tree.is_white_space_with_newline(n));
        let Some(list) = tree.parent(node) else {
            return;
        };
        if !shares_next && !shares_previous {
            return;
        }
        let text = newline_with_indent(tree, list);
        let at = tree.start_offset(node);
        let message = "@[...] style annotations should be on a separate line from other \
                       annotations.";
        let _ = cx.fix(at, message, |tree| {
            if followed {
                tree.upsert_whitespace_after(node, &text);
            } else {
                tree.upsert_whitespace_before(node, &text);
            }
        });
    }
}

impl Rule for Annotation {
    fn interests(&self) -> KindSet {
        KindSet::new(&[
            FILE_ANNOTATION_LIST,
            ANNOTATED_EXPRESSION,
            MODIFIER_LIST,
            ANNOTATION,
            ANNOTATION_ENTRY,
            TYPE_ARGUMENT_LIST,
        ])
    }

    fn before_first_node(&mut self, cx: &mut RuleContext<'_>) {
        let config = cx.config();
        self.official = config.code_style == CodeStyle::KtlintOfficial;
        self.indent = config.indent_config();
        self.exempt = config.annotations_handled_as_without_parameters.clone();
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        match cx.tree().kind(node) {
            FILE_ANNOTATION_LIST => {
                self.visit_list(node, cx);
                self.visit_file_list(node, cx);
            }
            ANNOTATED_EXPRESSION | MODIFIER_LIST => self.visit_list(node, cx),
            ANNOTATION => self.visit_bracketed(node, cx),
            ANNOTATION_ENTRY => self.visit_entry(node, cx),
            TYPE_ARGUMENT_LIST => self.visit_type_arguments(node, cx),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn splitting_a_locked_line_is_skipped() {
        let source = "@Foo(1) fun a() = 1\n\nval b = 2\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
    }
}
