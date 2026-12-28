//! ktlint's `parameter-list-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree, utf16_len};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("parameter-list-spacing"),
    create: || Box::new(ParameterListSpacing),
};

struct ParameterListSpacing;

fn remove_space(space: NodeId, cx: &mut RuleContext<'_>) {
    let at = cx.tree().start_offset(space);
    let _ = cx.fix(at, "Unexpected whitespace", |tree| tree.remove(space));
}

fn single_space(space: NodeId, cx: &mut RuleContext<'_>) {
    let at = cx.tree().start_offset(space);
    let _ = cx.fix(at, "Expected a single space", |tree| {
        tree.replace_text(space, " ");
    });
}

fn add_space_after(node: NodeId, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let message = format!("Whitespace after '{}' is missing", tree.text(node));
    let at = tree.start_offset(node);
    let _ = cx.fix(at, message, |tree| tree.upsert_whitespace_after(node, " "));
}

/// The length of the line of `node` without a trailing comment.
fn code_line_length(tree: &Tree, node: NodeId) -> usize {
    let line: Vec<NodeId> = tree
        .leaves_on_line(node)
        .into_iter()
        .take_while(|&n| {
            let before_comment = tree.is_white_space_without_newline(n)
                && tree.is_kind(tree.next_leaf(n), EOL_COMMENT);
            !before_comment && tree.kind(n) != EOL_COMMENT
        })
        .collect();
    tree.line_length(&line)
}

/// Whether the type after a line breaking space cannot move up to the colon.
fn type_does_not_fit(tree: &Tree, space: NodeId, max_line_length: usize) -> bool {
    if !tree.is_white_space_with_newline(space) {
        return false;
    }
    let Some(reference) = tree
        .next_code_sibling(space)
        .filter(|&n| tree.kind(n) == TYPE_REFERENCE)
    else {
        return false;
    };
    let text = tree.text(space);
    let indent = utf16_len(text.rsplit('\n').next().unwrap_or(&text));
    (code_line_length(tree, space) + 1 + code_line_length(tree, reference))
        .saturating_sub(indent)
        > max_line_length
}

fn visit_modifier_space(space: NodeId, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let preceding = tree.prev_code_sibling(space).and_then(|previous| {
        if tree.kind(previous) == MODIFIER_LIST {
            tree.last_child(previous)
        } else {
            Some(previous)
        }
    });
    let own_line_annotation = tree.is_white_space_with_newline(space)
        && tree.is_kind(preceding, ANNOTATION_ENTRY);
    if !own_line_annotation && tree.text(space) != " " {
        single_space(space, cx);
    }
}

fn visit_modifier_list(parameter: NodeId, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let Some(list) = tree.child_of_kind(parameter, MODIFIER_LIST) else {
        return;
    };
    let spaces: Vec<NodeId> = tree
        .children(list)
        .filter(|&n| tree.is_white_space(n))
        .collect();
    for space in spaces {
        visit_modifier_space(space, cx);
    }
    let tree = cx.tree();
    if let Some(space) = tree.next_sibling(list)
        && tree.is_white_space(space)
    {
        visit_modifier_space(space, cx);
    }
}

fn visit_parameter(parameter: NodeId, max_line_length: usize, cx: &mut RuleContext<'_>) {
    visit_modifier_list(parameter, cx);
    let tree = cx.tree();
    if let Some(space) = tree
        .child_of_kind(parameter, COLON)
        .and_then(|colon| tree.prev_leaf(colon))
        && tree.is_white_space(space)
    {
        remove_space(space, cx);
    }
    let tree = cx.tree();
    let Some(colon) = tree.child_of_kind(parameter, COLON) else {
        return;
    };
    let Some(space) = tree.next_leaf(colon).filter(|&n| tree.is_white_space(n)) else {
        add_space_after(colon, cx);
        return;
    };
    let annotated_type = tree
        .child_of_kind(parameter, TYPE_REFERENCE)
        .is_some_and(|r| tree.child_of_kind(r, MODIFIER_LIST).is_some());
    let kept = (annotated_type && tree.is_white_space_with_newline(space))
        || type_does_not_fit(tree, space, max_line_length);
    if !kept && tree.text(space) != " " {
        single_space(space, cx);
    }
}

impl Rule for ParameterListSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[VALUE_PARAMETER_LIST])
    }

    fn before_children(&mut self, list: NodeId, cx: &mut RuleContext<'_>) {
        let max_line_length = cx.max_line_length();
        let tree = cx.tree();
        let children: Vec<NodeId> = tree.children(list).collect();
        let total = children
            .iter()
            .filter(|&&n| tree.kind(n) == VALUE_PARAMETER)
            .count();
        let mut seen = 0;
        for &child in &children {
            let tree = cx.tree();
            match tree.kind(child) {
                WHITE_SPACE => {
                    let commented = tree.children(list).any(|n| tree.is_part_of_comment(n));
                    let inline = !tree.is_white_space_with_newline(child);
                    if total == 0 && !commented {
                        remove_space(child, cx);
                    } else if (seen == 0 || seen == total) && inline {
                        if !commented {
                            remove_space(child, cx);
                        }
                    } else if tree
                        .next_code_sibling(child)
                        .is_some_and(|n| tree.kind(n) == COMMA)
                    {
                        remove_space(child, cx);
                    } else if inline && tree.text(child) != " " {
                        single_space(child, cx);
                    }
                }
                COMMA => {
                    let missing = tree
                        .next_leaf(child)
                        .is_some_and(|n| !matches!(tree.kind(n), WHITE_SPACE | RPAR));
                    if missing {
                        add_space_after(child, cx);
                    }
                }
                VALUE_PARAMETER => {
                    seen += 1;
                    visit_parameter(child, max_line_length, cx);
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn only_the_changed_line_is_fixed() {
        assert_eq!(
            format_line(ENTRY, "fun a( x :Int ) = 1\nfun b( x :Int ) = 1\n", 2),
            "fun a( x :Int ) = 1\nfun b(x: Int) = 1\n"
        );
    }
}
