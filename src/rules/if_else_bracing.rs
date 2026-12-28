//! ktlint's `if-else-bracing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use super::braces::{space_after_block, wrap_in_block};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("if-else-bracing").official_code_style_only(),
    create: || Box::new(IfElseBracing),
};

struct IfElseBracing;

fn has_braces(tree: &Tree, node: Option<NodeId>) -> bool {
    let Some(node) = node else {
        return false;
    };
    match tree.kind(node) {
        BLOCK => true,
        IF => {
            has_braces(tree, tree.child_of_kind(node, THEN))
                || has_braces(tree, tree.child_of_kind(node, ELSE))
        }
        _ => has_braces(tree, tree.first_child(node)),
    }
}

fn brace_branch(branch: NodeId, indent: &IndentConfig, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let at = tree.start_offset(tree.first_child(branch).unwrap_or(branch));
    let message = "All branches of the if statement should be wrapped between braces if at least \
                   one branch is wrapped between braces";
    let _ = cx.fix(at, message, |tree| {
        let stop = KindSet::new(&[RPAR, ELSE_KEYWORD]);
        wrap_in_block(tree, branch, stop, indent);
        if tree.kind(branch) == THEN {
            space_after_block(tree, branch);
        }
    });
}

impl Rule for IfElseBracing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[IF])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        let tree = cx.tree();
        let Some(then) = tree.child_of_kind(node, THEN) else {
            return;
        };
        let Some(otherwise) = tree.child_of_kind(node, ELSE) else {
            return;
        };
        let parent_braced = tree
            .parent(node)
            .filter(|&p| tree.kind(p) == ELSE)
            .and_then(|p| tree.parent(p))
            .is_some_and(|outer| has_braces(tree, Some(outer)));
        let then_braced = has_braces(tree, Some(then));
        let else_braced = has_braces(tree, Some(otherwise));
        if !(parent_braced || then_braced || else_braced) {
            return;
        }
        if !then_braced {
            brace_branch(then, &indent, cx);
        }
        let tree = cx.tree();
        let else_if = tree.is_kind(tree.first_child(otherwise), IF);
        if !else_braced && !else_if {
            brace_branch(otherwise, &indent, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn bracing_a_locked_line_is_skipped() {
        let source = "val a =\n    if (b) {\n        c\n    } else d\n";
        assert_eq!(format_line(ENTRY, source, 2), source);
    }
}
