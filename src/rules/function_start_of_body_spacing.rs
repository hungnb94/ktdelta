//! ktlint's `function-start-of-body-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("function-start-of-body-spacing"),
    create: || Box::new(FunctionStartOfBodySpacing),
};

struct FunctionStartOfBodySpacing;

fn fix_expression_body(function: NodeId, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let Some(assignment) = tree.child_of_kind(function, EQ) else {
        return;
    };
    let before = tree
        .prev_leaf(assignment)
        .filter(|&n| tree.is_white_space(n));
    match before {
        None => {
            let at = tree.start_offset(assignment);
            let message = "Expected a single white space before assignment of expression body";
            let _ = cx.fix(at, message, |tree| {
                tree.upsert_whitespace_before(assignment, " ");
            });
        }
        Some(space) if tree.text(space) != " " => {
            let at = tree.start_offset(space);
            let _ = cx.fix(at, "Unexpected whitespace", |tree| {
                tree.upsert_whitespace_before(assignment, " ");
            });
        }
        Some(_) => {}
    }
    let tree = cx.tree();
    let after = tree
        .next_leaf(assignment)
        .filter(|&n| tree.is_white_space(n));
    let correct = after.is_some_and(|n| tree.text(n) == " " || tree.is_white_space_with_newline(n));
    if !correct {
        let at = tree.start_offset(assignment);
        let message =
            "Expected a single white space between assignment and expression body on same line";
        let _ = cx.fix(at, message, |tree| {
            tree.upsert_whitespace_after(assignment, " ");
        });
    }
}

fn fix_block_body(function: NodeId, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let Some(block) = tree.child_of_kind(function, BLOCK) else {
        return;
    };
    let spaced = tree
        .prev_leaf(block)
        .is_some_and(|n| tree.is_white_space(n) && tree.text(n) == " ");
    if spaced {
        return;
    }
    let Some(previous) = tree.first_child(block).and_then(|n| tree.prev_leaf(n)) else {
        return;
    };
    let at = tree.start_offset(block);
    let message = "Expected a single white space before start of function body";
    let _ = cx.fix(at, message, |tree| {
        tree.upsert_whitespace_after(previous, " ");
    });
}

impl Rule for FunctionStartOfBodySpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[FUN])
    }

    fn before_children(&mut self, function: NodeId, cx: &mut RuleContext<'_>) {
        fix_expression_body(function, cx);
        fix_block_body(function, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn only_the_changed_line_is_fixed() {
        assert_eq!(
            format_line(ENTRY, "fun a()=1\nfun b()=1\n", 2),
            "fun a()=1\nfun b() = 1\n"
        );
    }
}
