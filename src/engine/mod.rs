//! Runs rules over a syntax tree.

mod context;
mod violation;

pub use context::{Outcome, Rule, RuleContext, RuleEntry, RuleMeta, RunAfter};
pub use violation::Violation;
