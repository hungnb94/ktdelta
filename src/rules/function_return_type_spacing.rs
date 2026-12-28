//! ktlint's `function-return-type-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree, utf16_len};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("function-return-type-spacing"),
    create: || Box::new(FunctionReturnTypeSpacing),
};

struct FunctionReturnTypeSpacing;

/// The length of `leaves` up to the first line break.
fn length_until_newline(tree: &Tree, leaves: impl Iterator<Item = NodeId>) -> usize {
    leaves
        .take_while(|&n| !tree.is_white_space_with_newline(n))
        .map(|n| utf16_len(&tree.text(n)))
        .sum()
}

impl Rule for FunctionReturnTypeSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[FUN])
    }

    fn before_children(&mut self, function: NodeId, cx: &mut RuleContext<'_>) {
        let max_line_length = cx.max_line_length();
        let tree = cx.tree();
        let Some(colon) = tree.child_of_kind(function, COLON) else {
            return;
        };
        if let Some(space) = tree.prev_leaf(colon)
            && tree.is_white_space(space)
        {
            let at = tree.start_offset(space);
            let _ = cx.fix(at, "Unexpected whitespace", |tree| tree.remove(space));
        }
        let tree = cx.tree();
        let space = tree.next_leaf(colon).filter(|&n| tree.is_white_space(n));
        if space.is_some_and(|n| tree.text(n) == " ") {
            return;
        }
        let rest = space.map_or(0, |n| length_until_newline(tree, tree.leaves_forward(n)));
        let length = length_until_newline(tree, tree.leaves_backward(colon)) + 2 + rest;
        if length <= max_line_length {
            let at = tree.start_offset(colon);
            let message = "Single space expected between colon and return type";
            let _ = cx.fix(at, message, |tree| {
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
            format_line(ENTRY, "fun a() :Int = 1\nfun b() :Int = 1\n", 2),
            "fun a() :Int = 1\nfun b(): Int = 1\n"
        );
    }
}
