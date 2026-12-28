//! ktlint's `context-receiver-list-wrapping`.

use super::context_wrapping::{Wording, parameter_list_of_type, wrap_list, wrap_type_arguments};
use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("context-receiver-list-wrapping"),
    create: || Box::new(ContextReceiverListWrapping),
};

struct ContextReceiverListWrapping;

impl Rule for ContextReceiverListWrapping {
    fn interests(&self) -> KindSet {
        KindSet::new(&[CONTEXT_RECEIVER_LIST, TYPE_ARGUMENT_LIST])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let indent = cx.config().indent_config();
        let tree = cx.tree();
        if !tree.is_part_of(node, CONTEXT_RECEIVER_LIST)
            || tree.child_of_kind(node, CONTEXT_RECEIVER).is_some()
        {
            return;
        }
        if tree.kind(node) == CONTEXT_RECEIVER_LIST {
            let keeps_line = parameter_list_of_type(tree, node)
                .is_some_and(|list| tree.parent_kind(list) == Some(FUN));
            let wording = Wording {
                item: VALUE_PARAMETER,
                name: "context parameter",
            };
            wrap_list(node, &wording, keeps_line, &indent, cx);
        } else {
            wrap_type_arguments(node, "context parameter", &indent, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn splitting_a_locked_line_is_skipped() {
        let source = "context(a: A) fun b() = 1\n\nval c = 1\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
    }
}
