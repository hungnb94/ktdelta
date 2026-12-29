use super::SyntaxKind::{self, WHITE_SPACE};
use super::{NodeId, Tree};

#[derive(Debug)]
/// `at` is the offset the edit happened at, if it was in the attached tree.
/// Undoing in reverse order finds the node there again.
enum Change {
    Inserted {
        node: NodeId,
        at: Option<usize>,
    },
    Removed {
        node: NodeId,
        parent: NodeId,
        next: Option<NodeId>,
        at: Option<usize>,
    },
    Text {
        leaf: NodeId,
        start: u32,
        len: u32,
        at: Option<usize>,
    },
}

#[derive(Debug, Default)]
pub(crate) struct Journal {
    changes: Vec<Change>,
    recording: bool,
    edit: Option<TextChange>,
    /// The part of `edit` made since the last `take_step`.
    step: Option<TextChange>,
    /// The revision at the last `begin`.
    base_revision: u64,
}

impl Journal {
    /// Call before `text` is changed.
    fn record(&mut self, text: &str, offset: usize, removed: usize, inserted: usize) {
        for change in [&mut self.edit, &mut self.step] {
            TextChange::include(change, text, offset, removed, inserted);
        }
    }

    pub(super) fn is_recording(&self) -> bool {
        self.recording
    }

    /// How far the text is still as it was at `revision`, if that was the
    /// start of the running transaction and it has edited something.
    pub(super) fn unchanged_prefix(&self, revision: u64) -> Option<usize> {
        let edit = self.edit.as_ref()?;
        (self.recording && revision == self.base_revision).then_some(edit.start)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Mark {
    changes: usize,
    revision: u64,
}

/// The one byte range that covers every text edit of a transaction: `old`
/// stood where the current text now has `start..new_end`.
#[derive(Debug, PartialEq, Eq)]
pub struct TextChange {
    pub start: usize,
    pub new_end: usize,
    pub old: String,
}

impl TextChange {
    /// Widens `edit` so it also covers replacing `removed` bytes at `offset`
    /// of `text` by `inserted` bytes. Call before `text` is changed.
    fn include(
        edit: &mut Option<TextChange>,
        text: &str,
        offset: usize,
        removed: usize,
        inserted: usize,
    ) {
        let end = offset + removed;
        match edit {
            None => {
                *edit = Some(TextChange {
                    start: offset,
                    new_end: offset + inserted,
                    old: text[offset..end].to_string(),
                });
            }
            Some(change) => {
                if offset < change.start {
                    change.old.insert_str(0, &text[offset..change.start]);
                    change.start = offset;
                }
                if end > change.new_end {
                    change.old.push_str(&text[change.new_end..end]);
                    change.new_end = end;
                }
                change.new_end = change.new_end - removed + inserted;
            }
        }
    }
}

impl Tree {
    pub fn begin(&mut self) -> Mark {
        self.journal.recording = true;
        self.journal.edit = None;
        self.journal.step = None;
        self.journal.base_revision = self.revision;
        Mark {
            changes: self.journal.changes.len(),
            revision: self.revision,
        }
    }

    pub fn changes_since(&self, _mark: Mark) -> Option<&TextChange> {
        self.journal.edit.as_ref()
    }

    /// The text changed since `begin` or the last call, for a transaction
    /// that is judged edit by edit.
    pub fn take_step(&mut self) -> Option<TextChange> {
        self.journal.step.take()
    }

    pub fn commit(&mut self, mark: Mark) {
        self.journal.changes.truncate(mark.changes);
        self.journal.recording = !self.journal.changes.is_empty();
        self.journal.edit = None;
    }

    pub fn rollback(&mut self, mark: Mark) {
        self.journal.recording = false;
        while self.journal.changes.len() > mark.changes {
            match self.journal.changes.pop() {
                Some(Change::Inserted { node, at }) => {
                    self.detach(node, at);
                }
                Some(Change::Removed {
                    node,
                    parent,
                    next,
                    at,
                }) => {
                    self.attach(node, parent, next, at);
                }
                Some(Change::Text {
                    leaf,
                    start,
                    len,
                    at,
                }) => {
                    self.point_leaf(leaf, start, len, at);
                }
                None => break,
            }
        }
        self.journal.recording = mark.changes > 0;
        self.journal.edit = None;
        self.restore_revision(mark.revision);
    }

    pub fn new_node(&mut self, kind: SyntaxKind) -> NodeId {
        self.push_node(kind)
    }

    pub fn new_leaf(&mut self, kind: SyntaxKind, text: &str) -> NodeId {
        let node = self.push_node(kind);
        let start = self.buffer.len() as u32;
        self.buffer.push_str(text);
        let data = self.data_mut(node);
        data.text_start = start;
        data.len = text.len() as u32;
        node
    }

    /// A detached node holding `children`, which are moved into it.
    pub fn new_composite(&mut self, kind: SyntaxKind, children: &[NodeId]) -> NodeId {
        let node = self.new_node(kind);
        for &child in children {
            self.insert(node, child, None);
        }
        node
    }

    /// Inserts `child` under `parent` in front of `before`, or at the end. An
    /// already linked `child` is moved.
    pub fn insert(&mut self, parent: NodeId, child: NodeId, before: Option<NodeId>) {
        if before == Some(child) {
            return;
        }
        self.remove(child);
        let at = self.attach(child, parent, before, None);
        if self.journal.recording {
            self.journal
                .changes
                .push(Change::Inserted { node: child, at });
        }
    }

    /// Moves or adds `node` in front of `anchor`.
    pub fn insert_before(&mut self, anchor: NodeId, node: NodeId) {
        if let Some(parent) = self.parent(anchor) {
            self.insert(parent, node, Some(anchor));
        }
    }

    /// Moves or adds `node` behind `anchor`.
    pub fn insert_after(&mut self, anchor: NodeId, node: NodeId) {
        if let Some(parent) = self.parent(anchor) {
            let next = self.next_sibling(anchor);
            self.insert(parent, node, next);
        }
    }

    pub fn remove(&mut self, node: NodeId) {
        let Some(parent) = self.parent(node) else {
            return;
        };
        let next = self.next_sibling(node);
        let at = self.detach(node, None);
        if self.journal.recording {
            self.journal.changes.push(Change::Removed {
                node,
                parent,
                next,
                at,
            });
        }
    }

    pub fn replace(&mut self, old: NodeId, new: NodeId) {
        if let Some(parent) = self.parent(old)
            && old != new
        {
            self.insert(parent, new, Some(old));
            self.remove(old);
        }
    }

    pub fn replace_text(&mut self, leaf: NodeId, text: &str) {
        debug_assert!(self.is_leaf(leaf));
        if self.leaf_text(leaf) == text {
            return;
        }
        let data = &self.nodes[leaf.index()];
        let (old_start, old_len) = (data.text_start, data.len);
        let start = self.buffer.len() as u32;
        self.buffer.push_str(text);
        let at = self.point_leaf(leaf, start, text.len() as u32, None);
        if self.journal.recording {
            self.journal.changes.push(Change::Text {
                leaf,
                start: old_start,
                len: old_len,
                at,
            });
        }
    }

    /// `upsertWhitespaceBeforeMe` of ktlint.
    pub fn upsert_whitespace_before(&mut self, node: NodeId, text: &str) {
        if self.is_leaf(node) {
            if self.kind(node) == WHITE_SPACE {
                return self.replace_text(node, text);
            }
            let previous = self.prev_sibling(node).or_else(|| self.prev_leaf(node));
            if let Some(previous) = previous
                && self.kind(previous) == WHITE_SPACE
            {
                return self.replace_text(previous, text);
            }
        }
        let Some(parent) = self.parent(node) else {
            return;
        };
        match self.prev_sibling(node) {
            None => self.upsert_whitespace_before(parent, text),
            Some(prev) if !self.is_leaf(node) && self.is_leaf(prev) => {
                self.upsert_whitespace_after(prev, text)
            }
            Some(_) => {
                let space = self.new_leaf(WHITE_SPACE, text);
                self.insert(parent, space, Some(node));
            }
        }
    }

    /// `upsertWhitespaceAfterMe` of ktlint.
    pub fn upsert_whitespace_after(&mut self, node: NodeId, text: &str) {
        if self.is_leaf(node) {
            if self.kind(node) == WHITE_SPACE {
                return self.replace_text(node, text);
            }
            let next = self.next_sibling(node).or_else(|| self.next_leaf(node));
            if let Some(next) = next
                && self.kind(next) == WHITE_SPACE
            {
                return self.replace_text(next, text);
            }
        }
        let Some(parent) = self.parent(node) else {
            return;
        };
        match self.next_sibling(node) {
            None => self.upsert_whitespace_after(parent, text),
            Some(next) if !self.is_leaf(node) && self.is_leaf(next) => {
                self.upsert_whitespace_before(next, text)
            }
            Some(next) => {
                let space = self.new_leaf(WHITE_SPACE, text);
                self.insert(parent, space, Some(next));
            }
        }
    }

    fn collect_text(&self, node: NodeId) -> String {
        self.descendants(node)
            .filter(|&n| self.is_leaf(n))
            .map(|n| self.leaf_text(n))
            .collect()
    }

    fn resize_ancestors(&mut self, node: NodeId, removed: u32, added: u32) {
        let mut current = self.parent(node);
        while let Some(n) = current {
            let data = self.data_mut(n);
            data.len = data.len - removed + added;
            current = data.parent;
        }
    }

    /// `at` is the offset of `leaf` when the caller knows it. Returns it if
    /// the leaf is attached, as `detach` and `attach` do for their node.
    fn point_leaf(
        &mut self,
        leaf: NodeId,
        start: u32,
        len: u32,
        at: Option<usize>,
    ) -> Option<usize> {
        let old_len = self.text_len(leaf);
        let offset = self
            .is_attached(leaf)
            .then(|| at.unwrap_or_else(|| self.walk_offset(leaf)));
        if let Some(offset) = offset {
            if self.journal.recording {
                self.journal
                    .record(&self.text, offset, old_len, len as usize);
            }
            let new = &self.buffer[start as usize..(start + len) as usize];
            self.text.replace_range(offset..offset + old_len, new);
        }
        let data = self.data_mut(leaf);
        data.text_start = start;
        data.len = len;
        self.resize_ancestors(leaf, old_len as u32, len);
        self.revision += 1;
        offset
    }

    fn detach(&mut self, node: NodeId, at: Option<usize>) -> Option<usize> {
        let parent = self.parent(node)?;
        let len = self.text_len(node);
        let offset = self
            .is_attached(node)
            .then(|| at.unwrap_or_else(|| self.walk_offset(node)));
        if let Some(offset) = offset {
            if self.journal.recording {
                self.journal.record(&self.text, offset, len, 0);
            }
            self.text.replace_range(offset..offset + len, "");
        }
        self.resize_ancestors(node, len as u32, 0);
        let (prev, next) = (self.prev_sibling(node), self.next_sibling(node));
        match prev {
            Some(prev) => self.data_mut(prev).next = next,
            None => self.data_mut(parent).first = next,
        }
        match next {
            Some(next) => self.data_mut(next).prev = prev,
            None => self.data_mut(parent).last = prev,
        }
        let data = self.data_mut(node);
        data.parent = None;
        data.prev = None;
        data.next = None;
        self.revision += 1;
        offset
    }

    fn attach(
        &mut self,
        node: NodeId,
        parent: NodeId,
        before: Option<NodeId>,
        at: Option<usize>,
    ) -> Option<usize> {
        let prev = match before {
            Some(before) => self.prev_sibling(before),
            None => self.last_child(parent),
        };
        let data = self.data_mut(node);
        data.parent = Some(parent);
        data.prev = prev;
        data.next = before;
        match prev {
            Some(prev) => self.data_mut(prev).next = Some(node),
            None => self.data_mut(parent).first = Some(node),
        }
        match before {
            Some(before) => self.data_mut(before).prev = Some(node),
            None => self.data_mut(parent).last = Some(node),
        }
        let len = self.text_len(node);
        self.resize_ancestors(node, 0, len as u32);
        let summary = *self.summary(node);
        let mut current = Some(parent);
        while let Some(n) = current {
            let data = self.data_mut(n);
            data.summary = data.summary.union(summary);
            current = data.parent;
        }
        let offset = self
            .is_attached(node)
            .then(|| at.unwrap_or_else(|| self.walk_offset(node)));
        if let Some(offset) = offset {
            if self.journal.recording {
                self.journal.record(&self.text, offset, 0, len);
            }
            let text = self.collect_text(node);
            self.text.insert_str(offset, &text);
        }
        self.revision += 1;
        offset
    }
}

#[cfg(test)]
mod tests {
    use super::super::SyntaxKind::*;
    use super::super::TreeBuilder;
    use super::*;

    fn sample() -> Tree {
        let mut builder = TreeBuilder::new("a=b;c".to_string(), FILE);
        builder.start(BINARY_EXPRESSION);
        builder.token(IDENTIFIER, 1);
        builder.token(EQ, 1);
        builder.token(IDENTIFIER, 1);
        builder.finish();
        builder.token(SEMICOLON, 1);
        builder.token(IDENTIFIER, 1);
        builder.build()
    }

    fn shape(tree: &Tree) -> Vec<(NodeId, usize)> {
        tree.descendants(tree.root())
            .map(|n| (n, tree.text_len(n)))
            .collect()
    }

    fn leaf(tree: &Tree, index: usize) -> NodeId {
        tree.descendants(tree.root())
            .filter(|&n| tree.is_leaf(n))
            .nth(index)
            .unwrap()
    }

    #[test]
    fn rollback_restores_text_and_structure_after_nested_edits() {
        let mut tree = sample();
        let before = shape(&tree);
        let binary = tree.first_child(tree.root()).unwrap();
        let (a, eq, semicolon) = (leaf(&tree, 0), leaf(&tree, 1), leaf(&tree, 3));
        let mark = tree.begin();
        tree.upsert_whitespace_before(eq, " ");
        tree.replace_text(a, "xyz");
        tree.remove(semicolon);
        tree.remove(binary);
        tree.insert(tree.root(), binary, None);
        assert_eq!(tree.source(), "cxyz =b");
        tree.rollback(mark);
        assert_eq!(tree.source(), "a=b;c");
        assert_eq!(shape(&tree), before);
    }

    #[test]
    fn changes_are_reported_as_one_covering_range() {
        let mut tree = sample();
        let (b, c) = (leaf(&tree, 2), leaf(&tree, 4));
        let mark = tree.begin();
        tree.replace_text(c, "dd");
        tree.replace_text(b, "");
        assert_eq!(tree.source(), "a=;dd");
        assert_eq!(
            tree.changes_since(mark),
            Some(&TextChange {
                start: 2,
                new_end: 5,
                old: "b;c".to_string(),
            })
        );
    }

    #[test]
    fn offsets_stay_right_while_a_transaction_moves_nodes() {
        let mut tree = sample();
        let binary = tree.first_child(tree.root()).unwrap();
        let nodes: Vec<NodeId> = tree.descendants(tree.root()).collect();
        let (a, c) = (leaf(&tree, 0), leaf(&tree, 4));
        let check = |tree: &Tree| {
            for &node in nodes.iter().filter(|&&node| tree.is_attached(node)) {
                let mut leaves = tree.descendants(tree.root()).take_while(|&n| n != node);
                let expected: usize = leaves
                    .by_ref()
                    .filter(|&n| tree.is_leaf(n))
                    .map(|n| tree.text_len(n))
                    .sum();
                assert_eq!(tree.start_offset(node), expected, "{}", tree.source());
            }
        };
        check(&tree);
        let mark = tree.begin();
        tree.replace_text(c, "dddd");
        check(&tree);
        tree.insert(tree.root(), binary, None);
        check(&tree);
        tree.replace_text(a, "");
        check(&tree);
        tree.insert(tree.root(), binary, Some(c));
        check(&tree);
        tree.rollback(mark);
        check(&tree);
        assert_eq!(tree.source(), "a=b;c");
    }

    #[test]
    fn whitespace_upsert_adds_then_replaces() {
        let mut tree = sample();
        let eq = leaf(&tree, 1);
        tree.upsert_whitespace_after(eq, " ");
        tree.upsert_whitespace_after(eq, "\n");
        assert_eq!(tree.source(), "a=\nb;c");
    }
}
