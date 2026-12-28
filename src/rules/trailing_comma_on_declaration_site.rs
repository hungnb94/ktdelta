//! ktlint's `trailing-comma-on-declaration-site`.

use super::trailing_comma_on_call_site::trailing_comma;
use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta, RunAfter};
use crate::syntax::SyntaxKind::{self, *};
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("trailing-comma-on-declaration-site")
        .run_after(const { &[RunAfter::only_when_enabled("wrapping")] })
        .run_as_late_as_possible(),
    create: || Box::new(TrailingCommaOnDeclarationSite::default()),
};

#[derive(Default)]
struct TrailingCommaOnDeclarationSite {
    allow: bool,
}

fn newline_between(tree: &Tree, node: NodeId, from: SyntaxKind, to: SyntaxKind) -> bool {
    match (tree.child_of_kind(node, from), tree.child_of_kind(node, to)) {
        (Some(from), Some(to)) => tree.has_newline_in_closed_range(from, to),
        _ => false,
    }
}

fn is_multiline(tree: &Tree, node: NodeId) -> bool {
    if let Some(parent) = tree.parent(node)
        && tree.kind(parent) == FUNCTION_LITERAL
    {
        return is_multiline(tree, parent);
    }
    match tree.kind(node) {
        FUNCTION_LITERAL => newline_between(tree, node, VALUE_PARAMETER_LIST, ARROW),
        WHEN_ENTRY => match (tree.first_child(node), tree.child_of_kind(node, ARROW)) {
            (Some(first), Some(arrow)) => tree.has_newline_in_closed_range(first, arrow),
            _ => false,
        },
        DESTRUCTURING_DECLARATION => newline_between(tree, node, LPAR, RPAR),
        VALUE_PARAMETER_LIST if tree.child_of_kind(node, VALUE_PARAMETER).is_none() => false,
        _ => tree.text_contains(node, '\n'),
    }
}

/// The token in front of which the trailing comma of an enum belongs, and
/// whether the rule looks at it at all.
fn enum_end(tree: &Tree, class: NodeId, allow: bool) -> Option<NodeId> {
    if !tree.has_modifier(class, ENUM_KEYWORD) {
        return None;
    }
    let body = tree.child_of_kind(class, CLASS_BODY)?;
    let entries: Vec<NodeId> = tree
        .children(body)
        .filter(|&n| tree.kind(n) == ENUM_ENTRY)
        .collect();
    let &last = entries.last()?;
    let end = tree
        .child_of_kind(last, SEMICOLON)
        .or_else(|| tree.last_child(body))?;
    if !allow && tree.kind(end) == RBRACE {
        return Some(end);
    }
    let last_two_share_line = entries.len() >= 2
        && !tree.has_newline_in_closed_range(entries[entries.len() - 2], last);
    (!last_two_share_line).then_some(end)
}

impl TrailingCommaOnDeclarationSite {
    fn visit_list(&self, node: NodeId, closing: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let kind = tree.kind(node);
        // The parser leaves a `when` guard unwrapped behind its `if`.
        if kind == WHEN_ENTRY && tree.child_of_kind(node, IF_KEYWORD).is_some() {
            return;
        }
        let comma = tree
            .prev_leaf(closing)
            .and_then(|n| trailing_comma(tree, n));
        let multiline = is_multiline(tree, node);
        match comma {
            Some(comma) if multiline && self.allow => {
                let arrow = tree
                    .parent(closing)
                    .filter(|&n| tree.kind(n) == WHEN_ENTRY)
                    .and_then(|n| tree.child_of_kind(n, ARROW).map(|arrow| (n, arrow)));
                if let Some((entry, arrow)) = arrow
                    && let Some(before_arrow) = tree.prev_leaf(arrow)
                    && !tree.is_white_space_with_newline(before_arrow)
                {
                    let indent = tree.indent(entry);
                    let at = tree.start_offset(comma);
                    let message = format!(
                        "Expected a newline between the trailing comma and  \"{}\"",
                        tree.text(closing)
                    );
                    let _ = cx.fix(at, message, |tree| {
                        tree.upsert_whitespace_after(before_arrow, &indent);
                    });
                }
            }
            Some(comma) => {
                let at = tree.start_offset(comma);
                let message = format!(
                    "Unnecessary trailing comma before \"{}\"",
                    tree.text(closing)
                );
                let _ = cx.fix(at, message, |tree| tree.remove(comma));
            }
            None if multiline && self.allow => self.add_comma(node, closing, cx),
            None => {}
        }
    }

    fn add_comma(&self, node: NodeId, closing: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let Some(previous) = tree.prev_code_leaf(closing) else {
            return;
        };
        let before_arrow = matches!(tree.kind(node), WHEN_ENTRY | FUNCTION_LITERAL)
            .then(|| tree.child_of_kind(node, ARROW))
            .flatten()
            .and_then(|arrow| tree.prev_leaf(arrow));
        let add_newline = before_arrow.is_some_and(|n| !tree.is_white_space_with_newline(n));
        let message = format!(
            "Missing trailing comma{} before \"{}\"",
            if add_newline { " and newline" } else { "" },
            tree.text(closing)
        );
        let at = tree.end_offset(previous);
        let indent = tree
            .parent(previous)
            .map(|parent| tree.indent(parent))
            .unwrap_or_default();
        let in_enum_entry = tree.parent_kind(closing) == Some(ENUM_ENTRY);
        let parent_indent = tree
            .parent(previous)
            .and_then(|parent| tree.prev_leaf(parent))
            .filter(|&n| tree.is_white_space(n))
            .map(|n| tree.text(n).into_owned())
            .unwrap_or_else(|| tree.indent(previous));
        let _ = cx.fix(at, message, |tree| {
            if add_newline && let Some(space) = before_arrow {
                if tree.is_white_space(space) {
                    tree.replace_text(space, &indent);
                } else if let Some(before) = tree
                    .prev_code_leaf(closing)
                    .and_then(|n| tree.next_leaf(n))
                {
                    let new = tree.new_leaf(WHITE_SPACE, &indent);
                    tree.insert_before(before, new);
                }
            }
            let comma = tree.new_leaf(COMMA, ",");
            if in_enum_entry {
                let entry = tree.parent(closing).unwrap_or(closing);
                tree.insert_before(closing, comma);
                let space = tree.new_leaf(WHITE_SPACE, &parent_indent);
                tree.insert(entry, space, None);
                let semicolon = tree.new_leaf(SEMICOLON, ";");
                tree.insert(entry, semicolon, None);
                tree.remove(closing);
            } else if let Some(before) = tree
                .prev_code_leaf(closing)
                .and_then(|n| tree.next_leaf(n))
            {
                tree.insert_before(before, comma);
            }
        });
    }
}

impl Rule for TrailingCommaOnDeclarationSite {
    fn interests(&self) -> KindSet {
        KindSet::new(&[
            CLASS,
            DESTRUCTURING_DECLARATION,
            FUNCTION_LITERAL,
            TYPE_PARAMETER_LIST,
            VALUE_PARAMETER_LIST,
            WHEN_ENTRY,
        ])
    }

    fn before_first_node(&mut self, cx: &mut RuleContext<'_>) {
        self.allow = cx.config().allow_trailing_comma;
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let last = |kind| tree.children(node).filter(|&n| tree.kind(n) == kind).last();
        let closing = match tree.kind(node) {
            CLASS => enum_end(tree, node, self.allow),
            DESTRUCTURING_DECLARATION => last(RPAR),
            FUNCTION_LITERAL => last(ARROW),
            TYPE_PARAMETER_LIST => tree.child_of_kind(node, GT),
            VALUE_PARAMETER_LIST if tree.parent_kind(node) != Some(FUNCTION_LITERAL) => last(RPAR),
            WHEN_ENTRY => {
                let in_subjectless_when = tree
                    .parent(node)
                    .is_some_and(|when| tree.child_of_kind(when, LPAR).is_none());
                if in_subjectless_when || tree.child_of_kind(node, ELSE_KEYWORD).is_some() {
                    None
                } else {
                    tree.child_of_kind(node, ARROW)
                }
            }
            _ => None,
        };
        if let Some(closing) = closing {
            self.visit_list(node, closing, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn a_comma_for_a_locked_line_is_not_added() {
        let source = "fun foo(\n    a: Int\n) = a\n";
        assert_eq!(format_line(ENTRY, source, 1), source);
    }
}
