//! ktlint's `chain-method-continuation`.

use crate::editorconfig::OFF;
use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta, RunAfter};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("chain-method-continuation")
        .run_after(const { &[RunAfter::regardless("argument-list-wrapping")] })
        .official_code_style_only(),
    create: || Box::new(ChainMethodContinuation::default()),
};

const CHAIN_OPERATORS: KindSet = KindSet::new(&[DOT, SAFE_ACCESS]);
const QUALIFIED: KindSet = KindSet::new(&[DOT_QUALIFIED_EXPRESSION, SAFE_ACCESS_EXPRESSION]);
const WRAPPERS: KindSet = KindSet::new(&[
    CALL_EXPRESSION,
    ARRAY_ACCESS_EXPRESSION,
    PREFIX_EXPRESSION,
    POSTFIX_EXPRESSION,
]);
const CHAINABLE: KindSet = QUALIFIED.union(WRAPPERS);
const GROUP_CLOSERS: KindSet = KindSet::new(&[CLOSING_QUOTE, RBRACE, RBRACKET, RPAR]);

#[derive(Default)]
struct ChainMethodContinuation {
    indent: IndentConfig,
    max_line_length: usize,
    force_multiline_at: usize,
}

struct Chain {
    root: NodeId,
    operators: Vec<NodeId>,
    newline_before_first: bool,
    newline_between: bool,
    newline_after_last: bool,
}

impl Chain {
    fn has_newline(&self) -> bool {
        self.newline_before_first || self.newline_between || self.newline_after_last
    }
}

fn follows_newline_sibling(tree: &Tree, node: NodeId) -> bool {
    tree.prev_siblings(node)
        .any(|n| tree.is_white_space_with_newline(n))
}

fn chain_of(tree: &Tree, node: NodeId) -> Option<Chain> {
    let kind = tree.kind(node);
    if QUALIFIED.contains(kind) {
        let operator = tree
            .children(node)
            .find(|&n| CHAIN_OPERATORS.contains(tree.kind(n)))?;
        let mut chain = qualified_chain(tree, node, operator);
        if chain.operators.len() == 1 {
            chain.newline_before_first = tree
                .prev_code_sibling(operator)
                .is_some_and(|n| tree.text_contains(n, '\n'))
                || follows_newline_sibling(tree, operator);
            chain.newline_between = false;
        } else if chain.operators.len() == 2 && !chain.newline_between {
            chain.newline_between = follows_newline_sibling(tree, chain.operators[0]);
        }
        Some(chain)
    } else if WRAPPERS.contains(kind) {
        let mut chains = tree.children(node).filter_map(|n| chain_of(tree, n));
        let only = chains.next();
        if chains.next().is_some() { None } else { only }
    } else {
        None
    }
}

fn qualified_chain(tree: &Tree, node: NodeId, operator: NodeId) -> Chain {
    let before = tree
        .prev_code_sibling(operator)
        .and_then(|n| chain_of(tree, n));
    let next = tree.next_code_sibling(operator);
    let after = next.and_then(|n| chain_of(tree, n));
    let newline_after_last = after.as_ref().is_some_and(Chain::has_newline)
        || next.is_some_and(|n| tree.text_contains(n, '\n'))
        || tree
            .next_siblings(operator)
            .any(|n| tree.is_white_space_with_newline(n));
    let newline_between = before
        .as_ref()
        .is_some_and(|c| c.newline_between || c.newline_after_last)
        || follows_newline_sibling(tree, operator);
    let newline_before_first = before.as_ref().is_some_and(|c| c.newline_before_first);
    let mut operators = before.map(|c| c.operators).unwrap_or_default();
    operators.push(operator);
    operators.extend(after.into_iter().flat_map(|c| c.operators));
    Chain {
        root: node,
        operators,
        newline_before_first,
        newline_between,
        newline_after_last,
    }
}

fn is_java_class_reference(tree: &Tree, operator: NodeId) -> bool {
    tree.parent_kind(operator) == Some(DOT_QUALIFIED_EXPRESSION)
        && tree
            .prev_code_sibling(operator)
            .is_some_and(|n| tree.kind(n) == CLASS_LITERAL_EXPRESSION)
        && tree.next_code_sibling(operator).is_some_and(|n| {
            tree.kind(n) == REFERENCE_EXPRESSION && tree.text(tree.first_leaf_or_self(n)) == "java"
        })
}

fn ends_in_reference(tree: &Tree, node: NodeId) -> bool {
    tree.last_child(node)
        .is_some_and(|n| tree.kind(n) == REFERENCE_EXPRESSION)
}

fn is_in_qualified_name(tree: &Tree, operator: NodeId) -> bool {
    let Some(parent) = tree.parent(operator) else {
        return false;
    };
    tree.kind(parent) == DOT_QUALIFIED_EXPRESSION
        && tree.first_child(parent).is_some_and(|first| {
            tree.kind(first) == REFERENCE_EXPRESSION || ends_in_reference(tree, first)
        })
        && ends_in_reference(tree, parent)
}

/// Whether the operator belongs behind the bracket that closes a wrapped group.
fn joins_closing_element(tree: &Tree, operator: NodeId) -> bool {
    tree.prev_leaf_where(operator, |n| !tree.is_white_space(n))
        .filter(|&n| GROUP_CLOSERS.contains(tree.kind(n)))
        .is_some_and(|closer| {
            tree.is_newline_space(tree.prev_leaf(closer))
                || (tree.kind(closer) == CLOSING_QUOTE
                    && tree.parent(closer).is_some_and(|template| {
                        tree.kind(template) == STRING_TEMPLATE
                            && tree.children(template).any(|n| tree.text(n) == "\n")
                    }))
        })
}

fn lambda_brace(tree: &Tree, operator: NodeId) -> Option<NodeId> {
    let call = tree
        .next_code_sibling(operator)
        .filter(|&n| tree.kind(n) == CALL_EXPRESSION)?;
    [LAMBDA_ARGUMENT, LAMBDA_EXPRESSION, FUNCTION_LITERAL, LBRACE]
        .into_iter()
        .try_fold(call, |node, kind| tree.child_of_kind(node, kind))
}

impl ChainMethodContinuation {
    fn should_wrap(&self, tree: &Tree, chain: &Chain) -> bool {
        let on_string_template = chain
            .operators
            .first()
            .and_then(|&n| tree.prev_code_sibling(n))
            .is_some_and(|n| tree.kind(n) == STRING_TEMPLATE);
        if chain.newline_between {
            true
        } else if on_string_template && !chain.newline_after_last {
            false
        } else {
            !chain.newline_before_first
                && !chain.newline_after_last
                && chain.operators.len() >= self.force_multiline_at
        }
    }

    fn exceeds_max_line_length(&self, tree: &Tree, chain: &Chain) -> bool {
        if self.max_line_length == OFF || tree.parent_kind(chain.root) == Some(BINARY_EXPRESSION) {
            return false;
        }
        let stop = chain
            .operators
            .last()
            .and_then(|&n| lambda_brace(tree, n))
            .or_else(|| tree.next_leaf(tree.last_leaf_or_self(chain.root)));
        let line: Vec<NodeId> = tree
            .leaves_on_line(chain.root)
            .into_iter()
            .take_while(|&n| {
                !(tree.is_white_space_without_newline(n)
                    && tree
                        .next_leaf(n)
                        .is_some_and(|next| tree.kind(next) == EOL_COMMENT))
                    && tree.kind(n) != EOL_COMMENT
                    && Some(n) != stop
            })
            .collect();
        tree.line_length(&line) > self.max_line_length
    }

    fn fix_before_operators(&self, chain: &Chain, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let wrap = self.should_wrap(tree, chain) || self.exceeds_max_line_length(tree, chain);
        let operators: Vec<NodeId> = chain
            .operators
            .iter()
            .copied()
            .filter(|&n| !is_java_class_reference(tree, n) && !is_in_qualified_name(tree, n))
            .collect();
        for operator in operators {
            let tree = cx.tree();
            let at = tree.start_offset(operator);
            let previous = tree.prev_leaf(operator);
            if joins_closing_element(tree, operator) {
                if let Some(space) = previous.filter(|&n| tree.is_white_space_with_newline(n)) {
                    let message = format!("Unexpected newline before '{}'", tree.text(operator));
                    let _ = cx.fix(at, message, |tree| tree.remove(space));
                }
                continue;
            }
            let Some(parent) = tree.parent(operator) else {
                continue;
            };
            let commented = tree.children(parent).any(|n| tree.is_part_of_comment(n));
            if (wrap || commented) && !tree.is_newline_space(previous) {
                let text = self.indent.child_indent_of(tree, parent);
                let message = format!("Expected newline before '{}'", tree.text(operator));
                let _ = cx.fix(at, message, |tree| {
                    tree.upsert_whitespace_before(operator, &text);
                });
            }
        }
    }
}

fn fix_after_operators(chain: &Chain, cx: &mut RuleContext<'_>) {
    for &operator in &chain.operators {
        let tree = cx.tree();
        let Some(space) = tree
            .next_leaf(operator)
            .filter(|&n| tree.is_white_space_with_newline(n))
        else {
            continue;
        };
        let at = tree.start_offset(space).saturating_sub(1);
        let message = format!("Unexpected newline after '{}'", tree.text(operator));
        let _ = cx.fix(at, message, |tree| tree.remove(space));
    }
}

impl Rule for ChainMethodContinuation {
    fn interests(&self) -> KindSet {
        CHAIN_OPERATORS
    }

    fn before_first_node(&mut self, cx: &mut RuleContext<'_>) {
        self.max_line_length = cx.max_line_length();
        let config = cx.config();
        self.indent = config.indent_config();
        self.force_multiline_at = config.chain_method_force_multiline_operators;
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if self.indent.disabled()
            || !CHAIN_OPERATORS.contains(tree.kind(node))
            || !tree
                .parent_kind(node)
                .is_some_and(|kind| QUALIFIED.contains(kind))
        {
            return;
        }
        let Some(mut outermost) = tree.parent(node) else {
            return;
        };
        while let Some(parent) = tree
            .parent(outermost)
            .filter(|&n| CHAINABLE.contains(tree.kind(n)))
        {
            outermost = parent;
        }
        let Some(chain) = chain_of(tree, outermost) else {
            return;
        };
        let excluded = matches!(
            tree.parent_kind(chain.root),
            Some(IMPORT_DIRECTIVE | PACKAGE_DIRECTIVE | LONG_STRING_TEMPLATE_ENTRY)
        );
        if chain.operators.first() != Some(&node) || excluded {
            return;
        }
        self.fix_before_operators(&chain, cx);
        fix_after_operators(&chain, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn splitting_a_locked_line_is_skipped() {
        let source = "val x = a.b().c().d().e()\n\nval y = 1\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
    }
}
