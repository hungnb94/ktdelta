//! ktlint's `class-signature`.

use crate::editorconfig::{CodeStyle, OFF};
use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta, RunAfter};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree, utf16_len};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("class-signature")
        .run_after(
            const {
                &[
                    RunAfter::regardless("type-parameter-comment"),
                    RunAfter::regardless("value-parameter-comment"),
                ]
            },
        )
        .run_as_late_as_possible(),
    create: || Box::new(ClassSignature::default()),
};

#[derive(Default)]
struct ClassSignature {
    official: bool,
    indent: IndentConfig,
    max_line_length: usize,
    force_multiline_at: usize,
}

fn parameter_list(tree: &Tree, class: NodeId) -> Option<NodeId> {
    tree.child_of_kind(class, PRIMARY_CONSTRUCTOR)
        .and_then(|n| tree.child_of_kind(n, VALUE_PARAMETER_LIST))
}

fn parameters(tree: &Tree, class: NodeId) -> Vec<NodeId> {
    parameter_list(tree, class)
        .map(|list| {
            tree.children(list)
                .filter(|&n| tree.kind(n) == VALUE_PARAMETER)
                .collect()
        })
        .unwrap_or_default()
}

fn space_before(tree: &Tree, node: NodeId) -> Option<NodeId> {
    tree.prev_leaf(node).filter(|&n| tree.is_white_space(n))
}

fn length_of(tree: &Tree, node: Option<NodeId>) -> isize {
    node.map_or(0, |n| utf16_len(&tree.text(n)) as isize)
}

fn first_in_signature(tree: &Tree, class: NodeId) -> Option<NodeId> {
    let Some(modifiers) = tree.child_of_kind(class, MODIFIER_LIST) else {
        return tree.next_code_leaf(class);
    };
    tree.children(modifiers)
        .find(|&n| {
            !matches!(
                tree.kind(n),
                ANNOTATION | ANNOTATION_ENTRY | WHITE_SPACE | EOL_COMMENT
            )
        })
        .or_else(|| tree.next_code_sibling(modifiers))
}

/// The length of the signature line, with or without the super types.
fn signature_length(tree: &Tree, class: NodeId, exclude_super_types: bool) -> isize {
    let text: usize = signature_leaves(tree, class, exclude_super_types)
        .iter()
        .map(|&n| utf16_len(&tree.text(n)))
        .sum();
    (utf16_len(&tree.indent_without_newline(class)) + text) as isize
}

fn signature_leaves(tree: &Tree, class: NodeId, exclude_super_types: bool) -> Vec<NodeId> {
    let first = first_in_signature(tree, class);
    let last = exclude_super_types
        .then(|| tree.child_of_kind(class, COLON))
        .flatten()
        .or_else(|| {
            tree.child_of_kind(class, CLASS_BODY)
                .and_then(|n| tree.first_child(n))
        });
    let mut leaves = tree
        .descendants(class)
        .filter(|&n| tree.is_leaf(n))
        .skip_while(|&n| Some(n) != first);
    let mut found: Vec<NodeId> = leaves.next().into_iter().collect();
    for leaf in leaves {
        found.push(leaf);
        if Some(leaf) == last {
            break;
        }
    }
    found
}

impl ClassSignature {
    fn visit_class(&self, class: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let parameters = parameters(tree, class);
        let limited = self.max_line_length != OFF;
        let wrap = parameters.len() >= self.force_multiline_at
            || parameters.iter().any(|&n| tree.text_contains(n, '\n'))
            || (self.official
                && parameters.iter().any(|&n| {
                    tree.child_of_kind(n, MODIFIER_LIST)
                        .is_some_and(|m| tree.child_of_kind(m, ANNOTATION_ENTRY).is_some())
                }))
            || (limited && self.exceeds_max_line_length(class, cx, true))
            || (!limited
                && signature_leaves(cx.tree(), class, true)
                    .into_iter()
                    .any(|n| cx.tree().is_white_space_with_newline(n)))
            || parameter_list(cx.tree(), class)
                .is_some_and(|list| cx.tree().child_of_kind(list, EOL_COMMENT).is_some());
        self.fix_parameter_list(class, cx, wrap, false);
        self.fix_super_types(class, cx, wrap);
        fix_class_body(class, cx);
    }

    fn exceeds_max_line_length(
        &self,
        class: NodeId,
        cx: &mut RuleContext<'_>,
        exclude_super_types: bool,
    ) -> bool {
        let length = signature_length(cx.tree(), class, exclude_super_types)
            + self.fix_parameter_list(class, cx, false, true);
        length > self.max_line_length as isize
    }

    /// Returns how much longer the signature would get when `dry_run`.
    fn fix_parameter_list(
        &self,
        class: NodeId,
        cx: &mut RuleContext<'_>,
        multiline: bool,
        dry_run: bool,
    ) -> isize {
        if parameters(cx.tree(), class).is_empty() {
            return self.fix_empty_parameter_list(class, cx, dry_run);
        }
        let mut correction = self.fix_before_first_parameter(class, cx, multiline, dry_run);
        correction += self.fix_between_parameters(class, cx, multiline, dry_run);
        correction + self.fix_before_closing_parenthesis(class, cx, multiline, dry_run)
    }

    fn fix_empty_parameter_list(
        &self,
        class: NodeId,
        cx: &mut RuleContext<'_>,
        dry_run: bool,
    ) -> isize {
        let tree = cx.tree();
        if tree.has_modifier(class, EXPECT_KEYWORD) {
            return 0;
        }
        let delegates_to_it = tree
            .child_of_kind(class, CLASS_BODY)
            .and_then(|n| tree.child_of_kind(n, SECONDARY_CONSTRUCTOR))
            .and_then(|n| tree.child_of_kind(n, CONSTRUCTOR_DELEGATION_CALL))
            .and_then(|n| tree.first_child(n))
            .is_some_and(|n| tree.kind(n) == CONSTRUCTOR_DELEGATION_REFERENCE);
        let Some(list) = parameter_list(tree, class).filter(|&list| {
            !tree.children(list).any(|n| tree.is_part_of_comment(n))
                && !tree.is_after_code_sibling(list, CONSTRUCTOR_KEYWORD)
                && !delegates_to_it
        }) else {
            return 0;
        };
        if dry_run {
            return -length_of(tree, Some(list));
        }
        let at = tree.start_offset(list);
        let _ = cx.fix(at, "No parenthesis expected", |tree| tree.remove(list));
        0
    }

    fn fix_before_first_parameter(
        &self,
        class: NodeId,
        cx: &mut RuleContext<'_>,
        multiline: bool,
        dry_run: bool,
    ) -> isize {
        let tree = cx.tree();
        let Some(list) = parameter_list(tree, class) else {
            return 0;
        };
        let Some(&parameter) = parameters(tree, class).first() else {
            return 0;
        };
        let Some(first) = tree.first_child(parameter) else {
            return 0;
        };
        let space = space_before(tree, first);
        if multiline {
            if space.is_none_or(|n| tree.is_white_space_without_newline(n)) {
                let indent = self.indent.child_indent_of(tree, class);
                if dry_run {
                    return utf16_len(&indent) as isize - length_of(tree, space);
                }
                let at = tree.start_offset(parameter);
                if let Some(open) = tree.first_child(list) {
                    let message = "Newline expected after opening parenthesis";
                    let _ = cx.fix(at, message, |tree| {
                        tree.upsert_whitespace_after(open, &indent);
                    });
                }
            }
        } else if let Some(space) = space {
            if dry_run {
                return -length_of(tree, Some(space));
            }
            let at = tree.start_offset(first);
            let message =
                "No whitespace expected between opening parenthesis and first parameter name";
            let _ = cx.fix(at, message, |tree| tree.remove(space));
        }
        0
    }

    fn fix_between_parameters(
        &self,
        class: NodeId,
        cx: &mut RuleContext<'_>,
        multiline: bool,
        dry_run: bool,
    ) -> isize {
        let mut correction = 0;
        let rest: Vec<NodeId> = parameters(cx.tree(), class).into_iter().skip(1).collect();
        for parameter in rest {
            let tree = cx.tree();
            let Some(first) = tree.first_child(parameter) else {
                continue;
            };
            let space = space_before(tree, first);
            let (text, at, message) = if multiline {
                if !space.is_none_or(|n| tree.is_white_space_without_newline(n)) {
                    continue;
                }
                (
                    self.indent.child_indent_of(tree, class),
                    tree.start_offset(parameter),
                    "Parameter should start on a newline",
                )
            } else {
                if space.is_some_and(|n| tree.text(n) == " ") {
                    continue;
                }
                (
                    " ".to_string(),
                    tree.start_offset(first),
                    "Single whitespace expected before parameter",
                )
            };
            if dry_run {
                correction += utf16_len(&text) as isize - length_of(tree, space);
            } else {
                let _ = cx.fix(at, message, |tree| {
                    tree.upsert_whitespace_before(first, &text);
                });
            }
        }
        correction
    }

    fn fix_before_closing_parenthesis(
        &self,
        class: NodeId,
        cx: &mut RuleContext<'_>,
        multiline: bool,
        dry_run: bool,
    ) -> isize {
        let tree = cx.tree();
        let close = parameter_list(tree, class).and_then(|n| tree.child_of_kind(n, RPAR));
        let space = close
            .and_then(|n| tree.prev_sibling(n))
            .filter(|&n| tree.is_white_space(n));
        if multiline {
            if space.is_none_or(|n| tree.is_white_space_without_newline(n))
                && let Some(close) = close
            {
                let indent = tree.indent(class);
                if dry_run {
                    return utf16_len(&indent) as isize - length_of(tree, space);
                }
                let at = tree.start_offset(close);
                let message = "Newline expected before closing parenthesis";
                let _ = cx.fix(at, message, |tree| {
                    tree.upsert_whitespace_before(close, &indent);
                });
            }
        } else if let Some(space) = space.filter(|&n| {
            tree.next_leaf(n)
                .is_some_and(|next| tree.kind(next) == RPAR)
        }) {
            if dry_run {
                return -length_of(tree, Some(space));
            }
            let at = tree.start_offset(space);
            let message = "No whitespace expected between last parameter and closing parenthesis";
            let _ = cx.fix(at, message, |tree| tree.remove(space));
        }
        0
    }

    fn fix_super_types(&self, class: NodeId, cx: &mut RuleContext<'_>, wrapped: bool) {
        let tree = cx.tree();
        let Some(list) = tree.child_of_kind(class, SUPER_TYPE_LIST) else {
            return;
        };
        let super_types: Vec<NodeId> = tree
            .children(list)
            .filter(|&n| tree.is_code(n) && tree.kind(n) != COMMA)
            .collect();
        let Some(&first_type) = super_types.first() else {
            return;
        };
        let misplaced_call = super_types
            .iter()
            .copied()
            .find(|&n| tree.kind(n) == SUPER_TYPE_CALL_ENTRY)
            .filter(|_| tree.kind(first_type) != SUPER_TYPE_CALL_ENTRY)
            .and_then(|call| {
                let comma = tree.prev_siblings(call).find(|&n| tree.kind(n) == COMMA)?;
                Some((call, comma))
            });
        if let Some((call, comma)) = misplaced_call {
            let at = tree.start_offset(call);
            let _ = cx.fix(at, "Super type call must be first super type", |tree| {
                if let Some(space) = tree.prev_sibling(call).filter(|&n| tree.is_white_space(n)) {
                    tree.remove(space);
                }
                tree.insert(list, call, Some(first_type));
                tree.insert(list, comma, Some(first_type));
            });
        }
        if super_types.len() == 1 {
            self.fix_single_super_type(class, first_type, cx, wrapped);
        } else {
            for (index, &super_type) in super_types.iter().enumerate() {
                self.fix_super_type_in_list(class, super_type, index == 0, cx);
            }
        }
        for super_type in super_types {
            let tree = cx.tree();
            if tree.kind(super_type) == SUPER_TYPE_CALL_ENTRY
                && let Some(space) = tree.child_of_kind(super_type, WHITE_SPACE)
            {
                let at = tree.start_offset(space);
                let _ = cx.fix(at, "No whitespace expected", |tree| tree.remove(space));
            }
        }
    }

    fn fix_single_super_type(
        &self,
        class: NodeId,
        super_type: NodeId,
        cx: &mut RuleContext<'_>,
        wrapped: bool,
    ) {
        let message = "Expected single space before the super type";
        if wrapped {
            let tree = cx.tree();
            let needs_space = space_before(tree, super_type).is_some_and(|space| {
                tree.is_white_space_with_newline(space)
                    && !tree
                        .prev_sibling(space)
                        .is_some_and(|n| tree.kind(n) == EOL_COMMENT)
            });
            if needs_space {
                let at = tree.start_offset(super_type);
                let _ = cx.fix(at, message, |tree| {
                    tree.upsert_whitespace_before(super_type, " ");
                });
            }
            return;
        }
        let Some(first) = cx.tree().first_child(super_type) else {
            return;
        };
        let multiline = cx
            .tree()
            .child_of_kind(class, SUPER_TYPE_LIST)
            .is_some_and(|list| cx.tree().text_contains(list, '\n'))
            || self.exceeds_max_line_length(class, cx, false);
        let tree = cx.tree();
        let space = space_before(tree, first);
        let at = tree.start_offset(first);
        if multiline {
            if space.is_none_or(|n| tree.is_white_space_without_newline(n)) {
                let indent = self.indent.child_indent_of(tree, class);
                let _ = cx.fix(at, "Super type should start on a newline", |tree| {
                    tree.upsert_whitespace_before(first, &indent);
                });
            }
        } else if space.is_none_or(|n| tree.text(n) != " ") {
            let _ = cx.fix(at, message, |tree| {
                tree.upsert_whitespace_before(first, " ");
            });
        }
    }

    fn fix_super_type_in_list(
        &self,
        class: NodeId,
        super_type: NodeId,
        is_first: bool,
        cx: &mut RuleContext<'_>,
    ) {
        let tree = cx.tree();
        let Some(first) = tree.first_child(super_type) else {
            return;
        };
        let space = space_before(tree, first);
        let at = tree.start_offset(first);
        let multiline_constructor = parameter_list(tree, class)
            .and_then(|n| tree.child_of_kind(n, RPAR))
            .and_then(|n| tree.prev_leaf_where(n, |leaf| !tree.is_part_of_comment(leaf)))
            .is_some_and(|n| tree.is_white_space_with_newline(n));
        if is_first && multiline_constructor {
            let after_comment = space
                .and_then(|n| tree.prev_leaf(n))
                .is_some_and(|n| tree.kind(n) == EOL_COMMENT);
            if !after_comment && space.is_none_or(|n| tree.text(n) != " ") {
                let message = "Expected single space before the first super type";
                let _ = cx.fix(at, message, |tree| {
                    tree.upsert_whitespace_before(first, " ");
                });
            }
        } else if space.is_none_or(|n| tree.is_white_space_without_newline(n)) {
            let indent = self.indent.child_indent_of(tree, class);
            let _ = cx.fix(at, "Super type should start on a newline", |tree| {
                tree.upsert_whitespace_before(first, &indent);
            });
        }
    }
}

fn fix_class_body(class: NodeId, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let Some(body) = tree.child_of_kind(class, CLASS_BODY) else {
        return;
    };
    let previous = tree.prev_leaf(body);
    if previous.is_some_and(|n| tree.text(n) == " ") {
        return;
    }
    let at = tree.start_offset(body);
    let _ = cx.fix(at, "Expected a single space before class body", |tree| {
        if let Some(previous) = previous {
            tree.upsert_whitespace_after(previous, " ");
        }
    });
}

impl Rule for ClassSignature {
    fn interests(&self) -> KindSet {
        KindSet::new(&[CLASS])
    }

    fn before_first_node(&mut self, cx: &mut RuleContext<'_>) {
        self.max_line_length = cx.max_line_length();
        let config = cx.config();
        self.official = config.code_style == CodeStyle::KtlintOfficial;
        self.indent = config.indent_config();
        self.force_multiline_at = config.class_signature_force_multiline_parameters;
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        if cx.tree().kind(node) == CLASS {
            self.visit_class(node, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn wrapping_a_locked_line_is_skipped() {
        let source = "class Foo(val a: Int)\n\nval b = 1\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
    }
}
