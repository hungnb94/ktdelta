//! What the two context receiver wrapping rules of ktlint share.

use crate::engine::RuleContext;
use crate::syntax::SyntaxKind::{self, *};
use crate::syntax::{IndentConfig, NodeId, Tree, utf16_len};

/// How the two rules name what they wrap.
pub(super) struct Wording {
    /// The kind of the list items.
    pub(super) item: SyntaxKind,
    pub(super) name: &'static str,
}

/// Puts what follows the list on the next line, and every item on its own
/// line if the list is too long.
pub(super) fn wrap_list(
    list: NodeId,
    wording: &Wording,
    keeps_line: bool,
    indent: &IndentConfig,
    cx: &mut RuleContext<'_>,
) {
    let max_line_length = cx.max_line_length();
    let tree = cx.tree();
    let name = wording.name;
    if !keeps_line {
        let last = tree.last_leaf_or_self(list);
        let next = tree.next_leaf_where(last, |n| {
            !tree.is_white_space_without_newline(n) && !tree.is_part_of_comment(n)
        });
        if let Some(next) = next.filter(|&n| !tree.is_white_space_with_newline(n)) {
            let text = indent.parent_indent_of(tree, list);
            let at = tree.start_offset(next);
            let message = format!("Expected a newline after the {name}");
            let _ = cx.fix(at, message, |tree| {
                tree.upsert_whitespace_before(next, &text);
            });
        }
    }
    let tree = cx.tree();
    if !is_too_long(tree, list, &tree.text(list), max_line_length) {
        return;
    }
    let items: Vec<NodeId> = tree
        .children(list)
        .filter(|&n| tree.kind(n) == wording.item)
        .collect();
    for item in items {
        let tree = cx.tree();
        let Some(previous) = tree.prev_leaf(item) else {
            continue;
        };
        let text = indent.child_indent_of(tree, list);
        let at = tree.start_offset(item);
        let message = format!("Newline expected before {name} as max line length is violated");
        let _ = cx.fix(at, message, |tree| {
            tree.upsert_whitespace_after(previous, &text);
        });
    }
    let tree = cx.tree();
    if let Some(close) = tree.child_of_kind(list, RPAR) {
        let text = tree.indent(list);
        let at = tree.start_offset(close);
        let message = "Newline expected before closing parenthesis as max line length is violated";
        let _ = cx.fix(at, message, |tree| {
            tree.upsert_whitespace_before(close, &text);
        });
    }
}

fn is_too_long(tree: &Tree, node: NodeId, text: &str, max_line_length: usize) -> bool {
    !text.contains('\n')
        && utf16_len(&tree.indent_without_newline(node)) + utf16_len(text) > max_line_length
}

/// Wraps the type arguments of a too long context entry.
pub(super) fn wrap_type_arguments(
    list: NodeId,
    name: &str,
    indent: &IndentConfig,
    cx: &mut RuleContext<'_>,
) {
    let max_line_length = cx.max_line_length();
    let tree = cx.tree();
    let owner = tree
        .parent(list)
        .map(|p| tree.text(p).into_owned())
        .unwrap_or_default();
    if !is_too_long(tree, list, &owner, max_line_length) {
        return;
    }
    let projections: Vec<NodeId> = tree
        .children(list)
        .filter(|&n| tree.kind(n) == TYPE_PROJECTION)
        .collect();
    for projection in projections {
        let tree = cx.tree();
        let text = indent.child_indent_of(tree, list);
        let at = tree.start_offset(projection);
        let message = format!(
            "Newline expected before {name} type projection as max line length is violated"
        );
        let _ = cx.fix(at, message, |tree| {
            tree.upsert_whitespace_before(projection, &text);
        });
    }
    let tree = cx.tree();
    if let Some(close) = tree.child_of_kind(list, GT) {
        let text = indent.child_indent_of(tree, list);
        let at = tree.start_offset(close);
        let message =
            "Newline expected before closing angle bracket as max line length is violated";
        let _ = cx.fix(at, message, |tree| {
            tree.upsert_whitespace_before(close, &text);
        });
    }
}

/// Whether `list` belongs to the type of a parameter in a parameter list.
pub(super) fn parameter_list_of_type(tree: &Tree, list: NodeId) -> Option<NodeId> {
    let function_type = tree
        .parent(list)
        .filter(|&n| tree.kind(n) == FUNCTION_TYPE)?;
    let reference = tree
        .parent(function_type)
        .filter(|&n| tree.kind(n) == TYPE_REFERENCE)?;
    let parameter = tree
        .parent(reference)
        .filter(|&n| tree.kind(n) == VALUE_PARAMETER)?;
    tree.parent(parameter)
        .filter(|&n| tree.kind(n) == VALUE_PARAMETER_LIST)
}
