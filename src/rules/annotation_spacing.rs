//! ktlint's `annotation-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("annotation-spacing"),
    create: || Box::new(AnnotationSpacing),
};

struct AnnotationSpacing;

const MESSAGE: &str = "Annotations should occur immediately before the annotated construct";

fn newlines(tree: &Tree, node: NodeId) -> usize {
    tree.text(node).matches('\n').count()
}

fn is_comment_on_same_line(tree: &Tree, node: NodeId) -> bool {
    tree.is_part_of_comment(node)
        && !tree
            .leaves_backward(node)
            .take_while(|&n| tree.is_white_space(n))
            .any(|n| tree.text_contains(n, '\n'))
}

/// The construct after the annotations, if a blank line or a comment on its
/// own line separates them.
fn separated_construct(tree: &Tree, list: NodeId) -> Option<NodeId> {
    let mut separated = false;
    for node in tree.next_siblings(list) {
        separated |= if tree.is_white_space(node) {
            newlines(tree, node) > 1
        } else {
            tree.is_part_of_comment(node) && !is_comment_on_same_line(tree, node)
        };
        if !tree.is_white_space(node)
            && tree.text_len(node) > 0
            && !tree.is_part_of(node, FILE_ANNOTATION_LIST)
            && !is_comment_on_same_line(tree, node)
        {
            return separated.then_some(node);
        }
    }
    None
}

/// Moves the annotations behind the comments that precede `next`.
fn move_to_construct(tree: &mut Tree, list: NodeId, next: NodeId) {
    let comment = tree
        .next_siblings(list)
        .find(|&n| is_comment_on_same_line(tree, n));
    match comment {
        Some(comment) => {
            let before = tree
                .prev_siblings(comment)
                .find(|&n| tree.is_white_space(n));
            if let Some(space) = before {
                tree.remove(space);
            }
            let after = tree
                .next_siblings(comment)
                .find(|&n| tree.is_white_space(n));
            if let Some(space) = after {
                tree.remove(space);
            }
            tree.remove(comment);
        }
        None => {
            let after = tree.next_siblings(list).find(|&n| tree.is_white_space(n));
            if let Some(space) = after {
                tree.remove(space);
            }
        }
    }
    tree.remove(list);
    let anchor = tree.next_code_sibling(next);
    let Some(parent) = tree.parent(next) else {
        return;
    };
    tree.insert(parent, list, anchor);
    if let Some(comment) = comment {
        let space = tree.new_leaf(WHITE_SPACE, " ");
        tree.insert(parent, space, anchor);
        tree.insert(parent, comment, anchor);
    }
    let newline = tree.new_leaf(WHITE_SPACE, "\n");
    tree.insert(parent, newline, anchor);
}

/// Keeps the first newline of a whitespace and drops the others.
fn squeeze(tree: &mut Tree, space: NodeId) {
    let text = tree.text(space).into_owned();
    if let Some((first, rest)) = text.split_once('\n') {
        let new = format!("{first}\n{}", rest.replace('\n', ""));
        tree.replace_text(space, &new);
    }
}

fn remove_blank_lines(tree: &mut Tree, list: NodeId, last_annotation: NodeId) {
    let end = tree.text(last_annotation).into_owned();
    let mut current = Some(list);
    while let Some(node) = current {
        let next = tree.next_leaf(node);
        if tree.is_white_space(node) && newlines(tree, node) > 1 {
            squeeze(tree, node);
        }
        current = next.filter(|&n| !end.ends_with(&*tree.text(n)));
    }
    let after = tree
        .next_siblings(list)
        .find(|&n| tree.is_white_space_with_newline(n));
    if let Some(space) = after {
        squeeze(tree, space);
    }
}

impl Rule for AnnotationSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[MODIFIER_LIST, FILE_ANNOTATION_LIST])
    }

    fn before_children(&mut self, list: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let annotations: Vec<NodeId> = tree
            .children(list)
            .filter(|&n| tree.kind(n) == ANNOTATION_ENTRY)
            .collect();
        let Some(&last) = annotations.last() else {
            return;
        };
        let blank_between = annotations
            .iter()
            .map(|&n| tree.next_sibling(n))
            .chain([tree.next_sibling(list)])
            .flatten()
            .filter(|&n| tree.is_white_space(n))
            .take(annotations.len())
            .any(|n| newlines(tree, n) > 1);
        let is_file = tree.kind(list) == FILE_ANNOTATION_LIST;
        let end = tree.end_offset(list);
        if let Some(next) = separated_construct(tree, list)
            && !is_file
            && tree.is_part_of_comment(next)
        {
            let _ = cx.fix(end, MESSAGE, |tree| move_to_construct(tree, list, next));
        }
        if !is_file && blank_between {
            let end = cx.tree().end_offset(list);
            let _ = cx.fix(end, MESSAGE, |tree| remove_blank_lines(tree, list, last));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn removing_a_blank_line_next_to_a_locked_line_is_allowed_only_for_changed_lines() {
        let source = "@Foo\n\nfun a() = 1\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
        assert_eq!(format_line(ENTRY, source, 2), "@Foo\nfun a() = 1\n");
    }
}
