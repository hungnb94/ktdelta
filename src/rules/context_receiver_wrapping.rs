//! ktlint's `context-receiver-wrapping`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use super::context_wrapping::{Wording, parameter_list_of_type, wrap_list, wrap_type_arguments};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("context-receiver-wrapping"),
    create: || Box::new(ContextReceiverWrapping),
};

struct ContextReceiverWrapping;

impl Rule for ContextReceiverWrapping {
    fn interests(&self) -> KindSet {
        KindSet::new(&[CONTEXT_RECEIVER_LIST, TYPE_ARGUMENT_LIST])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        let tree = cx.tree();
        if tree.kind(node) == TYPE_ARGUMENT_LIST {
            if tree.is_part_of(node, CONTEXT_RECEIVER) {
                wrap_type_arguments(node, "context receiver", &indent, cx);
            }
        } else if tree.child_of_kind(node, CONTEXT_RECEIVER).is_some() {
            let keeps_line = parameter_list_of_type(tree, node).is_some();
            let wording = Wording {
                item: CONTEXT_RECEIVER,
                name: "context receiver",
            };
            wrap_list(node, &wording, keeps_line, &indent, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn splitting_a_locked_line_is_skipped() {
        let source = "context(A) fun b() = 1\n\nval c = 1\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
    }
}
