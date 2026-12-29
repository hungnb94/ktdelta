use std::rc::Rc;

use super::locked_lines::LockedLines;
use super::violation::Violation;
use crate::editorconfig::{Config, OFF};
use crate::syntax::SyntaxKind::EOL_COMMENT;
use crate::syntax::{KindSet, Mark, NodeId, TextChange, Tree, utf16_len};

/// A formatting rule. A new instance is created for each traversal, and nodes
/// are visited depth first.
pub trait Rule {
    fn interests(&self) -> KindSet {
        KindSet::ALL
    }

    fn before_first_node(&mut self, _cx: &mut RuleContext<'_>) {}

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>);

    fn after_children(&mut self, _node: NodeId, _cx: &mut RuleContext<'_>) {}

    fn after_last_node(&mut self, _cx: &mut RuleContext<'_>) {}
}

#[derive(Clone, Copy, Debug)]
pub struct RunAfter {
    pub rule: &'static str,
    /// The dependent rule runs only if `rule` is enabled.
    pub only_when_enabled: bool,
}

impl RunAfter {
    pub const fn regardless(rule: &'static str) -> RunAfter {
        RunAfter {
            rule,
            only_when_enabled: false,
        }
    }

    pub const fn only_when_enabled(rule: &'static str) -> RunAfter {
        RunAfter {
            rule,
            only_when_enabled: true,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RuleMeta {
    /// The id without its rule set, such as `indent`.
    pub id: &'static str,
    /// Belongs to the engine instead of the standard rule set.
    pub internal: bool,
    pub official_code_style_only: bool,
    pub experimental: bool,
    pub only_when_enabled_explicitly: bool,
    pub run_as_late_as_possible: bool,
    pub ignores_suppressions: bool,
    pub run_after: &'static [RunAfter],
}

impl RuleMeta {
    pub const fn new(id: &'static str) -> RuleMeta {
        RuleMeta {
            id,
            internal: false,
            official_code_style_only: false,
            experimental: false,
            only_when_enabled_explicitly: false,
            run_as_late_as_possible: false,
            ignores_suppressions: false,
            run_after: &[],
        }
    }

    pub const fn internal(mut self) -> RuleMeta {
        self.internal = true;
        self
    }

    pub const fn official_code_style_only(mut self) -> RuleMeta {
        self.official_code_style_only = true;
        self
    }

    pub const fn experimental(mut self) -> RuleMeta {
        self.experimental = true;
        self
    }

    pub const fn only_when_enabled_explicitly(mut self) -> RuleMeta {
        self.only_when_enabled_explicitly = true;
        self
    }

    pub const fn run_as_late_as_possible(mut self) -> RuleMeta {
        self.run_as_late_as_possible = true;
        self
    }

    pub const fn ignores_suppressions(mut self) -> RuleMeta {
        self.ignores_suppressions = true;
        self
    }

    pub const fn run_after(mut self, rules: &'static [RunAfter]) -> RuleMeta {
        self.run_after = rules;
        self
    }
}

#[derive(Clone, Copy)]
pub struct RuleEntry {
    pub meta: RuleMeta,
    pub create: fn() -> Box<dyn Rule>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "a rule must not update its state for a skipped fix"]
pub enum Outcome {
    Fixed,
    /// The tree is unchanged: the fix touches a locked line, or only checks run.
    Skipped,
}

/// The fixes of one `fix_together`, which share a transaction.
struct Group {
    mark: Mark,
    /// Renumbered edit by edit; replaces the real locks if all edits pass.
    locked: Option<LockedLines>,
    /// The source and its line feeds from before the first edit.
    original: Option<(String, Rc<[usize]>)>,
    /// Per edit, where it starts and its length before and after.
    edits: Vec<(usize, usize, usize)>,
    violations_before: usize,
    refused: bool,
}

impl Group {
    /// Where `offset` of the current text was before the edits.
    fn original_offset(&self, offset: usize) -> usize {
        self.edits
            .iter()
            .rev()
            .fold(offset, |offset, &(start, old, new)| {
                if offset >= start + new {
                    offset - new + old
                } else {
                    offset.min(start + old)
                }
            })
    }
}

/// Whether a line comment at or next to `change` is followed by code.
fn comments_out_code(tree: &Tree, change: &TextChange) -> bool {
    let from = change.start.saturating_sub(1);
    let source = tree.source();
    let line_start = source.as_bytes()[..from.min(source.len())]
        .iter()
        .rposition(|&byte| byte == b'\n')
        .map_or(0, |newline| newline + 1);
    let line_end = source.as_bytes()[change.new_end..]
        .iter()
        .position(|&byte| byte == b'\n')
        .map_or(source.len(), |newline| change.new_end + newline);
    // Spares the walk down the tree, which a large file feels on every fix.
    if !source.as_bytes()[line_start..line_end]
        .windows(2)
        .any(|pair| pair == b"//")
    {
        return false;
    }
    let mut leaf = tree.root();
    let mut start = 0;
    while let Some(child) = tree.children(leaf).find(|&child| {
        let holds = start + tree.text_len(child) > from;
        if !holds {
            start += tree.text_len(child);
        }
        holds
    }) {
        leaf = child;
    }
    let mut current = Some(leaf);
    while let Some(leaf) = current.filter(|_| start <= change.new_end) {
        current = tree.next_leaf(leaf);
        if tree.kind(leaf) == EOL_COMMENT
            && current.is_some_and(|next| !tree.text(next).starts_with('\n'))
        {
            return true;
        }
        start += tree.text_len(leaf);
    }
    false
}

/// Whether unchanged lines allow `change`, which `tree` already holds.
fn allows(
    locked: &mut LockedLines,
    tree: &Tree,
    change: &TextChange,
    old_newlines: &[usize],
    keep: bool,
) -> bool {
    // ktlint can move code behind a line comment; only whole files take that.
    !comments_out_code(tree, change) && locked.try_apply(tree.source(), change, old_newlines, keep)
}

fn position(source: &str, newlines: &[usize], offset: usize) -> (usize, usize) {
    let mut offset = offset.min(source.len());
    while !source.is_char_boundary(offset) {
        offset -= 1;
    }
    let line = newlines.partition_point(|&newline| newline < offset);
    let line_start = line.checked_sub(1).map_or(0, |last| newlines[last] + 1);
    (line + 1, utf16_len(&source[line_start..offset]) + 1)
}

pub struct RuleContext<'a> {
    pub(super) tree: &'a mut Tree,
    pub(super) config: &'a Config,
    pub(super) rule: &'static str,
    pub(super) check_only: bool,
    pub(super) locked: Option<&'a mut LockedLines>,
    pub(super) violations: &'a mut Vec<Violation>,
    pub(super) max_line_length_enabled: bool,
    pub(super) fixed: bool,
    pub(super) stopped: bool,
    group: Option<Group>,
}

impl<'a> RuleContext<'a> {
    pub fn new(
        tree: &'a mut Tree,
        config: &'a Config,
        rule: &'static str,
        violations: &'a mut Vec<Violation>,
    ) -> RuleContext<'a> {
        RuleContext {
            tree,
            config,
            rule,
            check_only: false,
            locked: None,
            violations,
            max_line_length_enabled: true,
            fixed: false,
            stopped: false,
            group: None,
        }
    }

    pub fn check_only(mut self) -> RuleContext<'a> {
        self.check_only = true;
        self
    }

    pub fn locking(mut self, locked: &'a mut LockedLines) -> RuleContext<'a> {
        self.locked = Some(locked);
        self
    }

    pub fn tree(&self) -> &Tree {
        self.tree
    }

    pub fn config(&self) -> &Config {
        self.config
    }

    /// `max_line_length`, or `OFF` when the `max-line-length` rule is disabled.
    pub fn max_line_length(&self) -> usize {
        if self.max_line_length_enabled {
            self.config.max_line_length
        } else {
            OFF
        }
    }

    pub fn stop_traversal(&mut self) {
        self.stopped = true;
    }

    /// Makes the calls of `fix` in `fixes` one transaction, for edits that are
    /// only right together. A rule must not keep state from inside `fixes`:
    /// every `fix` there answers `Fixed` although all may be rolled back.
    pub fn fix_together(&mut self, fixes: impl FnOnce(&mut RuleContext<'a>)) {
        if self.locked.is_none() && !self.check_only {
            return fixes(self);
        }
        debug_assert!(self.group.is_none());
        self.tree.start_offset(self.tree.root());
        self.group = Some(Group {
            mark: self.tree.begin(),
            locked: self.locked.as_deref().cloned(),
            original: None,
            edits: Vec::new(),
            violations_before: self.violations.len(),
            refused: false,
        });
        fixes(self);
        let Some(group) = self.group.take() else {
            return;
        };
        if group.refused {
            self.violations.truncate(group.violations_before);
        }
        if group.refused || self.check_only {
            self.tree.rollback(group.mark);
            return;
        }
        if let (Some(locked), Some(renumbered)) = (&mut self.locked, group.locked) {
            **locked = renumbered;
        }
        self.fixed |= !group.edits.is_empty();
        self.tree.commit(group.mark);
    }

    /// Reports a violation at `offset` and applies `edit` as one transaction.
    pub fn fix(
        &mut self,
        offset: usize,
        message: impl Into<String>,
        edit: impl FnOnce(&mut Tree),
    ) -> Outcome {
        if self.group.is_some() {
            return self.fix_in_group(offset, message.into(), edit);
        }
        let newlines = self.tree.newlines();
        let (line, column) = position(self.tree.source(), &newlines, offset);
        // Lets the edit find its own offsets without walking the tree.
        self.tree.start_offset(self.tree.root());
        let mark = self.tree.begin();
        edit(self.tree);
        let allowed = match (&mut self.locked, self.tree.changes_since(mark)) {
            (Some(locked), Some(change)) => {
                allows(locked, self.tree, change, &newlines, !self.check_only)
            }
            _ => true,
        };
        if allowed {
            self.violations.push(Violation {
                line,
                column,
                rule: self.rule,
                message: message.into(),
            });
        }
        if allowed && !self.check_only {
            self.tree.commit(mark);
            self.fixed = true;
            Outcome::Fixed
        } else {
            self.tree.rollback(mark);
            Outcome::Skipped
        }
    }

    fn fix_in_group(
        &mut self,
        offset: usize,
        message: String,
        edit: impl FnOnce(&mut Tree),
    ) -> Outcome {
        let Some(group) = &mut self.group else {
            return Outcome::Skipped;
        };
        let at = group.original_offset(offset);
        let newlines = self.tree.newlines();
        let (source, lines) = group
            .original
            .get_or_insert_with(|| (self.tree.source().to_string(), Rc::clone(&newlines)));
        let (line, column) = position(source, lines, at);
        edit(self.tree);
        if let Some(change) = self.tree.take_step() {
            if let Some(locked) = &mut group.locked {
                group.refused =
                    group.refused || !allows(locked, self.tree, &change, &newlines, true);
            }
            let new = change.new_end - change.start;
            group.edits.push((change.start, change.old.len(), new));
        }
        self.violations.push(Violation {
            line,
            column,
            rule: self.rule,
            message,
        });
        Outcome::Fixed
    }
}

#[cfg(test)]
mod tests {
    use std::ops::RangeInclusive;

    use super::*;
    use crate::syntax::SyntaxKind::*;
    use crate::syntax::TreeBuilder;

    fn tree() -> Tree {
        let mut builder = TreeBuilder::new("a\nb c".to_string(), FILE);
        builder.token(IDENTIFIER, 1);
        builder.token(WHITE_SPACE, 1);
        builder.token(IDENTIFIER, 1);
        builder.token(WHITE_SPACE, 1);
        builder.token(IDENTIFIER, 1);
        builder.build()
    }

    fn widen(tree: &mut Tree) {
        let space = tree.children(tree.root()).nth(3).unwrap();
        tree.replace_text(space, "  ");
    }

    #[test]
    fn a_fix_is_applied_and_reported() {
        let (mut tree, config, mut found) = (tree(), Config::default(), Vec::new());
        let mut cx = RuleContext::new(&mut tree, &config, "test", &mut found);
        assert_eq!(cx.fix(3, "wide", widen), Outcome::Fixed);
        assert_eq!(tree.source(), "a\nb  c");
        assert_eq!((found[0].line, found[0].column), (2, 2));
    }

    #[test]
    fn checking_rolls_back_but_still_reports() {
        let (mut tree, config, mut found) = (tree(), Config::default(), Vec::new());
        let mut cx = RuleContext::new(&mut tree, &config, "test", &mut found).check_only();
        assert_eq!(cx.fix(3, "wide", widen), Outcome::Skipped);
        assert_eq!(tree.source(), "a\nb c");
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn a_group_with_one_refused_fix_changes_nothing() {
        let (mut tree, config, mut found) = (tree(), Config::default(), Vec::new());
        let mut locked = LockedLines::new(tree.source(), &[RangeInclusive::new(2, 2)]);
        let first = tree.children(tree.root()).next().unwrap();
        let mut cx = RuleContext::new(&mut tree, &config, "test", &mut found).locking(&mut locked);
        cx.fix_together(|cx| {
            let _ = cx.fix(3, "wide", widen);
            let _ = cx.fix(0, "locked", |tree| tree.replace_text(first, "x"));
        });
        assert_eq!(tree.source(), "a\nb c");
        assert!(found.is_empty());
    }

    #[test]
    fn a_group_reports_positions_from_before_its_edits() {
        let (mut tree, config, mut found) = (tree(), Config::default(), Vec::new());
        let first = tree.children(tree.root()).next().unwrap();
        let mut cx = RuleContext::new(&mut tree, &config, "test", &mut found).check_only();
        cx.fix_together(|cx| {
            let _ = cx.fix(0, "split", |tree| tree.replace_text(first, "a\na"));
            let _ = cx.fix(5, "wide", widen);
        });
        assert_eq!(tree.source(), "a\nb c");
        assert_eq!((found[1].line, found[1].column), (2, 2));
    }

    #[test]
    fn a_skipped_fix_keeps_the_revision_and_no_offsets_of_the_edit() {
        let (mut tree, config, mut found) = (tree(), Config::default(), Vec::new());
        let revision = tree.revision();
        let last = tree.children(tree.root()).nth(4).unwrap();
        let mut cx = RuleContext::new(&mut tree, &config, "test", &mut found).check_only();
        let outcome = cx.fix(3, "wide", |tree| {
            widen(tree);
            assert_eq!(tree.start_offset(last), 5);
        });
        assert_eq!(outcome, Outcome::Skipped);
        assert_eq!(tree.revision(), revision);
        let first = tree.children(tree.root()).next().unwrap();
        tree.replace_text(first, "aaa");
        assert_eq!(tree.start_offset(last), 6);
    }
}
