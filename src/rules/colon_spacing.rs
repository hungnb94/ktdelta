//! ktlint's `colon-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("colon-spacing"),
    create: || Box::new(ColonSpacing),
};

struct ColonSpacing;

fn space_before_wanted(tree: &Tree, colon: NodeId) -> bool {
    match tree.parent_kind(colon) {
        Some(CLASS | OBJECT_DECLARATION | SECONDARY_CONSTRUCTOR | TYPE_CONSTRAINT) => true,
        _ => {
            tree.parent(colon)
                .and_then(|parent| tree.parent_kind(parent))
                == Some(TYPE_PARAMETER_LIST)
        }
    }
}

fn space_after_unwanted(tree: &Tree, colon: NodeId) -> bool {
    matches!(tree.parent_kind(colon), Some(ANNOTATION | ANNOTATION_ENTRY))
}

/// Moves a colon that starts a line up to the end of the previous one.
fn join_colon(tree: &mut Tree, colon: NodeId, newline: NodeId) {
    let mut between: Vec<NodeId> = tree
        .prev_siblings(colon)
        .take_while(|&n| !tree.is_code(n))
        .collect();
    between.reverse();
    let commented = tree
        .prev_leaf(newline)
        .is_some_and(|n| tree.is_part_of_comment(n));
    if matches!(tree.parent_kind(colon), Some(PROPERTY | FUN)) {
        let after_eq = tree
            .next_siblings(colon)
            .find(|&n| tree.kind(n) == EQ)
            .and_then(|eq| tree.next_sibling(eq));
        if let Some(anchor) = after_eq {
            for &node in &between {
                tree.insert_before(anchor, node);
            }
            if tree.is_white_space(anchor) {
                tree.remove(anchor);
            }
        }
        let block = tree.next_siblings(colon).find(|&n| tree.kind(n) == BLOCK);
        if let Some(block) = block {
            let before = tree.first_child(block).and_then(|n| tree.next_sibling(n));
            let mut moved = between.as_slice();
            if let Some(&first) = moved.first()
                && tree.is_white_space(first)
            {
                tree.remove(first);
                moved = &moved[1..];
            }
            if let Some(&last) = moved.last()
                && tree.is_white_space_with_newline(last)
            {
                tree.remove(last);
                moved = &moved[..moved.len() - 1];
            }
            for &node in moved {
                tree.insert(block, node, before);
            }
        }
    } else if commented {
        let anchor = tree.next_leaf(colon);
        for &node in &between {
            match anchor {
                Some(anchor) => tree.insert_before(anchor, node),
                None => {
                    if let Some(parent) = tree.parent(colon) {
                        tree.insert(parent, node, None);
                    }
                }
            }
        }
        if let Some(anchor) = anchor
            && tree.is_white_space(anchor)
        {
            tree.remove(anchor);
        }
    } else {
        let text = tree.text(newline).into_owned();
        if space_before_wanted(tree, colon) {
            tree.replace_text(newline, " ");
        } else {
            tree.remove(newline);
        }
        tree.upsert_whitespace_after(colon, &text);
    }
}

impl Rule for ColonSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[COLON])
    }

    fn before_children(&mut self, colon: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if let Some(previous) = tree.prev_leaf(colon)
            && tree.is_white_space_with_newline(previous)
        {
            let at = tree.start_offset(previous);
            let _ = cx.fix(at, "Unexpected newline before \":\"", |tree| {
                join_colon(tree, colon, previous);
            });
        }

        let tree = cx.tree();
        if let Some(previous) = tree.prev_sibling(colon)
            && tree.is_white_space_without_newline(previous)
            && !space_before_wanted(tree, colon)
        {
            let at = tree.start_offset(colon);
            let _ = cx.fix(at, "Unexpected spacing before \":\"", |tree| {
                tree.remove(previous)
            });
        }
        let tree = cx.tree();
        if let Some(next) = tree.next_sibling(colon)
            && tree.is_white_space_without_newline(next)
            && space_after_unwanted(tree, colon)
        {
            let at = tree.start_offset(colon);
            let _ = cx.fix(at, "Unexpected spacing after \":\"", |tree| {
                tree.remove(next)
            });
        }

        let tree = cx.tree();
        let before = !tree.is_kind(tree.prev_sibling(colon), WHITE_SPACE)
            && space_before_wanted(tree, colon);
        let after = !tree.is_kind(tree.next_sibling(colon), WHITE_SPACE)
            && !space_after_unwanted(tree, colon);
        let at = tree.start_offset(colon);
        if before && after {
            let _ = cx.fix(at, "Missing spacing around \":\"", |tree| {
                tree.upsert_whitespace_before(colon, " ");
                tree.upsert_whitespace_after(colon, " ");
            });
        } else if before {
            let _ = cx.fix(at, "Missing spacing before \":\"", |tree| {
                tree.upsert_whitespace_before(colon, " ");
            });
        } else if after {
            let _ = cx.fix(at + 1, "Missing spacing after \":\"", |tree| {
                tree.upsert_whitespace_after(colon, " ");
            });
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
            format_line(ENTRY, "val a :Int = 1\nval b :Int = 2\n", 2),
            "val a :Int = 1\nval b: Int = 2\n"
        );
    }

    #[test]
    fn joining_with_a_locked_line_is_skipped() {
        let source = "val a\n: Int = 1\n";
        assert_eq!(format_line(ENTRY, source, 2), source);
    }
}
