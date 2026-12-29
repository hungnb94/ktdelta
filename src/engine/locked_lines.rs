use std::ops::RangeInclusive;

use crate::syntax::TextChange;

/// Every line owns its terminator, so joining lines or ending an unterminated
/// one changes it.
#[derive(Clone, Debug)]
pub struct LockedLines {
    /// Per current line, the index of the original line it must stay equal to.
    origins: Vec<Option<u32>>,
    initial: Vec<u32>,
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split_inclusive('\n')
}

impl LockedLines {
    /// Locks every line of `source` outside the 1-based `changed` ranges.
    pub fn new(source: &str, changed: &[RangeInclusive<usize>]) -> LockedLines {
        let origins: Vec<Option<u32>> = (0..lines(source).count())
            .map(|index| {
                let unchanged = !changed.iter().any(|range| range.contains(&(index + 1)));
                unchanged.then_some(index as u32)
            })
            .collect();
        LockedLines {
            initial: origins.iter().flatten().copied().collect(),
            origins,
        }
    }

    pub fn origins(&self) -> &[Option<u32>] {
        &self.origins
    }

    /// Whether `change`, already applied to give `text`, keeps every locked
    /// line present, in order and with no line added between adjacent ones.
    /// The lines are renumbered only if it does and `keep` is set.
    /// `old_newlines` are the line feed offsets from before the change.
    pub fn try_apply(
        &mut self,
        text: &str,
        change: &TextChange,
        old_newlines: &[usize],
        keep: bool,
    ) -> bool {
        let line_start = |at: usize| text[..at].rfind('\n').map_or(0, |newline| newline + 1);
        let line_end = |at: usize| {
            text[at..]
                .find('\n')
                .map_or(text.len(), |newline| at + newline + 1)
        };
        // One untouched line on each side shows insertions next to the change.
        let mut from = line_start(change.start);
        if from > 0 {
            from = line_start(from - 1);
        }
        let to = line_end(line_end(change.new_end));

        let old_text = [
            &text[from..change.start],
            &change.old,
            &text[change.new_end..to],
        ]
        .concat();
        let old: Vec<&str> = lines(&old_text).collect();
        let new: Vec<&str> = lines(&text[from..to]).collect();
        // Nothing before `from` changed, so the old offsets still count there.
        let first = old_newlines.partition_point(|&newline| newline < from);
        let end = (first + old.len()).min(self.origins.len());
        let flags = &self.origins[first.min(end)..end];
        let at_start = first == 0;
        let at_end = to == text.len();

        let mut matched = vec![None; new.len()];
        let mut next_free = 0;
        let mut index = 0;
        while index < flags.len() {
            if flags[index].is_none() {
                index += 1;
                continue;
            }
            let length = flags[index..].iter().take_while(|f| f.is_some()).count();
            let block = &old[index..index + length];
            let Some(last_position) = new.len().checked_sub(length) else {
                return false;
            };
            let fits = |at: &usize| new[*at..*at + length] == *block;
            // The context lines are untouched, so they cannot move.
            let position = if index == 0 && !at_start {
                Some(0).filter(fits)
            } else if index + length == old.len() && !at_end {
                Some(last_position).filter(|at| *at >= next_free && fits(at))
            } else {
                (next_free..=last_position).find(fits)
            };
            let Some(position) = position else {
                return false;
            };
            matched[position..position + length].copy_from_slice(&flags[index..index + length]);
            next_free = position + length;
            index += length;
        }
        if keep {
            self.origins.splice(first.min(end)..end, matched);
        }
        true
    }

    /// The final pass: every line locked at the start must be in `text`, in
    /// order and equal to its line in `source`.
    pub fn verify(&self, source: &str, text: &str) -> bool {
        let original: Vec<&str> = lines(source).collect();
        let mut expected = self.initial.iter();
        let mut current = lines(text);
        for origin in &self.origins {
            let line = current.next();
            if let Some(origin) = *origin
                && (expected.next() != Some(&origin)
                    || original.get(origin as usize).copied() != line)
            {
                return false;
            }
        }
        expected.next().is_none() && current.next().is_none()
    }
}

#[cfg(test)]
mod tests {
    use crate::editorconfig::Config;
    use crate::engine::{Outcome, RuleContext};
    use crate::syntax::SyntaxKind::*;
    use crate::syntax::{NodeId, Tree, TreeBuilder};

    use super::*;

    /// One leaf per word and per whitespace run.
    fn tree(source: &str) -> Tree {
        let mut builder = TreeBuilder::new(source.to_string(), FILE);
        let mut rest = source;
        while let Some(first) = rest.chars().next() {
            let space = first.is_whitespace();
            let len = rest
                .find(|c: char| c.is_whitespace() != space)
                .unwrap_or(rest.len());
            builder.token(if space { WHITE_SPACE } else { IDENTIFIER }, len);
            rest = &rest[len..];
        }
        builder.build()
    }

    fn leaf(tree: &Tree, index: usize) -> NodeId {
        tree.children(tree.root()).nth(index).unwrap()
    }

    fn fix(
        source: &str,
        changed: &[RangeInclusive<usize>],
        edit: impl FnOnce(&mut Tree),
    ) -> String {
        let (mut tree, config, mut found) = (tree(source), Config::default(), Vec::new());
        let mut locked = LockedLines::new(source, changed);
        let mut cx = RuleContext::new(&mut tree, &config, "test", &mut found).locking(&mut locked);
        let outcome = cx.fix(0, "edit", edit);
        assert_eq!(outcome == Outcome::Fixed, tree.source() != source);
        assert!(locked.verify(source, tree.source()));
        tree.source().to_string()
    }

    fn set(index: usize, text: &'static str) -> impl FnOnce(&mut Tree) {
        move |tree| {
            let node = leaf(tree, index);
            tree.replace_text(node, text);
        }
    }

    #[test]
    fn edits_inside_a_changed_line_apply() {
        assert_eq!(
            fix("a\nb c\nd\n", &[RangeInclusive::new(2, 2)], set(3, "  ")),
            "a\nb  c\nd\n"
        );
    }

    #[test]
    fn splitting_a_changed_line_applies_and_a_locked_one_does_not() {
        assert_eq!(
            fix("a\nb c\nd\n", &[RangeInclusive::new(2, 2)], set(3, "\n")),
            "a\nb\nc\nd\n"
        );
        assert_eq!(
            fix("a\nb c\nd\n", &[RangeInclusive::new(1, 1)], set(3, "\n")),
            "a\nb c\nd\n"
        );
    }

    #[test]
    fn joining_with_a_locked_line_is_skipped() {
        assert_eq!(
            fix("a\nb\n", &[RangeInclusive::new(1, 1)], set(1, " ")),
            "a\nb\n"
        );
        assert_eq!(
            fix("a\nb\n", &[RangeInclusive::new(2, 2)], set(1, " ")),
            "a\nb\n"
        );
        assert_eq!(
            fix("a\nb\n", &[RangeInclusive::new(1, 2)], set(1, " ")),
            "a b\n"
        );
    }

    #[test]
    fn blank_lines_next_to_locked_lines() {
        assert_eq!(
            fix("a\n\n\nb\n", &[RangeInclusive::new(2, 2)], set(1, "\n\n")),
            "a\n\nb\n"
        );
        assert_eq!(fix("a\n\nb\n", &[], set(1, "\n")), "a\n\nb\n");
        assert_eq!(
            fix("a\n\nb\n", &[RangeInclusive::new(2, 2)], set(1, "\n")),
            "a\nb\n"
        );
    }

    #[test]
    fn a_line_cannot_be_added_between_locked_lines() {
        assert_eq!(
            fix("a\nb\nc\n", &[RangeInclusive::new(3, 3)], set(1, "\n\n")),
            "a\nb\nc\n"
        );
        assert_eq!(
            fix("a\nb\nc\n", &[RangeInclusive::new(1, 1)], set(3, "\n\n")),
            "a\nb\nc\n"
        );
    }

    #[test]
    fn a_locked_last_line_keeps_its_missing_newline() {
        let add_newline = |tree: &mut Tree| {
            let newline = tree.new_leaf(WHITE_SPACE, "\n");
            tree.insert(tree.root(), newline, None);
        };
        assert_eq!(
            fix("a\nb", &[RangeInclusive::new(1, 1)], add_newline),
            "a\nb"
        );
        assert_eq!(
            fix("a\nb", &[RangeInclusive::new(2, 2)], add_newline),
            "a\nb\n"
        );
    }

    #[test]
    fn the_final_pass_detects_a_changed_locked_line() {
        let locked = LockedLines::new("a\nb\n", &[RangeInclusive::new(1, 1)]);
        assert!(locked.verify("a\nb\n", "x\nb\n"));
        assert!(!locked.verify("a\nb\n", "a\nx\n"));
        assert!(!locked.verify("a\nb\n", "a\n"));
    }
}
