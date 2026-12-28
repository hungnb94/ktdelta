//! ktlint's `function-type-reference-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("function-type-reference-spacing"),
    create: || Box::new(FunctionTypeReferenceSpacing),
};

struct FunctionTypeReferenceSpacing;

/// Removes the whitespace between `first` and the parameter list.
fn remove_spaces_from(first: NodeId, cx: &mut RuleContext<'_>) {
    let mut current = Some(first);
    while let Some(node) = current {
        let tree = cx.tree();
        if tree.kind(node) == VALUE_PARAMETER_LIST {
            return;
        }
        current = tree.next_sibling(node);
        if tree.is_white_space(node) && tree.text_len(node) > 0 {
            let at = tree.start_offset(node);
            let _ = cx.fix(at, "Unexpected whitespace", |tree| tree.remove(node));
        }
    }
}

impl Rule for FunctionTypeReferenceSpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[FUN])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let Some(receiver) = tree
            .children(node)
            .take_while(|&n| tree.kind(n) != VALUE_PARAMETER_LIST)
            .find(|&n| tree.kind(n) == TYPE_REFERENCE)
        else {
            return;
        };
        if let Some(inner) = tree
            .first_child(receiver)
            .filter(|&n| tree.kind(n) == NULLABLE_TYPE)
            .and_then(|n| tree.first_child(n))
        {
            remove_spaces_from(inner, cx);
        }
        remove_spaces_from(receiver, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn only_the_changed_line_is_fixed() {
        assert_eq!(
            format_line(ENTRY, "fun String .a() = 1\nfun String .b() = 1\n", 2),
            "fun String .a() = 1\nfun String.b() = 1\n"
        );
    }
}
