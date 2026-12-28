//! ktlint's `enum-wrapping`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::engine::Outcome;
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("enum-wrapping"),
    create: || Box::new(EnumWrapping),
};

struct EnumWrapping;

fn has_annotation(tree: &Tree, entry: NodeId) -> bool {
    tree.child_of_kind(entry, MODIFIER_LIST)
        .is_some_and(|list| tree.child_of_kind(list, ANNOTATION_ENTRY).is_some())
}

fn entries(tree: &Tree, body: NodeId) -> Vec<NodeId> {
    tree.children(body)
        .filter(|&n| tree.kind(n) == ENUM_ENTRY)
        .collect()
}

fn wrap_first_comment(body: NodeId, indent: &IndentConfig, cx: &mut RuleContext<'_>) -> bool {
    let tree = cx.tree();
    let Some(entry) = tree.child_of_kind(body, ENUM_ENTRY) else {
        return false;
    };
    let entry_leaf = tree.first_leaf_or_self(entry);
    let first = tree.first_leaf_or_self(body);
    let Some(comment) = std::iter::once(first)
        .chain(tree.leaves_forward(first))
        .take_while(|&n| n != entry_leaf)
        .find(|&n| tree.is_part_of_comment(n))
    else {
        return false;
    };
    let expected = indent.child_indent_of(tree, body);
    if tree
        .prev_leaf(comment)
        .is_some_and(|n| tree.text(n) == expected)
    {
        return false;
    }
    let text = indent.sibling_indent_of(tree, body);
    let at = tree.start_offset(body);
    let message = "Expected a (single) newline before comment";
    cx.fix(at, message, |tree| {
        tree.upsert_whitespace_before(comment, &text);
    }) == Outcome::Fixed
}

fn wrap_entry(entry: NodeId, indent: &IndentConfig, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let Some(previous) = tree.prev_leaf_where(entry, |n| {
        !tree.is_part_of_comment(n) && !tree.is_white_space_without_newline(n)
    }) else {
        return;
    };
    if tree.is_white_space_with_newline(previous) {
        return;
    }
    let text = indent.sibling_indent_of(tree, entry);
    let at = tree.start_offset(entry);
    let _ = cx.fix(at, "Enum entry should start on a separate line", |tree| {
        tree.upsert_whitespace_after(previous, &text);
    });
}

fn wrap_closing_brace(body: NodeId, indent: &IndentConfig, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let Some(brace) = tree.child_of_kind(body, RBRACE) else {
        return;
    };
    let expected = indent.parent_indent_of(tree, body);
    if tree
        .prev_leaf(brace)
        .is_some_and(|n| tree.text(n) == expected)
    {
        return;
    }
    let at = tree.start_offset(brace);
    let _ = cx.fix(at, "Expected newline before '}'", |tree| {
        tree.upsert_whitespace_before(brace, &expected);
    });
}

fn separate_other_declarations(body: NodeId, indent: &IndentConfig, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let Some(next) = entries(tree, body)
        .last()
        .and_then(|&last| {
            tree.next_siblings(last)
                .find(|&n| !tree.is_part_of_comment(n))
        })
        .filter(|&n| !tree.is_before_code_sibling(n, RBRACE))
    else {
        return;
    };
    let expected = format!("\n{}", indent.sibling_indent_of(tree, body));
    if tree.text(next) == expected {
        return;
    }
    let at = tree.start_offset(next) + 1;
    let message = "Expected blank line between enum entries and other declaration(s)";
    let _ = cx.fix(at, message, |tree| {
        tree.upsert_whitespace_before(next, &expected);
    });
}

impl Rule for EnumWrapping {
    fn interests(&self) -> KindSet {
        KindSet::new(&[CLASS])
    }

    fn before_children(&mut self, class: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        let tree = cx.tree();
        if !tree.has_modifier(class, ENUM_KEYWORD) {
            return;
        }
        let Some(body) = tree.child_of_kind(class, CLASS_BODY) else {
            return;
        };
        let comment = wrap_first_comment(body, &indent, cx);
        let tree = cx.tree();
        let wrap = comment
            || tree.text_contains(body, '\n')
            || entries(tree, body)
                .iter()
                .any(|&n| has_annotation(tree, n))
            || tree
                .children(body)
                .any(|child| tree.children(child).any(|n| tree.is_part_of_comment(n)));
        if wrap {
            for entry in entries(cx.tree(), body) {
                wrap_entry(entry, &indent, cx);
            }
            wrap_closing_brace(body, &indent, cx);
        }
        separate_other_declarations(body, &indent, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn wrapping_a_locked_line_is_skipped() {
        let source = "enum class A {\n    B, C,\n}\n";
        assert_eq!(format_line(ENTRY, source, 1), source);
    }
}
