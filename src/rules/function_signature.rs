//! ktlint's `function-signature`.

use crate::editorconfig::{BodyExpressionWrapping, CodeStyle, OFF};
use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta, RunAfter};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree, utf16_len};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("function-signature")
        .run_after(
            const {
                &[
                    RunAfter::regardless("type-parameter-comment"),
                    RunAfter::regardless("type-argument-comment"),
                    RunAfter::regardless("value-parameter-comment"),
                    RunAfter::regardless("context-receiver-wrapping"),
                ]
            },
        )
        .run_as_late_as_possible(),
    create: || Box::new(FunctionSignature::default()),
};

#[derive(Default)]
struct FunctionSignature {
    official: bool,
    indent: IndentConfig,
    max_line_length: usize,
    force_multiline_at: usize,
    body_wrapping: Option<BodyExpressionWrapping>,
}

fn parameters(tree: &Tree, list: NodeId) -> Vec<NodeId> {
    tree.children(list)
        .filter(|&n| tree.kind(n) == VALUE_PARAMETER)
        .collect()
}

fn space_before(tree: &Tree, node: NodeId) -> Option<NodeId> {
    tree.prev_leaf(node).filter(|&n| tree.is_white_space(n))
}

fn length_of(tree: &Tree, node: Option<NodeId>) -> isize {
    node.map_or(0, |n| utf16_len(&tree.text(n)) as isize)
}

fn joined(tree: &Tree, leaves: &[NodeId]) -> String {
    leaves.iter().map(|&n| tree.text(n)).collect()
}

fn leaves_of(tree: &Tree, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
    tree.descendants(node).filter(|&n| tree.is_leaf(n))
}

fn first_code_leaf(tree: &Tree, fun: NodeId) -> Option<NodeId> {
    let Some(modifiers) = tree.child_of_kind(fun, MODIFIER_LIST) else {
        return tree.next_code_leaf(fun);
    };
    for child in tree.children(modifiers) {
        match tree.kind(child) {
            CONTEXT_RECEIVER_LIST => {
                let after = tree.next_leaf(tree.last_leaf_or_self(child));
                return match after.filter(|&n| tree.is_white_space_with_newline(n)) {
                    Some(space) => tree.next_leaf(space),
                    None => Some(tree.first_leaf_or_self(child)),
                };
            }
            ANNOTATION | ANNOTATION_ENTRY | WHITE_SPACE => {}
            _ => return Some(tree.first_leaf_or_self(child)),
        }
    }
    tree.next_code_sibling(modifiers)
        .map(|n| tree.first_leaf_or_self(n))
}

/// The leaves from the start of the signature up to the start of the body.
fn signature_leaves(tree: &Tree, fun: NodeId) -> Vec<NodeId> {
    let first = first_code_leaf(tree, fun);
    let block_start = tree
        .child_of_kind(fun, BLOCK)
        .and_then(|n| tree.first_child(n));
    let equals = tree.child_of_kind(fun, EQ);
    let mut leaves = leaves_of(tree, fun).skip_while(|&n| Some(n) != first);
    let mut found: Vec<NodeId> = leaves.next().into_iter().collect();
    for leaf in leaves {
        found.push(leaf);
        if Some(leaf) == block_start || Some(leaf) == equals {
            break;
        }
    }
    found
}

/// Whether the last line of the signature is `) =`.
fn ends_multiline_without_return_type(tree: &Tree, fun: NodeId) -> bool {
    let text = joined(tree, &signature_leaves(tree, fun));
    text.rsplit('\n').next().is_some_and(|line| {
        line.strip_suffix(") =")
            .is_some_and(|indent| indent.chars().all(char::is_whitespace))
    })
}

fn is_multiline_string_template(tree: &Tree, body: &[NodeId]) -> bool {
    body.iter()
        .copied()
        .find(|&n| tree.is_code(n))
        .is_some_and(|n| {
            tree.kind(n) == OPEN_QUOTE
                && tree
                    .next_leaf(n)
                    .is_some_and(|next| tree.text(next).starts_with('\n'))
        })
}

/// The length of the signature line that ends in the opening of the body.
fn last_line_length(tree: &Tree, fun: NodeId) -> isize {
    let close = tree
        .child_of_kind(fun, VALUE_PARAMETER_LIST)
        .and_then(|n| tree.child_of_kind(n, RPAR));
    let tail: usize = signature_leaves(tree, fun)
        .into_iter()
        .skip_while(|&n| Some(n) != close)
        .map(|n| utf16_len(&tree.text(n)))
        .sum();
    (utf16_len(&tree.indent_without_newline(fun)) + tail) as isize
}

/// Returns how much longer the signature would get when `dry_run`.
fn fix_space_before_block(fun: NodeId, cx: &mut RuleContext<'_>, dry_run: bool) -> isize {
    let tree = cx.tree();
    let Some(block) = tree
        .child_of_kind(fun, BLOCK)
        .filter(|&n| tree.child_of_kind(n, LBRACE).is_some())
    else {
        return 0;
    };
    let space = space_before(tree, block);
    if space.is_some_and(|n| tree.text(n) == " ") {
        return 0;
    }
    if dry_run {
        return 1 - length_of(tree, space);
    }
    let at = tree.start_offset(block);
    let _ = cx.fix(at, "Expected a single space before body block", |tree| {
        tree.upsert_whitespace_before(block, " ");
    });
    0
}

impl FunctionSignature {
    fn visit_function(&self, fun: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let Some(list) = tree.child_of_kind(fun, VALUE_PARAMETER_LIST) else {
            return;
        };
        let has_comment = signature_leaves(tree, fun)
            .into_iter()
            .any(|n| matches!(tree.kind(n), EOL_COMMENT | BLOCK_COMMENT));
        if has_comment {
            return;
        }
        let parameters = parameters(tree, list);
        let force_multiline = parameters.len() >= self.force_multiline_at
            || parameters.iter().any(|&n| tree.text_contains(n, '\n'))
            || (self.official
                && parameters.iter().any(|&n| {
                    tree.child_of_kind(n, MODIFIER_LIST)
                        .is_some_and(|m| tree.child_of_kind(m, ANNOTATION_ENTRY).is_some())
                }));
        let has_block_body = tree.child_of_kind(fun, EQ).is_none();
        if self.max_line_length == OFF {
            let single_line = !force_multiline
                && !signature_leaves(tree, fun)
                    .into_iter()
                    .any(|n| tree.text_contains(n, '\n'));
            self.fix_parameter_list(fun, list, cx, !single_line, false);
            self.fix_body_expression(fun, cx, isize::MAX);
            return;
        }
        let max = self.max_line_length as isize;
        let single_line_length = self.single_line_length(fun, list, cx);
        let multiline = force_multiline || (!parameters.is_empty() && single_line_length > max);
        self.fix_parameter_list(fun, list, cx, multiline, false);
        if has_block_body {
            fix_space_before_block(fun, cx, false);
        } else {
            let used = if multiline {
                last_line_length(cx.tree(), fun)
            } else {
                single_line_length
            };
            self.fix_body_expression(fun, cx, max - used);
        }
    }

    fn single_line_length(&self, fun: NodeId, list: NodeId, cx: &mut RuleContext<'_>) -> isize {
        let tree = cx.tree();
        let length = utf16_len(&tree.indent_without_newline(fun))
            + utf16_len(&joined(tree, &signature_leaves(tree, fun)));
        let has_block_body = tree.child_of_kind(fun, EQ).is_none();
        let parameters = self.fix_parameter_list(fun, list, cx, false, true);
        let block = if has_block_body {
            fix_space_before_block(fun, cx, true)
        } else {
            0
        };
        length as isize + parameters + block
    }

    fn fix_parameter_list(
        &self,
        fun: NodeId,
        list: NodeId,
        cx: &mut RuleContext<'_>,
        multiline: bool,
        dry_run: bool,
    ) -> isize {
        if parameters(cx.tree(), list).is_empty() {
            let tree = cx.tree();
            let Some(space) = tree
                .children(list)
                .find(|&n| !matches!(tree.kind(n), LPAR | RPAR))
            else {
                return 0;
            };
            if dry_run {
                return -length_of(tree, Some(space));
            }
            let at = tree.start_offset(space);
            let _ = cx.fix(
                at,
                "No whitespace expected in empty parameter list",
                |tree| {
                    tree.remove(space);
                },
            );
            return 0;
        }
        let mut correction = self.fix_before_first_parameter(fun, list, cx, multiline, dry_run);
        correction += self.fix_between_parameters(fun, list, cx, multiline, dry_run);
        correction + fix_before_closing_parenthesis(fun, list, cx, multiline, dry_run)
    }

    fn fix_before_first_parameter(
        &self,
        fun: NodeId,
        list: NodeId,
        cx: &mut RuleContext<'_>,
        multiline: bool,
        dry_run: bool,
    ) -> isize {
        let tree = cx.tree();
        let Some(&parameter) = parameters(tree, list).first() else {
            return 0;
        };
        let Some(first) = tree.first_child(parameter) else {
            return 0;
        };
        let space = space_before(tree, first);
        if multiline {
            let indent = self.indent.child_indent_of(tree, fun);
            if space.is_none_or(|n| tree.text(n) != indent.as_str()) {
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
        fun: NodeId,
        list: NodeId,
        cx: &mut RuleContext<'_>,
        multiline: bool,
        dry_run: bool,
    ) -> isize {
        let mut correction = 0;
        let rest: Vec<NodeId> = parameters(cx.tree(), list).into_iter().skip(1).collect();
        for parameter in rest {
            let tree = cx.tree();
            let Some(first) = tree.first_child(parameter) else {
                continue;
            };
            let space = space_before(tree, first);
            let (text, at, message) = if multiline {
                (
                    self.indent.child_indent_of(tree, fun),
                    tree.start_offset(parameter),
                    "Parameter should start on a newline",
                )
            } else {
                (
                    " ".to_string(),
                    tree.start_offset(first),
                    "Single whitespace expected before parameter",
                )
            };
            if space.is_some_and(|n| tree.text(n) == text.as_str()) {
                continue;
            }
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

    fn fix_body_expression(&self, fun: NodeId, cx: &mut RuleContext<'_>, remaining: isize) {
        let tree = cx.tree();
        let Some(start) = tree.child_of_kind(fun, EQ).and_then(|n| tree.next_leaf(n)) else {
            return;
        };
        let body: Vec<NodeId> = leaves_of(tree, fun).skip_while(|&n| n != start).collect();
        let space = body.first().copied().filter(|&n| tree.is_white_space(n));
        let expression: Vec<NodeId> = body
            .iter()
            .copied()
            .skip_while(|&n| tree.is_white_space(n))
            .collect();
        let Some(&first) = expression.first() else {
            return;
        };
        let text = joined(tree, &expression);
        let lines = text.split('\n').count();
        let first_length = utf16_len(text.split('\n').next().unwrap_or_default()) as isize;
        let wrapping = self
            .body_wrapping
            .unwrap_or(BodyExpressionWrapping::Default);
        let always = wrapping == BodyExpressionWrapping::Always;
        let multiline = wrapping == BodyExpressionWrapping::Multiline;
        if let Some(space) = space.filter(|&n| tree.is_white_space_with_newline(n)) {
            if tree
                .next_code_sibling(start)
                .is_some_and(|n| tree.kind(n) == ANNOTATED_EXPRESSION)
            {
                return;
            }
            let merge = !always
                && first_length < remaining
                && ((wrapping == BodyExpressionWrapping::Default
                    && !is_multiline_string_template(tree, &expression))
                    || (multiline && lines == 1)
                    || ends_multiline_without_return_type(tree, fun));
            if merge {
                let at = tree.start_offset(space);
                let message =
                    "First line of body expression fits on same line as function signature";
                let _ = cx.fix(at, message, |tree| tree.replace_text(space, " "));
            }
            return;
        }
        let at = tree.start_offset(first);
        if ends_multiline_without_return_type(tree, fun)
            && first_length.saturating_add(1) <= remaining
            && !always
        {
            if space.is_none_or(|n| tree.text(n) != " ") {
                let message = "Single whitespace expected before expression body";
                let _ = cx.fix(at, message, |tree| {
                    tree.upsert_whitespace_before(first, " ");
                });
            }
        } else if first_length.saturating_add(1) > remaining || (multiline && lines > 1) || always {
            let indent = self.indent.child_indent_of(tree, fun);
            let _ = cx.fix(at, "Newline expected before expression body", |tree| {
                tree.upsert_whitespace_before(first, &indent);
            });
        }
    }
}

fn fix_before_closing_parenthesis(
    fun: NodeId,
    list: NodeId,
    cx: &mut RuleContext<'_>,
    multiline: bool,
    dry_run: bool,
) -> isize {
    let tree = cx.tree();
    let Some(close) = tree.child_of_kind(list, RPAR) else {
        return 0;
    };
    let space = tree.prev_sibling(close).filter(|&n| tree.is_white_space(n));
    if multiline {
        let indent = tree.indent(fun);
        if space.is_none_or(|n| tree.text(n) != indent.as_str()) {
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

impl Rule for FunctionSignature {
    fn interests(&self) -> KindSet {
        KindSet::new(&[FUN])
    }

    fn before_first_node(&mut self, cx: &mut RuleContext<'_>) {
        self.max_line_length = cx.max_line_length();
        let config = cx.config();
        self.official = config.code_style == CodeStyle::KtlintOfficial;
        self.indent = config.indent_config();
        self.force_multiline_at = config.function_signature_force_multiline_parameters;
        self.body_wrapping = Some(config.function_signature_body_expression_wrapping);
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        if cx.tree().kind(node) == FUN {
            self.visit_function(node, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn wrapping_a_locked_line_is_skipped() {
        let source = "fun foo(a: Int, b: Int) = a\n\nval c = 1\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
    }
}
