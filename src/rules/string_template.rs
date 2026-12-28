//! ktlint's `string-template`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("string-template"),
    create: || Box::new(StringTemplate),
};

struct StringTemplate;

fn is_part_of_identifier(text: &str) -> bool {
    text == "_" || text.chars().all(char::is_alphanumeric)
}

/// Whether `entry` is `${name}` with a plain name.
fn is_braced_name(tree: &Tree, entry: NodeId) -> bool {
    tree.text(entry)
        .strip_prefix("${")
        .and_then(|rest| rest.strip_suffix('}'))
        .is_some_and(is_part_of_identifier)
}

fn braced_value(tree: &Tree, entry: NodeId) -> Option<NodeId> {
    tree.children(entry)
        .find(|&n| tree.kind(n) != LONG_TEMPLATE_ENTRY_START)
        .filter(|&n| matches!(tree.kind(n), REFERENCE_EXPRESSION | THIS_EXPRESSION))
}

/// Turns `${name}` into `$name`.
fn remove_braces(tree: &mut Tree, entry: NodeId) {
    if !is_braced_name(tree, entry) {
        return;
    }
    let Some(value) = braced_value(tree, entry) else {
        return;
    };
    let start = tree.new_leaf(SHORT_TEMPLATE_ENTRY_START, "$");
    let short = tree.new_composite(SHORT_STRING_TEMPLATE_ENTRY, &[start, value]);
    tree.replace(entry, short);
}

/// The receiver, dot and call of a `x.toString()` entry.
fn redundant_to_string(tree: &Tree, entry: NodeId) -> Option<(NodeId, NodeId, NodeId)> {
    let qualified = tree.child_of_kind(entry, DOT_QUALIFIED_EXPRESSION)?;
    let code: Vec<NodeId> = tree
        .children(qualified)
        .filter(|&n| tree.is_code(n))
        .collect();
    let &[receiver, dot, selector] = code.as_slice() else {
        return None;
    };
    let redundant = tree.kind(receiver) != SUPER_EXPRESSION
        && tree.kind(selector) == CALL_EXPRESSION
        && tree.text(selector) == "toString()";
    redundant.then_some((qualified, receiver, dot))
}

impl Rule for StringTemplate {
    fn interests(&self) -> KindSet {
        KindSet::new(&[LONG_STRING_TEMPLATE_ENTRY])
    }

    fn before_children(&mut self, entry: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if let Some((qualified, receiver, dot)) = redundant_to_string(tree, entry) {
            let at = tree.start_offset(dot);
            let message = "Redundant \".toString()\" call in string template";
            let _ = cx.fix(at, message, |tree| {
                tree.replace(qualified, receiver);
                remove_braces(tree, entry);
            });
        }
        let tree = cx.tree();
        if tree.parent(entry).is_none() || !is_braced_name(tree, entry) {
            return;
        }
        if braced_value(tree, entry).is_none() {
            return;
        }
        let followed = tree.next_sibling(entry).is_some_and(|next| {
            tree.kind(next) == CLOSING_QUOTE
                || (tree.kind(next) == LITERAL_STRING_TEMPLATE_ENTRY
                    && tree
                        .text(next)
                        .chars()
                        .next()
                        .is_some_and(|c| !c.is_alphanumeric() && c != '_'))
        });
        if followed && let Some(previous) = tree.prev_sibling(entry) {
            let at = tree.start_offset(previous) + 2;
            let _ = cx.fix(at, "Redundant curly braces", |tree| {
                remove_braces(tree, entry)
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
            format_line(ENTRY, "val a = \"${b}\"\nval c = \"${b}\"\n", 2),
            "val a = \"${b}\"\nval c = \"$b\"\n"
        );
    }
}
