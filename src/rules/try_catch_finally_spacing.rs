use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("try-catch-finally-spacing").official_code_style_only(),
    create: || Box::new(TryCatchFinallySpacing),
};

struct TryCatchFinallySpacing;

const CLAUSES: KindSet = KindSet::new(&[TRY, CATCH, FINALLY]);

fn visit_block(block: NodeId, indent: &IndentConfig, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    if !tree.parent_kind(block).is_some_and(|k| CLAUSES.contains(k)) {
        return;
    }
    if let Some(brace) = tree.child_of_kind(block, LBRACE)
        && tree
            .next_siblings(brace)
            .find(|&n| !tree.is_part_of_comment(n))
            .is_some_and(|n| !tree.text(n).starts_with('\n'))
    {
        let text = indent.sibling_indent_of(tree, block);
        let at = tree.start_offset(brace) + 1;
        let _ = cx.fix(at, "Expected a newline after '{'", |tree| {
            tree.upsert_whitespace_after(brace, &text);
        });
    }
    let tree = cx.tree();
    if let Some(brace) = tree.child_of_kind(block, RBRACE)
        && tree
            .prev_siblings(brace)
            .find(|&n| !tree.is_part_of_comment(n))
            .is_some_and(|n| !tree.text(n).starts_with('\n'))
    {
        let text = indent.parent_indent_of(tree, block);
        let at = tree.start_offset(brace);
        let _ = cx.fix(at, "Expected a newline before '}'", |tree| {
            tree.upsert_whitespace_before(brace, &text);
        });
    }
}

fn visit_clause(clause: NodeId, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let spaced = tree
        .prev_leaf_where(clause, |n| !tree.is_part_of_comment(n))
        .is_none_or(|n| tree.text(n) == " ");
    if spaced {
        return;
    }
    let name = if tree.kind(clause) == CATCH {
        "catch"
    } else {
        "finally"
    };
    let message = format!("A single space is required before '{name}'");
    let at = tree.start_offset(clause);
    let _ = cx.fix(at, message, |tree| {
        tree.upsert_whitespace_before(clause, " ");
    });
}

impl Rule for TryCatchFinallySpacing {
    fn interests(&self) -> KindSet {
        KindSet::new(&[BLOCK, CATCH, FINALLY])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        if cx.tree().kind(node) == BLOCK {
            visit_block(node, &indent, cx);
        } else {
            visit_clause(node, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ops::RangeInclusive;

    use super::*;
    use crate::rules::format_line;

    #[test]
    fn splitting_a_locked_line_is_skipped() {
        let source = "val a =\n    try { b() } finally { c() }\n";
        assert_eq!(format_line(ENTRY, source, 1), source);
    }

    #[test]
    fn joining_behind_a_line_comment_is_skipped_for_changed_lines() {
        let source = "fun a() {\n    try {\n    } // b\n    finally {\n    }\n}\n";
        let config = crate::editorconfig::Config::default();
        let result = crate::engine::run_format(
            &[ENTRY],
            source,
            &config,
            Some(&[RangeInclusive::new(3, 4)]),
        )
        .unwrap();
        assert_eq!(result.output, source);
    }
}
