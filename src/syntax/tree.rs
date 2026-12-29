use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

use super::{KindSet, SyntaxKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId(u32);

impl NodeId {
    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug)]
pub(crate) struct NodeData {
    pub(crate) kind: SyntaxKind,
    pub(crate) parent: Option<NodeId>,
    pub(crate) prev: Option<NodeId>,
    pub(crate) next: Option<NodeId>,
    pub(crate) first: Option<NodeId>,
    pub(crate) last: Option<NodeId>,
    pub(crate) len: u32,
    pub(crate) text_start: u32,
    pub(crate) summary: KindSet,
}

impl NodeData {
    fn new(kind: SyntaxKind) -> NodeData {
        NodeData {
            kind,
            parent: None,
            prev: None,
            next: None,
            first: None,
            last: None,
            len: 0,
            text_start: 0,
            summary: KindSet::new(&[kind]),
        }
    }
}

#[derive(Debug, Default)]
struct OffsetCache {
    revision: u64,
    /// Counts the computations; unlike a revision it is never used twice.
    computation: u64,
    /// Per node, the computation that last saw it attached, and its offset.
    offsets: Vec<(u64, u32)>,
}

impl OffsetCache {
    /// `None` for a node that was not in the tree at the last computation.
    fn get(&self, node: NodeId) -> Option<usize> {
        let &(computation, offset) = self.offsets.get(node.index())?;
        (computation == self.computation && computation > 0).then_some(offset as usize)
    }
}

#[derive(Debug, Default)]
struct LineCache {
    revision: u64,
    newlines: Rc<[usize]>,
}

/// An arena syntax tree. Leaf text points into an append-only buffer, so
/// parsing copies no token text, and `text` always mirrors the attached tree.
#[derive(Debug)]
pub struct Tree {
    pub(crate) nodes: Vec<NodeData>,
    pub(crate) buffer: String,
    pub(crate) text: String,
    pub(crate) revision: u64,
    pub(crate) journal: super::journal::Journal,
    root: NodeId,
    offsets: RefCell<OffsetCache>,
    lines: RefCell<LineCache>,
}

impl Tree {
    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn source(&self) -> &str {
        &self.text
    }

    /// Changes whenever the tree does.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// For a tree that is again as it was at `revision`.
    pub(super) fn restore_revision(&mut self, revision: u64) {
        self.revision = revision;
        let cache = self.offsets.get_mut();
        // The later numbers will be used again, for other trees.
        if cache.revision > revision {
            cache.revision = 0;
        }
        let lines = self.lines.get_mut();
        if lines.revision > revision {
            lines.revision = 0;
        }
    }

    /// The offsets of the line feeds in the source.
    pub(crate) fn newlines(&self) -> Rc<[usize]> {
        let mut cache = self.lines.borrow_mut();
        if cache.revision != self.revision {
            cache.revision = self.revision;
            cache.newlines = self.text.match_indices('\n').map(|(at, _)| at).collect();
        }
        Rc::clone(&cache.newlines)
    }

    fn data(&self, node: NodeId) -> &NodeData {
        &self.nodes[node.index()]
    }

    pub(crate) fn data_mut(&mut self, node: NodeId) -> &mut NodeData {
        &mut self.nodes[node.index()]
    }

    pub(crate) fn push_node(&mut self, kind: SyntaxKind) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(NodeData::new(kind));
        id
    }

    pub fn kind(&self, node: NodeId) -> SyntaxKind {
        self.data(node).kind
    }

    /// The kinds of `node` and its descendants. Removals do not shrink it.
    pub fn summary(&self, node: NodeId) -> &KindSet {
        &self.data(node).summary
    }

    pub fn parent(&self, node: NodeId) -> Option<NodeId> {
        self.data(node).parent
    }

    pub fn first_child(&self, node: NodeId) -> Option<NodeId> {
        self.data(node).first
    }

    pub fn last_child(&self, node: NodeId) -> Option<NodeId> {
        self.data(node).last
    }

    pub fn next_sibling(&self, node: NodeId) -> Option<NodeId> {
        self.data(node).next
    }

    pub fn prev_sibling(&self, node: NodeId) -> Option<NodeId> {
        self.data(node).prev
    }

    pub fn is_leaf(&self, node: NodeId) -> bool {
        self.data(node).first.is_none()
    }

    pub fn children(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self.first_child(node), move |&n| self.next_sibling(n))
    }

    pub fn child_of_kind(&self, node: NodeId, kind: SyntaxKind) -> Option<NodeId> {
        self.children(node).find(|&child| self.kind(child) == kind)
    }

    /// `node` and every node below it, in document order.
    pub fn descendants(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(Some(node), move |&current| {
            if let Some(child) = self.first_child(current) {
                return Some(child);
            }
            let mut current = current;
            while current != node {
                if let Some(next) = self.next_sibling(current) {
                    return Some(next);
                }
                current = self.parent(current)?;
            }
            None
        })
    }

    /// The parents of `node`, nearest first.
    pub fn ancestors(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self.parent(node), move |&n| self.parent(n))
    }

    pub fn first_leaf_or_self(&self, node: NodeId) -> NodeId {
        std::iter::successors(Some(node), |&n| self.first_child(n))
            .last()
            .unwrap_or(node)
    }

    pub fn last_leaf_or_self(&self, node: NodeId) -> NodeId {
        std::iter::successors(Some(node), |&n| self.last_child(n))
            .last()
            .unwrap_or(node)
    }

    fn next_leaf_any(&self, node: NodeId) -> Option<NodeId> {
        if !self.is_leaf(node) {
            return Some(self.first_leaf_or_self(node));
        }
        let mut current = node;
        loop {
            if let Some(next) = self.next_sibling(current) {
                return Some(self.first_leaf_or_self(next));
            }
            current = self.parent(current)?;
        }
    }

    fn prev_leaf_any(&self, node: NodeId) -> Option<NodeId> {
        let mut current = node;
        loop {
            if let Some(prev) = self.prev_sibling(current) {
                return Some(self.last_leaf_or_self(prev));
            }
            current = self.parent(current)?;
        }
    }

    /// The next non-empty leaf. For a composite node this is its own first
    /// leaf, as in ktlint.
    pub fn next_leaf(&self, node: NodeId) -> Option<NodeId> {
        std::iter::successors(self.next_leaf_any(node), |&n| self.next_leaf_any(n))
            .find(|&n| self.text_len(n) > 0)
    }

    /// The previous non-empty leaf, which lies before the whole node even for
    /// a composite one, as in ktlint.
    pub fn prev_leaf(&self, node: NodeId) -> Option<NodeId> {
        std::iter::successors(self.prev_leaf_any(node), |&n| self.prev_leaf_any(n))
            .find(|&n| self.text_len(n) > 0)
    }

    pub fn text_len(&self, node: NodeId) -> usize {
        self.data(node).len as usize
    }

    pub fn is_attached(&self, node: NodeId) -> bool {
        node == self.root || self.ancestors(node).any(|n| n == self.root)
    }

    /// The offset of an attached node, computed from the preceding siblings
    /// back to one that no edit since the cached offsets has moved. Prefer
    /// `start_offset` for repeated queries on an unchanged tree.
    pub(crate) fn walk_offset(&self, node: NodeId) -> usize {
        let cache = self.offsets.borrow();
        if cache.revision == self.revision
            && let Some(offset) = cache.get(node)
        {
            return offset;
        }
        let unmoved_up_to = self.journal.unchanged_prefix(cache.revision);
        let mut offset = 0;
        let mut current = node;
        while let Some(parent) = self.parent(current) {
            let mut sibling = self.prev_sibling(current);
            while let Some(s) = sibling {
                let len = self.text_len(s);
                if let Some(limit) = unmoved_up_to
                    && len > 0
                    && let Some(at) = cache.get(s)
                    && at + len <= limit
                {
                    return offset + at + len;
                }
                offset += len;
                sibling = self.prev_sibling(s);
            }
            current = parent;
        }
        offset
    }

    pub fn start_offset(&self, node: NodeId) -> usize {
        // A transaction keeps the cached offsets, as it may be rolled back.
        if self.journal.is_recording() && self.offsets.borrow().revision != self.revision {
            return self.walk_offset(node);
        }
        let mut cache = self.offsets.borrow_mut();
        // Nodes added without a new revision are detached and need no offset.
        cache.offsets.resize(self.nodes.len(), (0, 0));
        if cache.revision != self.revision {
            cache.revision = self.revision;
            cache.computation += 1;
            let computation = cache.computation;
            let mut offset = 0;
            for n in self.descendants(self.root) {
                cache.offsets[n.index()] = (computation, offset);
                if self.is_leaf(n) {
                    offset += self.data(n).len;
                }
            }
        }
        cache.offsets[node.index()].1 as usize
    }

    pub fn end_offset(&self, node: NodeId) -> usize {
        self.start_offset(node) + self.text_len(node)
    }

    pub(crate) fn leaf_text(&self, node: NodeId) -> &str {
        let data = self.data(node);
        let start = data.text_start as usize;
        &self.buffer[start..start + data.len as usize]
    }

    /// The text of a node. Only detached composite nodes allocate.
    pub fn text(&self, node: NodeId) -> Cow<'_, str> {
        if self.is_leaf(node) {
            Cow::Borrowed(self.leaf_text(node))
        } else if self.is_attached(node) {
            let start = self.start_offset(node);
            Cow::Borrowed(&self.text[start..start + self.text_len(node)])
        } else {
            Cow::Owned(
                self.descendants(node)
                    .filter(|&n| self.is_leaf(n))
                    .map(|n| self.leaf_text(n))
                    .collect(),
            )
        }
    }
}

/// Builds a tree from a depth-first walk over `source`.
pub struct TreeBuilder {
    tree: Tree,
    open: Vec<NodeId>,
    offset: u32,
}

impl TreeBuilder {
    pub fn new(source: String, root: SyntaxKind) -> TreeBuilder {
        let mut tree = Tree {
            nodes: Vec::with_capacity(source.len() / 2),
            text: source.clone(),
            buffer: source,
            revision: 1,
            journal: Default::default(),
            root: NodeId(0),
            offsets: RefCell::default(),
            lines: RefCell::default(),
        };
        tree.push_node(root);
        TreeBuilder {
            open: vec![tree.root],
            tree,
            offset: 0,
        }
    }

    fn append(&mut self, node: NodeId) {
        let Some(&parent) = self.open.last() else {
            return;
        };
        let last = self.tree.data(parent).last;
        let data = self.tree.data_mut(node);
        data.parent = Some(parent);
        data.prev = last;
        match last {
            Some(last) => self.tree.data_mut(last).next = Some(node),
            None => self.tree.data_mut(parent).first = Some(node),
        }
        self.tree.data_mut(parent).last = Some(node);
    }

    pub fn start(&mut self, kind: SyntaxKind) {
        let node = self.tree.push_node(kind);
        self.append(node);
        self.open.push(node);
    }

    /// Adds a leaf made of the next `len` bytes of the source.
    pub fn token(&mut self, kind: SyntaxKind, len: usize) {
        let node = self.tree.push_node(kind);
        let data = self.tree.data_mut(node);
        data.text_start = self.offset;
        data.len = len as u32;
        self.offset += len as u32;
        self.append(node);
    }

    pub fn finish(&mut self) {
        if let Some(node) = self.open.pop() {
            let len: u32 = self
                .tree
                .children(node)
                .map(|c| self.tree.data(c).len)
                .sum();
            let summary = self
                .tree
                .children(node)
                .fold(self.tree.data(node).summary, |set, c| {
                    set.union(self.tree.data(c).summary)
                });
            let data = self.tree.data_mut(node);
            data.len = len;
            data.summary = summary;
        }
    }

    pub fn build(mut self) -> Tree {
        while !self.open.is_empty() {
            self.finish();
        }
        self.tree
    }
}
