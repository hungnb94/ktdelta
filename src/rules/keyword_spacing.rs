//! ktlint's `keyword-spacing`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("keyword-spacing"),
    create: || Box::new(KeywordSpacing),
};

const SPACE_AFTER: KindSet = KindSet::new(&[
    CATCH_KEYWORD,
    DO_KEYWORD,
    ELSE_KEYWORD,
    FINALLY_KEYWORD,
    FOR_KEYWORD,
    IF_KEYWORD,
    TRY_KEYWORD,
    WHEN_KEYWORD,
    WHILE_KEYWORD,
]);
const ACCESSORS: KindSet = KindSet::new(&[GET_KEYWORD, SET_KEYWORD]);
const NO_NEWLINE_BEFORE: KindSet = KindSet::new(&[ELSE_KEYWORD, CATCH_KEYWORD, FINALLY_KEYWORD]);

struct KeywordSpacing;

impl Rule for KeywordSpacing {
    fn interests(&self) -> KindSet {
        SPACE_AFTER.union(ACCESSORS)
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let kind = tree.kind(node);
        let text = tree.text(node).into_owned();
        let at = tree.start_offset(node);
        if SPACE_AFTER.contains(kind)
            && tree.parent_kind(node) != Some(KDOC_NAME)
            && !tree.is_kind(tree.next_leaf(node), WHITE_SPACE)
        {
            let message = format!("Missing spacing after \"{text}\"");
            let _ = cx.fix(at + text.len(), message, |tree| {
                tree.upsert_whitespace_after(node, " ");
            });
        }
        let tree = cx.tree();
        if ACCESSORS.contains(kind)
            && tree.parent(node).is_some_and(|parent| {
                tree.kind(parent) == PROPERTY_ACCESSOR
                    && tree.child_of_kind(parent, VALUE_PARAMETER_LIST).is_some()
            })
            && let Some(next) = tree.next_leaf(node)
            && tree.is_white_space(next)
        {
            let message = format!("Unexpected spacing after \"{text}\"");
            let _ = cx.fix(at, message, |tree| tree.remove(next));
        }
        let tree = cx.tree();
        if !NO_NEWLINE_BEFORE.contains(kind) {
            return;
        }
        let is_else = kind == ELSE_KEYWORD;
        let Some(space) = tree.prev_leaf(node) else {
            return;
        };
        if !tree.is_white_space_with_newline(space)
            || (is_else && tree.parent_kind(node) == Some(WHEN_ENTRY))
        {
            return;
        }
        let joins_block = tree
            .prev_leaf(space)
            .filter(|&brace| tree.kind(brace) == RBRACE)
            .and_then(|brace| tree.parent(brace))
            .filter(|&block| tree.kind(block) == BLOCK)
            .is_some_and(|block| {
                !is_else || tree.parent(block).and_then(|p| tree.parent(p)) == tree.parent(node)
            });
        if joins_block {
            let at = tree.start_offset(node);
            let message = format!("Unexpected newline before \"{text}\"");
            let _ = cx.fix(at, message, |tree| tree.replace_text(space, " "));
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
            format_line(ENTRY, "val a = if(b) 1 else 2\nval c = if(b) 1 else 2\n", 2),
            "val a = if(b) 1 else 2\nval c = if (b) 1 else 2\n"
        );
    }

    #[test]
    fn joining_else_with_a_locked_brace_is_skipped() {
        let source = "fun f() {\n    if (a) {\n    }\n    else {\n    }\n}\n";
        assert_eq!(format_line(ENTRY, source, 4), source);
    }
}
