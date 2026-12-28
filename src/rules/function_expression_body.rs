//! ktlint's `function-expression-body`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::{self, *};
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("function-expression-body"),
    create: || Box::new(FunctionExpressionBody),
};

struct FunctionExpressionBody;

const MESSAGE: &str = "Function body should be replaced with body expression";

/// The only child of `block` apart from its braces, if it has this kind.
fn only_statement(tree: &Tree, block: NodeId, kind: SyntaxKind) -> Option<NodeId> {
    let mut statements = tree
        .children(block)
        .filter(|&n| !matches!(tree.kind(n), LBRACE | RBRACE | WHITE_SPACE));
    let first = statements.next().filter(|&n| tree.kind(n) == kind)?;
    statements.next().is_none().then_some(first)
}

fn unit_type_reference(tree: &mut Tree) -> NodeId {
    let identifier = tree.new_leaf(IDENTIFIER, "Unit");
    let reference = tree.new_composite(REFERENCE_EXPRESSION, &[identifier]);
    let user_type = tree.new_composite(USER_TYPE, &[reference]);
    tree.new_composite(TYPE_REFERENCE, &[user_type])
}

/// Puts `= value` where the block of `function` stands.
fn assign(tree: &mut Tree, function: NodeId, block: NodeId, value: NodeId) {
    let assignment = tree.new_leaf(EQ, "=");
    tree.insert(function, assignment, Some(block));
    let space = tree.new_leaf(WHITE_SPACE, " ");
    tree.insert(function, space, Some(block));
    tree.insert(function, value, Some(block));
    tree.remove(block);
}

fn assign_throw(tree: &mut Tree, function: NodeId, block: NodeId, throw: NodeId) {
    if let Some(space) = tree.prev_sibling(block)
        && tree.is_white_space(space)
    {
        tree.remove(space);
    }
    if tree.child_of_kind(function, TYPE_REFERENCE).is_none() {
        let colon = tree.new_leaf(COLON, ":");
        tree.insert(function, colon, Some(block));
        let space = tree.new_leaf(WHITE_SPACE, " ");
        tree.insert(function, space, Some(block));
        let unit = unit_type_reference(tree);
        tree.insert(function, unit, Some(block));
    }
    let space = tree.new_leaf(WHITE_SPACE, " ");
    tree.insert(function, space, Some(block));
    assign(tree, function, block, throw);
}

impl Rule for FunctionExpressionBody {
    fn interests(&self) -> KindSet {
        KindSet::new(&[BLOCK])
    }

    fn before_first_node(&mut self, cx: &mut RuleContext<'_>) {
        if cx.config().indent_config().disabled() {
            cx.stop_traversal();
        }
    }

    fn before_children(&mut self, block: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let Some(function) = tree.parent(block).filter(|&p| tree.kind(p) == FUN) else {
            return;
        };
        let at = tree.start_offset(block);
        let returns = tree
            .descendants(block)
            .filter(|&n| tree.kind(n) == RETURN_KEYWORD)
            .count();
        let value = only_statement(tree, block, RETURN)
            .filter(|_| returns <= 1)
            .and_then(|statement| tree.child_of_kind(statement, RETURN_KEYWORD))
            .and_then(|keyword| {
                tree.next_siblings(keyword)
                    .find(|&n| !tree.is_white_space(n))
            });
        if let Some(value) = value {
            let _ = cx.fix(at, MESSAGE, |tree| assign(tree, function, block, value));
            return;
        }
        if let Some(throw) = only_statement(tree, block, THROW) {
            let _ = cx.fix(at, MESSAGE, |tree| {
                assign_throw(tree, function, block, throw);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn collapsing_locked_lines_is_skipped() {
        let source = "fun a(): Int {\n    return 1\n}\n";
        assert_eq!(format_line(ENTRY, source, 2), source);
    }
}
