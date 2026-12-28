//! ktlint's `modifier-order`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::{self, *};
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("modifier-order"),
    create: || Box::new(ModifierOrder),
};

struct ModifierOrder;

const ORDER: &[SyntaxKind] = &[
    ANNOTATION_ENTRY,
    CONTEXT_RECEIVER_LIST,
    PUBLIC_KEYWORD,
    PROTECTED_KEYWORD,
    PRIVATE_KEYWORD,
    INTERNAL_KEYWORD,
    EXPECT_KEYWORD,
    ACTUAL_KEYWORD,
    FINAL_KEYWORD,
    OPEN_KEYWORD,
    ABSTRACT_KEYWORD,
    SEALED_KEYWORD,
    CONST_KEYWORD,
    EXTERNAL_KEYWORD,
    OVERRIDE_KEYWORD,
    LATEINIT_KEYWORD,
    TAILREC_KEYWORD,
    VARARG_KEYWORD,
    SUSPEND_KEYWORD,
    INNER_KEYWORD,
    ENUM_KEYWORD,
    ANNOTATION_KEYWORD,
    COMPANION_KEYWORD,
    INLINE_KEYWORD,
    INFIX_KEYWORD,
    OPERATOR_KEYWORD,
    DATA_KEYWORD,
];

impl Rule for ModifierOrder {
    fn interests(&self) -> KindSet {
        KindSet::new(&[MODIFIER_LIST])
    }

    fn before_children(&mut self, list: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let modifiers: Vec<NodeId> = tree
            .children(list)
            .filter(|&n| ORDER.contains(&tree.kind(n)))
            .collect();
        let mut sorted = modifiers.clone();
        sorted.sort_by_key(|&n| ORDER.iter().position(|&kind| kind == tree.kind(n)));
        if sorted == modifiers {
            return;
        }
        let keywords: Vec<String> = sorted
            .iter()
            .filter(|&&n| tree.kind(n) != ANNOTATION_ENTRY)
            .map(|&n| tree.text(n).into_owned())
            .collect();
        let annotated = keywords.len() != sorted.len();
        let shown: Vec<&str> = annotated
            .then_some("@Annotation...")
            .into_iter()
            .chain(keywords.iter().map(String::as_str))
            .collect();
        let message = format!(
            "Incorrect modifier order (should be \"{}\")",
            shown.join(" ")
        );
        let at = tree.start_offset(list);
        let _ = cx.fix(at, message, |tree| {
            let slots: Vec<NodeId> = modifiers
                .iter()
                .map(|&modifier| {
                    let slot = tree.new_leaf(WHITE_SPACE, "");
                    tree.replace(modifier, slot);
                    slot
                })
                .collect();
            for (slot, modifier) in slots.into_iter().zip(sorted) {
                tree.replace(slot, modifier);
            }
        });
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
                "lateinit private var a: Int\nlateinit private var b: Int\n",
                2
            ),
            "lateinit private var a: Int\nprivate lateinit var b: Int\n"
        );
    }
}
