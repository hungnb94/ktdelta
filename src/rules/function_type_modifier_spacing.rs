//! ktlint's `function-type-modifier-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("function-type-modifier-spacing"),
    create: || Box::new(FunctionTypeModifierSpacing),
};

struct FunctionTypeModifierSpacing;

impl Rule for FunctionTypeModifierSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[MODIFIER_LIST])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let Some(function) = tree
            .next_code_sibling(node)
            .filter(|&n| tree.kind(n) == FUNCTION_TYPE)
        else {
            return;
        };
        let single_space = tree
            .prev_sibling(function)
            .is_some_and(|n| tree.is_white_space(n) && tree.text(n) == " ");
        if !single_space {
            let at = tree.start_offset(function);
            let message = "Expected a single space between the modifier list and the function type";
            let _ = cx.fix(at, message, |tree| {
                tree.upsert_whitespace_before(function, " ");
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
            format_line(
                ENTRY,
                "val a: suspend  () -> Unit = {}\nval b: suspend  () -> Unit = {}\n",
                2
            ),
            "val a: suspend  () -> Unit = {}\nval b: suspend () -> Unit = {}\n"
        );
    }
}
