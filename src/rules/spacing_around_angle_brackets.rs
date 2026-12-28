//! ktlint's `spacing-around-angle-brackets`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("spacing-around-angle-brackets"),
    create: || Box::new(AngleBrackets),
};

struct AngleBrackets;

/// Trims a line breaking space to one newline, or removes an inline one.
fn tighten(space: NodeId, side: &str, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let text = tree.text(space).into_owned();
    let at = tree.start_offset(space);
    match text.rfind('\n') {
        None => {
            let message = format!("Unexpected spacing {side}");
            let _ = cx.fix(at, message, |tree| tree.remove(space));
        }
        Some(0) => {}
        Some(newline) => {
            let message = format!("Single newline expected {side}");
            let _ = cx.fix(at, message, |tree| {
                tree.replace_text(space, &text[newline..])
            });
        }
    }
}

impl Rule for AngleBrackets {
    fn interests(&self) -> KindSet {
        KindSet::new(&[TYPE_PARAMETER_LIST, TYPE_ARGUMENT_LIST])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if let Some(open) = tree.first_child(node) {
            if let Some(space) = tree.prev_leaf(open)
                && tree.is_white_space(space)
                && !tree.prev_leaf(space).is_some_and(|n| {
                    matches!(tree.kind(n), VAL_KEYWORD | VAR_KEYWORD | FUN_KEYWORD)
                })
            {
                let at = tree.start_offset(space);
                let _ = cx.fix(at, "Unexpected spacing before \"<\"", |tree| {
                    tree.remove(space)
                });
            }
            let tree = cx.tree();
            if let Some(space) = tree.next_leaf(open)
                && tree.is_white_space(space)
            {
                tighten(space, "after \"<\"", cx);
            }
        }
        let tree = cx.tree();
        if let Some(space) = tree
            .last_child(node)
            .and_then(|close| tree.prev_leaf(close))
            && tree.is_white_space(space)
        {
            tighten(space, "before \">\"", cx);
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
                "val a: List< Int >? = null\nval b: List< Int >? = null\n",
                2
            ),
            "val a: List< Int >? = null\nval b: List<Int>? = null\n"
        );
    }
}
