//! ktlint's `no-semi`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta, RunAfter};
use crate::syntax::SyntaxKind::{self, *};
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("no-semi").run_after(const { &[RunAfter::regardless("wrapping")] }),
    create: || Box::new(NoSemi),
};

struct NoSemi;

fn allows_removal(tree: &Tree, next: Option<NodeId>) -> bool {
    let Some(next) = next else {
        return true;
    };
    if !tree.is_white_space(next) {
        return false;
    }
    let code = tree.next_leaf_where(next, |n| {
        tree.is_code(n)
            && tree.find_parent(n, KDOC).is_none()
            && tree.find_parent(n, ANNOTATION_ENTRY).is_none()
    });
    code.is_none_or(|n| tree.is_white_space_with_newline(next) && tree.kind(n) != LBRACE)
}

fn is_missing_part(tree: &Tree, node: NodeId, part: SyntaxKind) -> bool {
    tree.child_of_kind(node, part)
        .is_none_or(|n| tree.first_child(n).is_none())
}

fn is_redundant(tree: &Tree, semicolon: NodeId) -> bool {
    if let Some(previous) = tree.prev_code_leaf(semicolon) {
        if tree.kind(previous) == OBJECT_KEYWORD {
            return false;
        }
        if let Some(parent) = tree.parent(previous) {
            match tree.kind(parent) {
                WHILE | FOR if is_missing_part(tree, parent, BODY) => return false,
                IF if is_missing_part(tree, parent, THEN) => return false,
                _ => {}
            }
        }
    }
    let class_body = tree.find_parent(semicolon, CLASS_BODY);
    let ends_class_body = class_body
        .and_then(|body| tree.prev_code_leaf(tree.last_leaf_or_self(body)))
        == Some(semicolon);
    if tree.parent_kind(semicolon) == Some(ENUM_ENTRY) {
        return ends_class_body;
    }
    let starts_valueless_enum = !ends_class_body
        && class_body
            .filter(|&body| {
                tree.first_child(body)
                    .and_then(|brace| tree.next_code_sibling(brace))
                    == Some(semicolon)
            })
            .and_then(|body| tree.find_parent(body, CLASS))
            .is_some_and(|class| tree.has_modifier(class, ENUM_KEYWORD));
    !starts_valueless_enum
}

impl Rule for NoSemi {
    fn interests(&self) -> KindSet {
        KindSet::new(&[SEMICOLON])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if tree.kind(node) != SEMICOLON {
            return;
        }
        let at = tree.start_offset(node);
        let next = tree.next_leaf(node);
        if allows_removal(tree, next) && is_redundant(tree, node) {
            let previous = tree.prev_leaf(node);
            let space_before = previous.filter(|&n| {
                tree.is_white_space(n) && next.is_none_or(|next| tree.is_white_space(next))
            });
            let _ = cx.fix(at, "Unnecessary semicolon", |tree| {
                tree.remove(node);
                if let Some(space) = space_before {
                    tree.remove(space);
                }
            });
        } else if next.is_none_or(|n| !tree.is_white_space(n))
            && !tree.is_newline_space(tree.prev_leaf(node))
        {
            let _ = cx.fix(at + 1, "Missing spacing after \";\"", |tree| {
                tree.upsert_whitespace_after(node, " ");
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn a_semicolon_on_a_locked_line_is_kept() {
        let source = "val a = 1;\nval b = 2;\n";
        assert_eq!(format_line(ENTRY, source, 1), "val a = 1\nval b = 2;\n");
    }
}
