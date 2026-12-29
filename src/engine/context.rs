use super::locked_lines::LockedLines;
use super::violation::Violation;
use crate::editorconfig::{Config, OFF};
use crate::syntax::{KindSet, NodeId, Tree, utf16_len};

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

    /// Reports a violation at `offset` and applies `edit` as one transaction.
    pub fn fix(
        &mut self,
        offset: usize,
        message: impl Into<String>,
        edit: impl FnOnce(&mut Tree),
    ) -> Outcome {
        let newlines = self.tree.newlines();
        let (line, column) = self.position(&newlines, offset);
        // Lets the edit find its own offsets without walking the tree.
        self.tree.start_offset(self.tree.root());
        let mark = self.tree.begin();
        edit(self.tree);
        let allowed = match (&mut self.locked, self.tree.changes_since(mark)) {
            (Some(locked), Some(change)) => {
                locked.try_apply(self.tree.source(), change, &newlines, !self.check_only)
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

    fn position(&self, newlines: &[usize], offset: usize) -> (usize, usize) {
        let source = self.tree.source();
        let mut offset = offset.min(source.len());
        while !source.is_char_boundary(offset) {
            offset -= 1;
        }
        let line = newlines.partition_point(|&newline| newline < offset);
        let line_start = line.checked_sub(1).map_or(0, |last| newlines[last] + 1);
        (line + 1, utf16_len(&source[line_start..offset]) + 1)
    }
}

#[cfg(test)]
mod tests {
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
