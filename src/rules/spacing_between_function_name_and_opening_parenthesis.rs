//! ktlint's `spacing-between-function-name-and-opening-parenthesis`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("spacing-between-function-name-and-opening-parenthesis"),
    create: || Box::new(NameParenthesisSpacing),
};

struct NameParenthesisSpacing;

impl Rule for NameParenthesisSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[FUN])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if let Some(space) = tree
            .child_of_kind(node, IDENTIFIER)
            .and_then(|name| tree.next_sibling(name))
            && tree.is_white_space(space)
        {
            let at = tree.start_offset(space);
            let _ = cx.fix(at, "Unexpected whitespace", |tree| tree.remove(space));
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
            format_line(ENTRY, "fun a () = 1\nfun b () = 1\n", 2),
            "fun a () = 1\nfun b() = 1\n"
        );
    }
}
