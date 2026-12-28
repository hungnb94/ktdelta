//! ktlint's `modifier-list-spacing`.

use crate::engine::RunAfter;
use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("modifier-list-spacing").run_after(
        const {
            &[
                RunAfter::regardless("annotation"),
                RunAfter::regardless("modifier-order"),
            ]
        },
    ),
    create: || Box::new(ModifierListSpacing),
};

struct ModifierListSpacing;

/// Whether `node` is of one of `kinds`, or a modifier list ending in one.
fn ends_in(tree: &Tree, node: NodeId, kinds: KindSet) -> bool {
    kinds.contains(tree.kind(node))
        || (tree.kind(node) == MODIFIER_LIST
            && tree
                .last_child(node)
                .is_some_and(|last| ends_in(tree, last, kinds)))
}

fn visit_modifier(node: NodeId, indent: &IndentConfig, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    if tree.is_white_space(node) {
        return;
    }
    let Some(space) = tree.next_siblings(node).find(|&n| {
        tree.is_white_space(n)
            && !tree
                .next_leaf(n)
                .is_some_and(|next| tree.is_part_of_comment(next))
    }) else {
        return;
    };
    let text = tree.text(space).into_owned();
    let after_comment = tree
        .prev_leaf(space)
        .is_some_and(|n| tree.is_part_of_comment(n));
    if after_comment && text.trim_matches([' ', '\t']).contains('\n') {
        return;
    }
    let at = tree.start_offset(space);
    if ends_in(tree, node, KindSet::new(&[ANNOTATION, ANNOTATION_ENTRY])) {
        if text.contains("\n\n") {
            let new = format!("\n{}", text.rsplit('\n').next().unwrap_or_default());
            let _ = cx.fix(at, "Single newline expected after annotation", |tree| {
                tree.replace_text(space, &new);
            });
        } else if !text.contains('\n') && text != " " {
            let message = "Single whitespace or newline expected after annotation";
            let _ = cx.fix(at, message, |tree| tree.replace_text(space, " "));
        }
    } else if ends_in(tree, node, KindSet::new(&[CONTEXT_RECEIVER_LIST])) {
        if !text.contains('\n') {
            let new = indent.parent_indent_of(tree, node);
            let message = "Single newline expected after context receiver list";
            let _ = cx.fix(at, message, |tree| tree.replace_text(space, &new));
        }
    } else if text != " " {
        let message = "Single whitespace expected after modifier";
        let _ = cx.fix(at, message, |tree| tree.replace_text(space, " "));
    }
}

impl Rule for ModifierListSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[MODIFIER_LIST])
    }

    fn before_children(&mut self, list: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        let children: Vec<NodeId> = cx.tree().children(list).collect();
        for child in children.into_iter().chain([list]) {
            visit_modifier(child, &indent, cx);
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
            format_line(ENTRY, "private  val a = 1\nprivate  val b = 2\n", 2),
            "private  val a = 1\nprivate val b = 2\n"
        );
    }
}
