//! ktlint's `type-parameter-list-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("type-parameter-list-spacing"),
    create: || Box::new(TypeParameterListSpacing),
};

struct TypeParameterListSpacing;

fn expect_whitespace(space: NodeId, expected: &str, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let text = tree.text(space).into_owned();
    if text == expected {
        return;
    }
    let at = tree.start_offset(space);
    if expected.is_empty() {
        let _ = cx.fix(at, "No whitespace expected", |tree| tree.remove(space));
        return;
    }
    let message = if !text.contains('\n') && expected.starts_with('\n') {
        "Expected a newline"
    } else if expected == " " {
        "Expected a single space"
    } else {
        return;
    };
    let _ = cx.fix(at, message, |tree| tree.replace_text(space, expected));
}

fn expect_single_space(node: NodeId, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    if tree.text(node) == " " {
        return;
    }
    let at = tree.start_offset(node);
    if tree.is_white_space_with_newline(node) {
        let message = "Expected a single space instead of newline";
        let _ = cx.fix(at, message, |tree| tree.replace_text(node, " "));
    } else {
        let _ = cx.fix(at, "Expected a single space", |tree| {
            tree.upsert_whitespace_before(node, " ");
        });
    }
}

/// The whitespace following `list` whose next code sibling is of `kind`.
fn space_before_sibling(
    list: NodeId,
    kind: crate::syntax::SyntaxKind,
    cx: &RuleContext<'_>,
) -> Option<NodeId> {
    let tree = cx.tree();
    tree.next_sibling(list).filter(|&space| {
        tree.is_white_space(space) && tree.is_before_code_sibling(space, kind)
    })
}

fn space_before(list: NodeId, cx: &RuleContext<'_>) -> Option<NodeId> {
    let tree = cx.tree();
    tree.prev_sibling(list).filter(|&n| tree.is_white_space(n))
}

fn visit_class(list: NodeId, cx: &mut RuleContext<'_>) {
    if let Some(space) = space_before(list, cx) {
        expect_whitespace(space, "", cx);
    }
    if let Some(space) = space_before_sibling(list, PRIMARY_CONSTRUCTOR, cx) {
        let tree = cx.tree();
        let explicit = tree
            .next_code_sibling(space)
            .is_some_and(|n| tree.child_of_kind(n, CONSTRUCTOR_KEYWORD).is_some());
        if !explicit {
            expect_whitespace(space, "", cx);
        } else if !tree.is_white_space_with_newline(space) && tree.text(space) != " " {
            let at = tree.start_offset(space);
            let _ = cx.fix(at, "Expected a single space", |tree| {
                tree.upsert_whitespace_before(space, " ");
            });
        }
    }
    if let Some(space) = space_before_sibling(list, CLASS_BODY, cx) {
        expect_single_space(space, cx);
    }
}

fn visit_type_alias(list: NodeId, cx: &mut RuleContext<'_>) {
    if let Some(space) = space_before(list, cx) {
        expect_whitespace(space, "", cx);
    }
    if let Some(space) = space_before_sibling(list, EQ, cx) {
        expect_single_space(space, cx);
    }
}

fn visit_function(list: NodeId, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    if let Some(previous) = tree.prev_leaf(list) {
        let target = if tree.is_white_space(previous) {
            Some(previous)
        } else {
            tree.first_child(list)
        };
        if let Some(target) = target {
            expect_single_space(target, cx);
        }
    }
    let tree = cx.tree();
    if let Some(next) = tree.last_child(list).and_then(|n| tree.next_leaf(n)) {
        expect_single_space(next, cx);
    }
}

impl Rule for TypeParameterListSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[TYPE_PARAMETER_LIST])
    }

    fn before_children(&mut self, list: NodeId, cx: &mut RuleContext<'_>) {
        match cx.tree().parent_kind(list) {
            Some(CLASS) => visit_class(list, cx),
            Some(TYPEALIAS) => visit_type_alias(list, cx),
            Some(FUN) => visit_function(list, cx),
            _ => {}
        }
        for opening in [true, false] {
            let indent_config = cx.config().indent_config();
            let tree = cx.tree();
            let space = if opening {
                tree.child_of_kind(list, LT)
                    .and_then(|n| tree.next_sibling(n))
            } else {
                tree.child_of_kind(list, GT)
                    .and_then(|n| tree.prev_sibling(n))
            };
            let Some(space) = space.filter(|&n| tree.is_white_space(n)) else {
                continue;
            };
            let expected = if tree.text_contains(list, '\n') {
                indent_config.child_indent_of(tree, list)
            } else {
                String::new()
            };
            expect_whitespace(space, &expected, cx);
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
            format_line(ENTRY, "class A <T>\nclass B <T>\n", 2),
            "class A <T>\nclass B<T>\n"
        );
    }
}
