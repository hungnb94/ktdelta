//! Parses a file and runs the enabled rules over it, as ktlint's
//! `CodeFormatter` and `RuleExecutionContext` do.

use std::fmt;
use std::ops::RangeInclusive;

use super::context::{RuleContext, RuleEntry, RuleMeta};
use super::enablement::max_line_length_enabled;
use super::line_endings;
use super::locked_lines::LockedLines;
use super::order::run_order;
use super::suppression::Suppressions;
use super::violation::Violation;
use crate::editorconfig::Config;
use crate::parser::{SyntaxError, parse};
use crate::rules::registry;
use crate::syntax::{NodeId, Tree};

const MAX_FORMAT_RUNS: usize = 3;

#[derive(Debug, PartialEq, Eq)]
pub enum FormatError {
    Syntax(SyntaxError),
    /// The formatted text lost a locked line; the file must be left as it is.
    LockedLinesChanged,
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FormatError::Syntax(error) => error.fmt(f),
            FormatError::LockedLinesChanged => {
                f.write_str("internal error: an unchanged line would have been modified")
            }
        }
    }
}

impl std::error::Error for FormatError {}

impl From<SyntaxError> for FormatError {
    fn from(error: SyntaxError) -> FormatError {
        FormatError::Syntax(error)
    }
}

#[derive(Debug)]
pub struct FormatResult {
    /// Byte-identical to the input when nothing was fixed.
    pub output: String,
    pub violations: Vec<Violation>,
}

/// Formats a whole file.
pub fn format_all(source: &str, config: &Config) -> Result<FormatResult, FormatError> {
    run_format(registry(), source, config, None)
}

/// Formats only the 1-based `changed` line ranges.
pub fn format_changed(
    source: &str,
    config: &Config,
    changed: &[RangeInclusive<usize>],
) -> Result<FormatResult, FormatError> {
    run_format(registry(), source, config, Some(changed))
}

/// The violations `format_all` would fix, sorted by position.
pub fn check_all(source: &str, config: &Config) -> Result<Vec<Violation>, FormatError> {
    run_check(registry(), source, config, None)
}

/// The violations `format_changed` would fix, sorted by position.
pub fn check_changed(
    source: &str,
    config: &Config,
    changed: &[RangeInclusive<usize>],
) -> Result<Vec<Violation>, FormatError> {
    run_check(registry(), source, config, Some(changed))
}

/// The changed line ranges of a file, asked for once it has been parsed.
pub type ChangedLines<'c, E> = Box<dyn FnOnce() -> Result<Vec<RangeInclusive<usize>>, E> + 'c>;

fn given<'c, E>(changed: &'c [RangeInclusive<usize>]) -> ChangedLines<'c, E> {
    Box::new(move || Ok(changed.to_vec()))
}

/// `format_all` or `format_changed` with the given rules.
pub fn run_format(
    rules: &[RuleEntry],
    source: &str,
    config: &Config,
    changed: Option<&[RangeInclusive<usize>]>,
) -> Result<FormatResult, FormatError> {
    format_source(rules, source, config, changed.map(given))
}

/// `format_changed`, so that the ranges can be computed while the file is
/// parsed. A file without changed lines is returned as it is.
pub fn format_changed_when_parsed<E: From<FormatError>>(
    source: &str,
    config: &Config,
    changed: ChangedLines<'_, E>,
) -> Result<FormatResult, E> {
    format_source(registry(), source, config, Some(changed))
}

/// `check_changed`, so that the ranges can be computed while the file is
/// parsed.
pub fn check_changed_when_parsed<E: From<FormatError>>(
    source: &str,
    config: &Config,
    changed: ChangedLines<'_, E>,
) -> Result<Vec<Violation>, E> {
    check_source(registry(), source, config, Some(changed))
}

fn format_source<E: From<FormatError>>(
    rules: &[RuleEntry],
    source: &str,
    config: &Config,
    changed: Option<ChangedLines<'_, E>>,
) -> Result<FormatResult, E> {
    let (bom, content) = line_endings::split_bom(source);
    let normalized = match changed {
        Some(_) => line_endings::normalize_changed(content),
        None => line_endings::normalize_all(content),
    };
    let mut run = Run::new(config, &normalized, false).map_err(FormatError::from)?;
    if let Some(changed) = changed {
        let ranges = changed()?;
        if ranges.is_empty() {
            return Ok(FormatResult {
                output: source.to_string(),
                violations: Vec::new(),
            });
        }
        run.locked = Some(LockedLines::new(&normalized, &ranges));
    }
    let order = run.order(rules);
    let mut previous = normalized.clone();
    for _ in 0..MAX_FORMAT_RUNS {
        let mut fixed = false;
        for &index in &order {
            fixed |= run.rule(&rules[index]);
        }
        if !fixed || run.tree.source() == previous {
            break;
        }
        previous = run.tree.source().to_string();
    }

    let formatted = run.tree.source();
    if let Some(locked) = &run.locked
        && !locked.verify(&normalized, formatted)
    {
        return Err(FormatError::LockedLinesChanged.into());
    }
    let output = if formatted == normalized {
        source.to_string()
    } else {
        let terminated = match &run.locked {
            Some(locked) => line_endings::terminate_changed(formatted, content, locked.origins()),
            None => line_endings::terminate_all(formatted, content, config.end_of_line),
        };
        line_endings::with_bom(bom, terminated)
    };
    Ok(FormatResult {
        output,
        violations: run.violations,
    })
}

/// `check_all` or `check_changed` with the given rules.
pub fn run_check(
    rules: &[RuleEntry],
    source: &str,
    config: &Config,
    changed: Option<&[RangeInclusive<usize>]>,
) -> Result<Vec<Violation>, FormatError> {
    check_source(rules, source, config, changed.map(given))
}

fn check_source<E: From<FormatError>>(
    rules: &[RuleEntry],
    source: &str,
    config: &Config,
    changed: Option<ChangedLines<'_, E>>,
) -> Result<Vec<Violation>, E> {
    let (_, content) = line_endings::split_bom(source);
    let normalized = match changed {
        Some(_) => line_endings::normalize_changed(content),
        None => line_endings::normalize_all(content),
    };
    let mut run = Run::new(config, &normalized, true).map_err(FormatError::from)?;
    if let Some(changed) = changed {
        let ranges = changed()?;
        if ranges.is_empty() {
            return Ok(Vec::new());
        }
        run.locked = Some(LockedLines::new(&normalized, &ranges));
    }
    for index in run.order(rules) {
        run.rule(&rules[index]);
    }
    run.violations.sort_by_key(|v| (v.line, v.column));
    Ok(run.violations)
}

enum Visit {
    Enter(NodeId),
    Exit(NodeId),
}

/// The state shared by the rules run over one file.
struct Run<'a> {
    tree: Tree,
    config: &'a Config,
    check_only: bool,
    locked: Option<LockedLines>,
    suppressions: Suppressions,
    violations: Vec<Violation>,
}

impl<'a> Run<'a> {
    fn new(config: &'a Config, source: &str, check_only: bool) -> Result<Run<'a>, SyntaxError> {
        Ok(Run {
            tree: parse(source)?,
            config,
            check_only,
            locked: None,
            suppressions: Suppressions::new(config),
            violations: Vec::new(),
        })
    }

    fn order(&self, rules: &[RuleEntry]) -> Vec<usize> {
        let metas: Vec<RuleMeta> = rules.iter().map(|rule| rule.meta).collect();
        run_order(&metas, self.config)
    }

    /// Traverses the tree once with a new instance of the rule. Returns whether
    /// it fixed anything.
    fn rule(&mut self, entry: &RuleEntry) -> bool {
        let mut rule = (entry.create)();
        let interests = rule.interests();
        let root = self.tree.root();
        if !self.tree.summary(root).intersects(&interests) {
            return false;
        }
        let mut cx = RuleContext::new(
            &mut self.tree,
            self.config,
            entry.meta.id,
            &mut self.violations,
        );
        cx.max_line_length_enabled = max_line_length_enabled(self.config);
        if self.check_only {
            cx = cx.check_only();
        }
        if let Some(locked) = &mut self.locked {
            cx = cx.locking(locked);
        }

        rule.before_first_node(&mut cx);
        let mut stack = vec![Visit::Enter(root)];
        while let Some(visit) = stack.pop() {
            if cx.stopped {
                break;
            }
            match visit {
                Visit::Enter(node) => {
                    if !cx.tree.summary(node).intersects(&interests) {
                        continue;
                    }
                    // Tested once per node; the answer also covers the exit.
                    let visited = interests.contains(cx.tree.kind(node))
                        && (entry.meta.internal
                            || entry.meta.ignores_suppressions
                            || !self
                                .suppressions
                                .is_suppressed(cx.tree, node, entry.meta.id));
                    if visited {
                        rule.before_children(node, &mut cx);
                        stack.push(Visit::Exit(node));
                    }
                    // A snapshot, so nodes detached meanwhile are still visited.
                    let first = stack.len();
                    stack.extend(cx.tree.children(node).map(Visit::Enter));
                    stack[first..].reverse();
                }
                Visit::Exit(node) => rule.after_children(node, &mut cx),
            }
        }
        rule.after_last_node(&mut cx);
        cx.fixed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::context::Rule;
    use crate::syntax::KindSet;
    use crate::syntax::SyntaxKind::WHITE_SPACE;

    /// Shrinks runs of spaces inside a line by one space per traversal.
    struct OneSpaceLess;

    impl Rule for OneSpaceLess {
        fn interests(&self) -> KindSet {
            KindSet::new(&[WHITE_SPACE])
        }

        fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
            let text = cx.tree().text(node).into_owned();
            if text.starts_with("  ") && !text.contains('\n') {
                let offset = cx.tree().start_offset(node);
                let _ = cx.fix(offset, "extra space", |tree| {
                    tree.replace_text(node, &text[1..]);
                });
            }
        }
    }

    const RULES: &[RuleEntry] = &[RuleEntry {
        meta: RuleMeta::new("one-space-less"),
        create: || Box::new(OneSpaceLess),
    }];

    fn format(source: &str, changed: Option<&[RangeInclusive<usize>]>) -> String {
        run_format(RULES, source, &Config::default(), changed)
            .unwrap()
            .output
    }

    #[test]
    fn runs_at_most_three_times() {
        assert_eq!(format("val a =      1\n", None), "val a =   1\n");
    }

    #[test]
    fn unchanged_content_is_returned_byte_for_byte() {
        assert_eq!(
            format("\u{feff}val a = 1\r\n", None),
            "\u{feff}val a = 1\r\n"
        );
    }

    #[test]
    fn whole_files_get_lf_and_keep_the_bom() {
        assert_eq!(
            format("\u{feff}val a =  1\r\n", None),
            "\u{feff}val a = 1\n"
        );
    }

    #[test]
    fn changed_lines_mode_leaves_other_lines_alone() {
        assert_eq!(
            format(
                "val a =  1\r\nval b =  2\r\n",
                Some(&[RangeInclusive::new(2, 2)])
            ),
            "val a =  1\r\nval b = 2\r\n"
        );
    }

    #[test]
    fn checking_reports_only_what_formatting_would_fix() {
        let source = "val a =  1\nval b =  2\n";
        let found = run_check(
            RULES,
            source,
            &Config::default(),
            Some(&[RangeInclusive::new(2, 2)]),
        )
        .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].line, found[0].column), (2, 8));
    }

    #[test]
    fn suppressed_nodes_are_not_visited() {
        let source = "@file:Suppress(\"ktlint\")\n\nval a =  1\n";
        assert_eq!(format(source, None), source);
    }

    #[test]
    fn syntax_errors_are_returned() {
        let error = run_format(RULES, "val a = (", &Config::default(), None).unwrap_err();
        assert!(matches!(error, FormatError::Syntax(_)));
    }
}
