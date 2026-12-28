//! Runs rules over a syntax tree.

mod context;
mod enablement;
mod line_endings;
mod locked_lines;
mod order;
mod runner;
mod suppression;
mod violation;

pub use context::{Outcome, Rule, RuleContext, RuleEntry, RuleMeta, RunAfter};
pub use enablement::{is_enabled, max_line_length_enabled};
pub use locked_lines::LockedLines;
pub use order::run_order;
pub use runner::{
    FormatError, FormatResult, check_all, check_changed, format_all, format_changed, run_check,
    run_format,
};
pub use suppression::Suppressions;
pub use violation::Violation;
