//! ktlint's `fun-keyword-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("fun-keyword-spacing"),
    create: || Box::new(FunKeywordSpacing),
};

struct FunKeywordSpacing;

impl Rule for FunKeywordSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[FUN_KEYWORD])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let Some(next) = tree.next_leaf(node) else {
            return;
        };
        let at = tree.start_offset(next);
        if tree.kind(next) == WHITE_SPACE && tree.text(next) != " " {
            let _ = cx.fix(at, "Single space expected after the fun keyword", |tree| {
                tree.replace_text(next, " ");
            });
        } else if tree.kind(next) == IDENTIFIER {
            let message = "Space expected between the fun keyword and backtick";
            let _ = cx.fix(at, message, |tree| {
                let space = tree.new_leaf(WHITE_SPACE, " ");
                tree.insert_before(next, space);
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
            format_line(ENTRY, "fun  a() = 1\nfun  b() = 1\n", 2),
            "fun  a() = 1\nfun b() = 1\n"
        );
    }
}
