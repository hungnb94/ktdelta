//! The registry of formatting rules.

use crate::engine::RuleEntry;

mod colon_spacing;
mod comma_spacing;
mod dot_spacing;
mod double_colon_spacing;
mod ktlint_suppression;
mod range_spacing;
mod unary_op_spacing;

/// Every implemented rule, in no particular order.
pub fn registry() -> &'static [RuleEntry] {
    &[
        colon_spacing::ENTRY,
        comma_spacing::ENTRY,
        dot_spacing::ENTRY,
        double_colon_spacing::ENTRY,
        ktlint_suppression::ENTRY,
        range_spacing::ENTRY,
        unary_op_spacing::ENTRY,
    ]
}

/// Formats `source` with one rule, allowing changes to line `changed` only.
#[cfg(test)]
pub(crate) fn format_line(entry: RuleEntry, source: &str, changed: usize) -> String {
    let config = crate::editorconfig::Config::default();
    crate::engine::run_format(&[entry], source, &config, Some(&[changed..=changed]))
        .unwrap()
        .output
}
