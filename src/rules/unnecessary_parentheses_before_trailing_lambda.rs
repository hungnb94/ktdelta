//! ktlint's `unnecessary-parentheses-before-trailing-lambda`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("unnecessary-parentheses-before-trailing-lambda"),
    create: || Box::new(UnnecessaryParentheses),
};

struct UnnecessaryParentheses;

impl Rule for UnnecessaryParentheses {
    fn interests(&self) -> KindSet {
        KindSet::new(&[VALUE_ARGUMENT_LIST])
    }

    fn before_children(&mut self, list: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let empty = tree
            .children(list)
            .all(|n| matches!(tree.kind(n), LPAR | RPAR));
        if empty
            && tree.is_part_of(list, CALL_EXPRESSION)
            && tree.is_before_code_sibling(list, LAMBDA_ARGUMENT)
            && !tree.is_after_code_sibling(list, CALL_EXPRESSION)
        {
            let at = tree.start_offset(list);
            let message = "Empty parentheses in function call followed by lambda are unnecessary";
            let _ = cx.fix(at, message, |tree| tree.remove(list));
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
            format_line(ENTRY, "val a = f() { 1 }\nval b = f() { 1 }\n", 2),
            "val a = f() { 1 }\nval b = f { 1 }\n"
        );
    }
}
