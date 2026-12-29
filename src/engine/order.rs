//! The order rules run in, as ktlint's `RunAfterRuleFilter` and
//! `RuleProviderSorter` compute it.

use std::collections::HashSet;

use super::context::RuleMeta;
use super::enablement::is_enabled;
use crate::editorconfig::Config;

/// The indexes into `rules` of the enabled rules, in execution order.
pub fn run_order(rules: &[RuleMeta], config: &Config) -> Vec<usize> {
    let mut selected: Vec<usize> = (0..rules.len())
        .filter(|&i| is_enabled(&rules[i], config))
        .collect();
    drop_missing_requirements(rules, &mut selected);
    selected.sort_by_key(|&i| {
        let meta = &rules[i];
        (!meta.internal, meta.run_as_late_as_possible, meta.id)
    });

    let loaded: HashSet<&str> = selected.iter().map(|&i| rules[i].id).collect();
    let (mut ordered, mut pending): (Vec<usize>, Vec<usize>) = selected
        .into_iter()
        .partition(|&i| !rules[i].run_as_late_as_possible && rules[i].run_after.is_empty());
    let mut done: HashSet<&str> = ordered.iter().map(|&i| rules[i].id).collect();
    while !pending.is_empty() {
        // A cycle cannot occur in the standard rules; keep the sorted order if
        // one ever does.
        let next = pending
            .iter()
            .position(|&i| {
                rules[i]
                    .run_after
                    .iter()
                    .all(|after| !loaded.contains(after.rule) || done.contains(after.rule))
            })
            .unwrap_or(0);
        let index = pending.remove(next);
        done.insert(rules[index].id);
        ordered.push(index);
    }
    ordered
}

/// Drops rules requiring a rule that does not run, and then their dependents.
fn drop_missing_requirements(rules: &[RuleMeta], selected: &mut Vec<usize>) {
    loop {
        let loaded: HashSet<&str> = selected.iter().map(|&i| rules[i].id).collect();
        let before = selected.len();
        selected.retain(|&i| {
            rules[i]
                .run_after
                .iter()
                .all(|after| !after.only_when_enabled || loaded.contains(after.rule))
        });
        if selected.len() == before {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::super::context::RunAfter;
    use super::*;

    const GROUP_TWO: &str = "annotation-spacing, binary-expression-wrapping, \
        blank-line-before-declaration, blank-line-between-when-conditions, chain-wrapping, \
        colon-spacing, comma-spacing, comment-spacing, comment-wrapping, \
        context-receiver-list-wrapping, context-receiver-wrapping, curly-spacing, dot-spacing, \
        double-colon-spacing, enum-wrapping, expression-operand-wrapping, final-newline, \
        fun-keyword-spacing, function-expression-body, function-return-type-spacing, \
        function-start-of-body-spacing, function-type-modifier-spacing, \
        function-type-reference-spacing, if-else-bracing, if-else-wrapping, import-ordering, \
        kdoc-wrapping, keyword-spacing, modifier-order, multiline-expression-wrapping, \
        multiline-if-else, multiline-loop, no-blank-line-before-rbrace, no-blank-line-in-list, \
        no-blank-lines-in-chained-method-calls, no-consecutive-blank-lines, no-empty-class-body, \
        no-empty-first-line-in-class-body, no-empty-first-line-in-method-block, \
        no-line-break-after-else, no-line-break-before-assignment, no-multi-spaces, \
        no-trailing-spaces, no-unit-return, no-unused-imports, nullable-type-spacing, op-spacing, \
        parameter-list-spacing, parameter-list-wrapping, parameter-wrapping, paren-spacing, \
        property-wrapping, range-spacing, spacing-around-angle-brackets, \
        spacing-between-declarations-with-annotations, \
        spacing-between-declarations-with-comments, \
        spacing-between-function-name-and-opening-parenthesis, square-brackets-spacing, \
        statement-wrapping, string-template, then-spacing, try-catch-finally-spacing, \
        type-argument-list-spacing, type-parameter-list-spacing, unary-op-spacing, \
        unnecessary-parentheses-before-trailing-lambda, when-entry-bracing";

    const GROUP_THREE: &str = "annotation, modifier-list-spacing, no-single-line-block-comment, \
        wrapping, no-semi, class-signature, function-signature, argument-list-wrapping, \
        chain-method-continuation, function-literal, trailing-comma-on-call-site, \
        trailing-comma-on-declaration-site, indent, block-comment-initial-star-alignment, \
        string-template-indent";

    macro_rules! after {
        ($($rule:literal),+) => {
            const { &[$(RunAfter::regardless($rule)),+] }
        };
    }

    const OFFICIAL_ONLY: &[&str] = &[
        "blank-line-before-declaration",
        "chain-method-continuation",
        "if-else-bracing",
        "if-else-wrapping",
        "multiline-expression-wrapping",
        "no-blank-line-in-list",
        "no-empty-first-line-in-class-body",
        "no-single-line-block-comment",
        "string-template-indent",
        "try-catch-finally-spacing",
        "when-entry-bracing",
    ];

    fn meta(id: &'static str) -> RuleMeta {
        const WRAPPING_REQUIRED: &[RunAfter] = &[RunAfter::only_when_enabled("wrapping")];
        let meta = RuleMeta::new(id);
        let meta = if OFFICIAL_ONLY.contains(&id) {
            meta.official_code_style_only()
        } else {
            meta
        };
        match id {
            "annotation" => meta.run_after(after!("enum-wrapping")),
            "argument-list-wrapping" => meta.run_after(after!(
                "value-argument-comment",
                "wrapping",
                "class-signature",
                "function-signature"
            )),
            "block-comment-initial-star-alignment" => meta.run_after(after!("indent")),
            "chain-method-continuation" => meta.run_after(after!("argument-list-wrapping")),
            "class-signature" => meta
                .run_as_late_as_possible()
                .run_after(after!("type-parameter-comment", "value-parameter-comment")),
            "expression-operand-wrapping" => meta.experimental(),
            "function-literal" => meta.run_after(after!("chain-method-continuation")),
            "function-signature" => meta.run_as_late_as_possible().run_after(after!(
                "type-parameter-comment",
                "type-argument-comment",
                "value-parameter-comment",
                "context-receiver-wrapping"
            )),
            "indent" => meta.run_as_late_as_possible().run_after(after!(
                "class-signature",
                "function-signature",
                "trailing-comma-on-call-site",
                "trailing-comma-on-declaration-site"
            )),
            "modifier-list-spacing" => meta.run_after(after!("annotation", "modifier-order")),
            "no-semi" => meta.run_after(after!("wrapping")),
            "no-single-line-block-comment" => meta.run_after(after!("comment-wrapping")),
            "no-unused-imports" => meta.only_when_enabled_explicitly(),
            "string-template-indent" => {
                meta.run_after(const { &[RunAfter::only_when_enabled("indent")] })
            }
            "trailing-comma-on-call-site" | "trailing-comma-on-declaration-site" => {
                meta.run_as_late_as_possible().run_after(WRAPPING_REQUIRED)
            }
            "wrapping" => meta.run_after(after!("annotation")),
            _ => meta,
        }
    }

    fn ids(list: &'static str) -> impl Iterator<Item = &'static str> {
        list.split(',').map(str::trim)
    }

    /// Registered in reverse, so that the order comes from sorting alone.
    fn standard_rules() -> Vec<RuleMeta> {
        let mut rules: Vec<RuleMeta> = ids(GROUP_TWO).chain(ids(GROUP_THREE)).map(meta).collect();
        rules.push(RuleMeta::new("ktlint-suppression").internal());
        rules.reverse();
        rules
    }

    fn ordered_ids(pairs: &[(String, &str)]) -> Vec<&'static str> {
        let properties: HashMap<String, String> = pairs
            .iter()
            .map(|(key, value)| (key.clone(), value.to_string()))
            .collect();
        let rules = standard_rules();
        run_order(&rules, &Config::from_properties(&properties))
            .into_iter()
            .map(|i| rules[i].id)
            .collect()
    }

    fn switched(rules: &[&str], value: &'static str) -> Vec<(String, &'static str)> {
        rules
            .iter()
            .map(|rule| (format!("ktlint_standard_{rule}"), value))
            .collect()
    }

    fn every_rule_enabled() -> Vec<(String, &'static str)> {
        switched(
            &["no-unused-imports", "expression-operand-wrapping"],
            "enabled",
        )
    }

    fn design_order() -> Vec<&'static str> {
        std::iter::once("ktlint-suppression")
            .chain(ids(GROUP_TWO))
            .chain(ids(GROUP_THREE))
            .collect()
    }

    #[test]
    fn every_rule_runs_in_the_ktlint_order() {
        let order = ordered_ids(&every_rule_enabled());
        assert_eq!(order.len(), 83);
        assert_eq!(order, design_order());
    }

    #[test]
    fn order_with_the_rules_nowinandroid_disables() {
        let disabled = [
            "backing-property-naming",
            "binary-expression-wrapping",
            "chain-method-continuation",
            "class-signature",
            "condition-wrapping",
            "function-expression-body",
            "function-literal",
            "function-type-modifier-spacing",
            "multiline-loop",
            "function-signature",
        ];
        let mut expected: Vec<&str> = design_order()
            .into_iter()
            .filter(|id| {
                !disabled.contains(id)
                    && !["no-unused-imports", "expression-operand-wrapping"].contains(id)
            })
            .collect();
        // Without the signature rules nothing keeps argument-list-wrapping
        // from running as soon as wrapping has.
        let at = |id| expected.iter().position(|&other| other == id).unwrap();
        let (semi, arguments) = (at("no-semi"), at("argument-list-wrapping"));
        expected.swap(semi, arguments);
        assert_eq!(ordered_ids(&switched(&disabled, "disabled")), expected);
    }

    #[test]
    fn rules_requiring_a_disabled_rule_do_not_run() {
        let order = ordered_ids(&switched(&["wrapping"], "disabled"));
        assert!(!order.contains(&"trailing-comma-on-call-site"));
        assert!(!order.contains(&"trailing-comma-on-declaration-site"));
        assert!(order.contains(&"string-template-indent"));
        let order = ordered_ids(&switched(&["indent"], "disabled"));
        assert!(!order.contains(&"string-template-indent"));
    }

    #[test]
    fn code_style_and_rule_set_switches() {
        let android = ordered_ids(&[("ktlint_code_style".to_string(), "android_studio")]);
        assert!(!android.contains(&"when-entry-bracing"));
        assert!(android.contains(&"indent"));
        let off = ordered_ids(&[("ktlint_standard".to_string(), "disabled")]);
        assert_eq!(off, ["ktlint-suppression"]);
        assert!(ordered_ids(&[("ktlint".to_string(), "disabled")]).is_empty());
    }
}
