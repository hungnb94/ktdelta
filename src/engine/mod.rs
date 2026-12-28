//! Runs rules over a syntax tree.

mod context;
mod locked_lines;
mod violation;

pub use context::{Outcome, Rule, RuleContext, RuleEntry, RuleMeta, RunAfter};
pub use locked_lines::LockedLines;
pub use violation::Violation;
