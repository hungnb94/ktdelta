//! Which rules `.editorconfig` leaves enabled, as ktlint's
//! `RuleExecutionRuleFilter` decides.

use super::context::RuleMeta;
use crate::editorconfig::{CodeStyle, Config};

const MAX_LINE_LENGTH: RuleMeta = RuleMeta::new("max-line-length");

pub fn is_enabled(meta: &RuleMeta, config: &Config) -> bool {
    if config.switch("ktlint") == Some(false) {
        return false;
    }
    let rule_set = if meta.internal {
        "internal"
    } else {
        "standard"
    };
    let rule_switch = config.switch(&format!("ktlint_{rule_set}_{}", meta.id));
    if let Some(enabled) = rule_switch {
        // The suppression rule cannot be switched off.
        return enabled || meta.internal;
    }
    let rule_set_enabled = config.switch(&format!("ktlint_{rule_set}")) != Some(false);
    let style_matches = config.code_style == CodeStyle::KtlintOfficial;
    if meta.experimental {
        config.switch("ktlint_experimental") == Some(true)
            && rule_set_enabled
            && (!meta.official_code_style_only || style_matches)
    } else if meta.official_code_style_only {
        style_matches && rule_set_enabled
    } else {
        !meta.only_when_enabled_explicitly && rule_set_enabled
    }
}

/// Rules honour `max_line_length` only while this report-only rule is enabled.
pub fn max_line_length_enabled(config: &Config) -> bool {
    is_enabled(&MAX_LINE_LENGTH, config)
}
