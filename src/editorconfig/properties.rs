//! The properties ktlint 1.8.0 reads, with its per code style defaults.

use std::collections::{HashMap, HashSet};

use super::code_style::CodeStyle;
use crate::syntax::{IndentConfig, IndentStyle};

/// `max_line_length = off`, and the value of an unset "greater or equal"
/// threshold.
pub const OFF: usize = usize::MAX;

const IDEA_IMPORTS_LAYOUT: &str = "*,java.**,javax.**,kotlin.**,^";
const ASCII_IMPORTS_LAYOUT: &str = "*";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndOfLine {
    Lf,
    CrLf,
    Cr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyExpressionWrapping {
    Default,
    Multiline,
    Always,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub code_style: CodeStyle,
    pub indent_style: IndentStyle,
    /// Negative when `indent_size = unset`, which disables indenting.
    pub indent_size: i32,
    pub max_line_length: usize,
    pub end_of_line: EndOfLine,
    pub insert_final_newline: bool,
    pub imports_layout: String,
    pub packages_to_use_import_on_demand: Option<String>,
    pub allow_trailing_comma: bool,
    pub allow_trailing_comma_on_call_site: bool,
    pub line_break_after_multiline_when_entry: bool,
    pub indent_before_arrow_on_new_line: bool,
    pub function_signature_force_multiline_parameters: usize,
    pub function_signature_body_expression_wrapping: BodyExpressionWrapping,
    pub class_signature_force_multiline_parameters: usize,
    pub chain_method_force_multiline_operators: usize,
    pub argument_list_wrapping_ignore_parameters: usize,
    pub annotations_handled_as_without_parameters: HashSet<String>,
    pub formatter_tags_enabled: bool,
    pub formatter_off_tag: String,
    pub formatter_on_tag: String,
    /// `ktlint...` properties set to `enabled` (true) or `disabled`.
    switches: HashMap<String, bool>,
}

impl Default for Config {
    fn default() -> Config {
        Config::from_properties(&HashMap::new())
    }
}

impl Config {
    /// Builds the configuration from merged `.editorconfig` properties.
    pub fn from_properties(properties: &HashMap<String, String>) -> Config {
        let value = |name: &str| properties.get(name).map(|v| v.trim().to_lowercase());
        let flag = |name: &str, default: bool| match value(name).as_deref() {
            Some("true") => true,
            Some("false") => false,
            _ => default,
        };
        let threshold = |name: &str, default: usize| match value(name).as_deref() {
            Some("unset") => OFF,
            Some(text) => text.parse().ok().filter(|&n| n > 0).unwrap_or(default),
            None => default,
        };
        let style = value("ktlint_code_style")
            .map_or_else(CodeStyle::default, |v| CodeStyle::parse(&v));
        let android = style == CodeStyle::AndroidStudio;
        let official = style == CodeStyle::KtlintOfficial;

        let indent_size = match value("indent_size").as_deref() {
            Some("unset") => -1,
            Some("tab") => positive(value("tab_width")).unwrap_or(4),
            other => positive(other.map(str::to_string)).unwrap_or(4),
        };
        let line_length_default = style.pick(100, OFF, 140);
        let max_line_length = match value("max_line_length").as_deref() {
            Some("off" | "-1") => OFF,
            Some(text) => text
                .parse()
                .ok()
                .filter(|&n| n > 0)
                .unwrap_or(line_length_default),
            None => line_length_default,
        };
        let switches = properties
            .iter()
            .filter(|(key, _)| key.starts_with("ktlint"))
            .filter_map(|(key, v)| match v.trim().to_lowercase().as_str() {
                "enabled" => Some((key.clone(), true)),
                "disabled" => Some((key.clone(), false)),
                _ => None,
            })
            .collect();

        Config {
            code_style: style,
            indent_style: match value("indent_style").as_deref() {
                Some("tab") => IndentStyle::Tab,
                _ => IndentStyle::Space,
            },
            indent_size,
            max_line_length,
            end_of_line: match value("end_of_line").as_deref() {
                Some("crlf") => EndOfLine::CrLf,
                Some("cr") => EndOfLine::Cr,
                _ => EndOfLine::Lf,
            },
            insert_final_newline: flag("insert_final_newline", true),
            imports_layout: value("ij_kotlin_imports_layout").unwrap_or_else(|| {
                if android {
                    ASCII_IMPORTS_LAYOUT
                } else {
                    IDEA_IMPORTS_LAYOUT
                }
                .to_string()
            }),
            packages_to_use_import_on_demand: value("ij_kotlin_packages_to_use_import_on_demand"),
            allow_trailing_comma: flag("ij_kotlin_allow_trailing_comma", !android),
            allow_trailing_comma_on_call_site: flag(
                "ij_kotlin_allow_trailing_comma_on_call_site",
                !android,
            ),
            line_break_after_multiline_when_entry: flag(
                "ij_kotlin_line_break_after_multiline_when_entry",
                true,
            ),
            indent_before_arrow_on_new_line: flag(
                "ij_kotlin_indent_before_arrow_on_new_line",
                false,
            ),
            function_signature_force_multiline_parameters: threshold(
                "ktlint_function_signature_rule_force_multiline_when_parameter_count_greater_or_equal_than",
                if official { 2 } else { OFF },
            ),
            function_signature_body_expression_wrapping: match value(
                "ktlint_function_signature_body_expression_wrapping",
            )
            .as_deref()
            {
                Some("default") => BodyExpressionWrapping::Default,
                Some("multiline") => BodyExpressionWrapping::Multiline,
                Some("always") => BodyExpressionWrapping::Always,
                _ if official => BodyExpressionWrapping::Multiline,
                _ => BodyExpressionWrapping::Default,
            },
            class_signature_force_multiline_parameters: threshold(
                "ktlint_class_signature_rule_force_multiline_when_parameter_count_greater_or_equal_than",
                if official { 1 } else { OFF },
            ),
            chain_method_force_multiline_operators: threshold(
                "ktlint_chain_method_rule_force_multiline_when_chain_operator_count_greater_or_equal_than",
                4,
            ),
            argument_list_wrapping_ignore_parameters: threshold(
                "ktlint_argument_list_wrapping_ignore_when_parameter_count_greater_or_equal_than",
                if official { OFF } else { 8 },
            ),
            annotations_handled_as_without_parameters: value(
                "ktlint_annotation_handle_annotations_with_parameters_same_as_annotations_without_parameters",
            )
            .unwrap_or_else(|| "unset".to_string())
            .split(',')
            .map(|name| name.trim().to_string())
            .collect(),
            formatter_tags_enabled: flag("ij_formatter_tags_enabled", false),
            formatter_off_tag: value("ij_formatter_off_tag")
                .unwrap_or_else(|| "@formatter:off".to_string()),
            formatter_on_tag: value("ij_formatter_on_tag")
                .unwrap_or_else(|| "@formatter:on".to_string()),
            switches,
        }
    }

    /// The explicit state of a `ktlint...` execution property.
    pub fn switch(&self, property: &str) -> Option<bool> {
        self.switches.get(property).copied()
    }

    pub fn indent_config(&self) -> IndentConfig {
        IndentConfig::new(self.indent_style, self.indent_size)
    }
}

fn positive(value: Option<String>) -> Option<i32> {
    value?.parse().ok().filter(|&n| n > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(pairs: &[(&str, &str)]) -> Config {
        Config::from_properties(
            &pairs
                .iter()
                .map(|&(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        )
    }

    #[test]
    fn official_defaults() {
        let c = Config::default();
        assert_eq!(c.code_style, CodeStyle::KtlintOfficial);
        assert_eq!((c.max_line_length, c.indent_size), (140, 4));
        assert_eq!(c.function_signature_force_multiline_parameters, 2);
        assert_eq!(c.class_signature_force_multiline_parameters, 1);
        assert!(c.allow_trailing_comma && c.insert_final_newline);
    }

    #[test]
    fn android_studio_defaults_and_overrides() {
        let c = config(&[("ktlint_code_style", "android_studio")]);
        assert_eq!(c.max_line_length, 100);
        assert_eq!(c.imports_layout, "*");
        assert!(!c.allow_trailing_comma_on_call_site);
        let c = config(&[("max_line_length", "off"), ("indent_size", "unset")]);
        assert_eq!(c.max_line_length, OFF);
        assert!(c.indent_config().disabled());
    }

    #[test]
    fn switches_keep_only_execution_values() {
        let c = config(&[
            ("ktlint_standard_indent", "disabled"),
            ("ktlint_experimental", "enabled"),
            ("ktlint_code_style", "intellij_idea"),
        ]);
        assert_eq!(c.switch("ktlint_standard_indent"), Some(false));
        assert_eq!(c.switch("ktlint_experimental"), Some(true));
        assert_eq!(c.switch("ktlint_code_style"), None);
    }
}
