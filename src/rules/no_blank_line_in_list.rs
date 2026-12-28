//! ktlint's `no-blank-line-in-list`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::{self, *};
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("no-blank-line-in-list").official_code_style_only(),
    create: || Box::new(NoBlankLineInList),
};

struct NoBlankLineInList;

const LISTS: KindSet = KindSet::new(&[
    SUPER_TYPE_LIST,
    TYPE_ARGUMENT_LIST,
    TYPE_CONSTRAINT_LIST,
    TYPE_PARAMETER_LIST,
    VALUE_ARGUMENT_LIST,
    VALUE_PARAMETER_LIST,
]);

fn remove_blank_lines(
    node: NodeId,
    list: SyntaxKind,
    single_space: bool,
    cx: &mut RuleContext<'_>,
) {
    let tree = cx.tree();
    let text = tree.text(node).into_owned();
    let lines: Vec<&str> = text.split('\n').collect();
    if lines.len() <= 2 {
        return;
    }
    let new = if single_space {
        " ".to_string()
    } else {
        format!("{}\n{}", lines[0], lines[lines.len() - 1])
    };
    let description = format!("{list:?}").to_lowercase().replace('_', " ");
    let message = format!("Unexpected blank line(s) in {description}");
    let at = tree.start_offset(node) + 1;
    let _ = cx.fix(at, message, |tree| tree.replace_text(node, &new));
}

impl Rule for NoBlankLineInList {
    fn interests(&self) -> KindSet {
        KindSet::new(&[WHITE_SPACE])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if !tree.is_white_space(node) {
            return;
        }
        if let Some(list) = tree.parent_kind(node).filter(|&kind| LISTS.contains(kind)) {
            remove_blank_lines(node, list, false, cx);
        }
        let tree = cx.tree();
        if let Some(list) = tree
            .next_sibling(node)
            .map(|n| tree.kind(n))
            .filter(|&kind| LISTS.contains(kind))
        {
            remove_blank_lines(node, list, list == TYPE_CONSTRAINT_LIST, cx);
        }
        let tree = cx.tree();
        if let Some(list) = tree
            .prev_sibling(node)
            .map(|n| tree.kind(n))
            .filter(|&kind| LISTS.contains(kind))
        {
            let before_body = tree.is_kind(tree.next_sibling(node), CLASS_BODY);
            remove_blank_lines(node, list, before_body, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn a_locked_blank_line_stays() {
        let source = "val a = f(\n\n    1,\n)\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
        assert_eq!(format_line(ENTRY, source, 2), "val a = f(\n    1,\n)\n");
    }
}
