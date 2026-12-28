//! The stack of indent levels the rule keeps while it walks the tree.

use crate::syntax::{NodeId, Tree};

pub(super) struct IndentContext {
    pub(super) from: NodeId,
    pub(super) to: NodeId,
    pub(super) node_indent: String,
    pub(super) first_child_indent: String,
    pub(super) child_indent: String,
    pub(super) last_child_indent: String,
    /// The child indent counts from the first line break below `from`.
    pub(super) activated: bool,
}

impl IndentContext {
    pub(super) fn indent(&self) -> String {
        if self.activated {
            format!("{}{}", self.node_indent, self.child_indent)
        } else {
            self.node_indent.clone()
        }
    }
}

/// What a new context sets besides its defaults.
pub(super) struct Span {
    from: NodeId,
    to: Option<NodeId>,
    node_indent: Option<String>,
    first: Option<String>,
    child: Option<String>,
    last: Option<String>,
    activated: bool,
}

impl Span {
    pub(super) fn from(from: NodeId) -> Span {
        Span {
            from,
            to: None,
            node_indent: None,
            first: None,
            child: None,
            last: None,
            activated: false,
        }
    }

    pub(super) fn to(mut self, to: NodeId) -> Span {
        self.to = Some(to);
        self
    }

    pub(super) fn node_indent(mut self, indent: &str) -> Span {
        self.node_indent = Some(indent.to_string());
        self
    }

    pub(super) fn first(mut self, indent: &str) -> Span {
        self.first = Some(indent.to_string());
        self
    }

    pub(super) fn child(mut self, indent: &str) -> Span {
        self.child = Some(indent.to_string());
        self
    }

    pub(super) fn last(mut self, indent: &str) -> Span {
        self.last = Some(indent.to_string());
        self
    }

    pub(super) fn activated(mut self) -> Span {
        self.activated = true;
        self
    }
}

#[derive(Default)]
pub(super) struct ContextStack(Vec<IndentContext>);

impl ContextStack {
    pub(super) fn top(&self) -> Option<&IndentContext> {
        self.0.last()
    }

    pub(super) fn current_indent(&self) -> String {
        self.top().map(IndentContext::indent).unwrap_or_default()
    }

    /// The nearest context that was not opened by a node matching `skip`.
    pub(super) fn nearest_not(&self, skip: impl Fn(NodeId) -> bool) -> Option<&IndentContext> {
        self.0.iter().rev().find(|context| !skip(context.from))
    }

    pub(super) fn activate(&mut self) {
        if let Some(context) = self.0.last_mut() {
            context.activated = true;
        }
    }

    /// Opens a context and returns the node it starts at.
    pub(super) fn open(&mut self, tree: &Tree, unit: &str, span: Span) -> NodeId {
        let child = span.child.unwrap_or_else(|| unit.to_string());
        self.0.push(IndentContext {
            from: span.from,
            to: span
                .to
                .unwrap_or_else(|| tree.last_leaf_or_self(span.from)),
            node_indent: span.node_indent.unwrap_or_else(|| self.current_indent()),
            first_child_indent: span.first.unwrap_or_else(|| child.clone()),
            last_child_indent: span.last.unwrap_or_else(|| child.clone()),
            child_indent: child,
            activated: span.activated,
        });
        span.from
    }

    /// Drops the contexts that end at or inside `node`.
    pub(super) fn close(&mut self, tree: &Tree, node: NodeId) {
        while self
            .top()
            .is_some_and(|c| c.to == node || tree.ancestors(c.to).any(|n| n == node))
        {
            self.0.pop();
        }
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }
}
