//! The registry of formatting rules.

use crate::engine::RuleEntry;

mod ktlint_suppression;

/// Every implemented rule, in no particular order.
pub fn registry() -> &'static [RuleEntry] {
    &[ktlint_suppression::ENTRY]
}

/// Formats `source` with one rule, allowing changes to line `changed` only.
#[cfg(test)]
pub(crate) fn format_line(entry: RuleEntry, source: &str, changed: usize) -> String {
    let config = crate::editorconfig::Config::default();
    crate::engine::run_format(&[entry], source, &config, Some(&[changed..=changed]))
        .unwrap()
        .output
}
