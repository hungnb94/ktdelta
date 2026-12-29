//! ktlint's internal `ktlint-suppression` rule: comment directives become
//! `@Suppress` annotations, and suppression ids get their rule set.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::{self, *};
use crate::syntax::token_sets::COMMENTS;
use crate::syntax::{KindSet, NodeId, Tree, is_kt_declaration, is_kt_expression};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("ktlint-suppression").internal(),
    create: || Box::new(KtlintSuppression),
};

const STANDARD_RULES: &[&str] = &[
    "annotation",
    "annotation-spacing",
    "argument-list-wrapping",
    "backing-property-naming",
    "binary-expression-wrapping",
    "blank-line-before-declaration",
    "blank-line-between-when-conditions",
    "block-comment-initial-star-alignment",
    "chain-method-continuation",
    "chain-wrapping",
    "class-naming",
    "class-signature",
    "colon-spacing",
    "comma-spacing",
    "comment-spacing",
    "comment-wrapping",
    "condition-wrapping",
    "context-receiver-list-wrapping",
    "context-receiver-wrapping",
    "curly-spacing",
    "discouraged-comment-location",
    "dot-spacing",
    "double-colon-spacing",
    "enum-entry-name-case",
    "enum-wrapping",
    "expression-operand-wrapping",
    "filename",
    "final-newline",
    "fun-keyword-spacing",
    "function-expression-body",
    "function-literal",
    "function-naming",
    "function-return-type-spacing",
    "function-signature",
    "function-start-of-body-spacing",
    "function-type-modifier-spacing",
    "function-type-reference-spacing",
    "if-else-bracing",
    "if-else-wrapping",
    "import-ordering",
    "indent",
    "kdoc",
    "kdoc-wrapping",
    "keyword-spacing",
    "max-line-length",
    "mixed-condition-operators",
    "modifier-list-spacing",
    "modifier-order",
    "multiline-expression-wrapping",
    "multiline-if-else",
    "multiline-loop",
    "no-blank-line-before-rbrace",
    "no-blank-line-in-list",
    "no-blank-lines-in-chained-method-calls",
    "no-consecutive-blank-lines",
    "no-consecutive-comments",
    "no-empty-class-body",
    "no-empty-file",
    "no-empty-first-line-in-class-body",
    "no-empty-first-line-in-method-block",
    "no-line-break-after-else",
    "no-line-break-before-assignment",
    "no-multi-spaces",
    "no-semi",
    "no-single-line-block-comment",
    "no-trailing-spaces",
    "no-unit-return",
    "no-unused-imports",
    "no-wildcard-imports",
    "nullable-type-spacing",
    "op-spacing",
    "package-name",
    "parameter-list-spacing",
    "parameter-list-wrapping",
    "parameter-wrapping",
    "paren-spacing",
    "property-naming",
    "property-wrapping",
    "range-spacing",
    "spacing-around-angle-brackets",
    "spacing-between-declarations-with-annotations",
    "spacing-between-declarations-with-comments",
    "spacing-between-function-name-and-opening-parenthesis",
    "square-brackets-spacing",
    "statement-wrapping",
    "string-template",
    "string-template-indent",
    "then-spacing",
    "trailing-comma-on-call-site",
    "trailing-comma-on-declaration-site",
    "try-catch-finally-spacing",
    "type-argument-comment",
    "type-argument-list-spacing",
    "type-parameter-comment",
    "type-parameter-list-spacing",
    "unary-op-spacing",
    "unnecessary-parentheses-before-trailing-lambda",
    "value-argument-comment",
    "value-parameter-comment",
    "when-entry-bracing",
    "wrapping",
];

const ALL_RULES_ID: &str = "\"ktlint\"";

/// `standard:foo` for `ktlint:foo`, `foo` or `ktlint:experimental:foo`.
fn qualified_rule_id(id: &str) -> String {
    let id = id.strip_prefix("ktlint:").unwrap_or(id);
    let (rule_set, rule) = id.split_once(':').unwrap_or(("standard", id));
    let rule_set = if rule_set == "experimental" {
        "standard"
    } else {
        rule_set
    };
    format!("{rule_set}:{rule}")
}

fn is_known(qualified: &str) -> bool {
    qualified == "internal:ktlint-suppression"
        || qualified
            .strip_prefix("standard:")
            .is_some_and(|rule| STANDARD_RULES.contains(&rule))
}

/// The quoted, fully qualified form of a suppression id.
fn suppression_id(id: &str) -> String {
    if id == ALL_RULES_ID || id == "ktlint" {
        return ALL_RULES_ID.to_string();
    }
    let bare = id
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(id);
    format!("\"ktlint:{}\"", qualified_rule_id(bare))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DirectiveType {
    Disable,
    Enable,
}

struct Directive {
    kind: DirectiveType,
    /// The text after the directive keyword.
    rules: String,
}

fn directive(tree: &Tree, node: NodeId) -> Option<Directive> {
    let text = tree.text(node);
    let body = match tree.kind(node) {
        EOL_COMMENT => text.strip_prefix("//").unwrap_or(&text).trim(),
        BLOCK_COMMENT => {
            let body = text.strip_prefix("/*").unwrap_or(&text);
            body.strip_suffix("*/").unwrap_or(body).trim()
        }
        _ => return None,
    };
    let (kind, rules) = if let Some(rules) = body.strip_prefix("ktlint-disable") {
        (DirectiveType::Disable, rules)
    } else {
        (DirectiveType::Enable, body.strip_prefix("ktlint-enable")?)
    };
    Some(Directive {
        kind,
        rules: rules.to_string(),
    })
}

/// The ids a `ktlint-disable` directive suppresses, unknown ones left out.
fn disabled_ids(rules: &str) -> Vec<String> {
    let mut ids = rules.split_whitespace().map(qualified_rule_id).peekable();
    if ids.peek().is_none() {
        return vec![ALL_RULES_ID.to_string()];
    }
    ids.filter(|id| is_known(id))
        .map(|id| suppression_id(&id))
        .collect()
}

fn is_top_level(tree: &Tree, node: NodeId) -> bool {
    tree.kind(node) == FILE || tree.is_kind(tree.parent(node), FILE)
}

fn is_suppressible_declaration(tree: &Tree, node: NodeId) -> bool {
    tree.parent(node)
        .is_some_and(|p| matches!(tree.kind(p), CLASS | FUN | PROPERTY))
}

fn becomes_file_annotation(tree: &Tree, node: NodeId) -> bool {
    is_top_level(tree, node)
        || (tree.kind(node) == BLOCK_COMMENT
            && is_suppressible_declaration(tree, node)
            && tree.parent(node).is_some_and(|p| is_top_level(tree, p)))
}

fn matching_enable(tree: &Tree, node: NodeId, rules: &str) -> Option<NodeId> {
    let start = match tree.parent(node) {
        Some(parent) if is_suppressible_declaration(tree, node) => parent,
        _ => node,
    };
    std::iter::successors(tree.next_sibling(start), |&n| tree.next_sibling(n)).find(|&n| {
        directive(tree, n).is_some_and(|d| d.kind == DirectiveType::Enable && d.rules == rules)
    })
}

/// Whether the block directive that `enable` ends has not been migrated, so
/// that `enable` still limits what it suppresses.
fn still_ends_a_directive(tree: &Tree, enable: NodeId) -> bool {
    tree.parent(enable).is_some_and(|parent| {
        tree.descendants(parent)
            .filter(|&n| tree.kind(n) == BLOCK_COMMENT)
            .any(|n| {
                directive(tree, n).is_some_and(|d| {
                    d.kind == DirectiveType::Disable
                        && matching_enable(tree, n, &d.rules) == Some(enable)
                })
            })
    })
}

/// Whether a block directive belongs to the parent of its parent.
fn is_promoted(tree: &Tree, node: NodeId, rules: &str) -> bool {
    if becomes_file_annotation(tree, node) {
        return false;
    }
    let Some(enable) = matching_enable(tree, node, rules) else {
        return false;
    };
    if is_suppressible_declaration(tree, node) {
        let following = tree.parent(node).and_then(|parent| {
            std::iter::successors(tree.next_sibling(parent), |&n| tree.next_sibling(n))
                .find(|&n| !tree.is_white_space(n))
        });
        return following != Some(enable);
    }
    let in_list = tree.parent(node).is_some_and(|p| {
        matches!(
            tree.kind(p),
            TYPE_ARGUMENT_LIST | TYPE_PARAMETER_LIST | VALUE_ARGUMENT_LIST | VALUE_PARAMETER_LIST
        )
    });
    in_list
        && std::iter::successors(tree.prev_sibling(enable), |&n| tree.prev_sibling(n))
            .take_while(|&n| n != node)
            .filter(|&n| is_list_element(tree.kind(n)))
            .count()
            > 1
}

fn is_list_element(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        TYPE_PROJECTION | TYPE_PARAMETER | VALUE_ARGUMENT | VALUE_PARAMETER
    )
}

fn suppression_target(tree: &Tree, node: NodeId, force_file: bool) -> NodeId {
    if !force_file && is_top_level(tree, node) {
        return node;
    }
    let mut target = node;
    let mut in_binary = false;
    loop {
        let kind = tree.kind(target);
        let Some(parent) = tree.parent(target) else {
            return target;
        };
        let parent_kind = tree.kind(parent);
        let climb = force_file
            || matches!(
                kind,
                CLASS_INITIALIZER
                    | BINARY_EXPRESSION
                    | BLOCK
                    | PRIMARY_CONSTRUCTOR
                    | FUNCTION_LITERAL
                    | LAMBDA_EXPRESSION
            )
            || parent_kind == STRING_TEMPLATE
            || (is_kt_expression(kind)
                && is_kt_expression(parent_kind)
                && parent_kind != BLOCK
                && !is_kt_declaration(parent_kind))
            || (!is_kt_declaration(kind) && !is_kt_expression(kind));
        if !climb {
            return target;
        }
        in_binary |= kind == BINARY_EXPRESSION;
        if is_list_element(kind) && !in_binary {
            return target;
        }
        let ignorable = matches!(
            parent_kind,
            TYPE_ARGUMENT_LIST | TYPE_PARAMETER_LIST | VALUE_ARGUMENT_LIST | VALUE_PARAMETER_LIST
        ) && (kind == COMMA || kind == WHITE_SPACE || COMMENTS.contains(kind));
        target = match tree.next_code_sibling(target) {
            Some(next) if ignorable => tree.parent(tree.first_leaf_or_self(next)).unwrap_or(parent),
            _ => parent,
        };
    }
}

fn leaf_chain(tree: &mut Tree, kinds: &[SyntaxKind], leaf: NodeId) -> NodeId {
    kinds
        .iter()
        .rev()
        .fold(leaf, |child, &kind| tree.new_composite(kind, &[child]))
}

fn string_argument(tree: &mut Tree, quoted: &str) -> NodeId {
    let open = tree.new_leaf(OPEN_QUOTE, "\"");
    let part = tree.new_leaf(REGULAR_STRING_PART, &quoted[1..quoted.len() - 1]);
    let entry = tree.new_composite(LITERAL_STRING_TEMPLATE_ENTRY, &[part]);
    let close = tree.new_leaf(CLOSING_QUOTE, "\"");
    let template = tree.new_composite(STRING_TEMPLATE, &[open, entry, close]);
    tree.new_composite(VALUE_ARGUMENT, &[template])
}

/// `@name(arguments)`, or `@file:name(arguments)`.
fn annotation_entry(tree: &mut Tree, name: &str, file: bool, arguments: &[NodeId]) -> NodeId {
    let mut children = vec![tree.new_leaf(AT, "@")];
    if file {
        let keyword = tree.new_leaf(FILE_KEYWORD, "file");
        children.push(tree.new_composite(ANNOTATION_TARGET, &[keyword]));
        children.push(tree.new_leaf(COLON, ":"));
    }
    let identifier = tree.new_leaf(IDENTIFIER, name);
    children.push(leaf_chain(
        tree,
        &[
            CONSTRUCTOR_CALLEE,
            TYPE_REFERENCE,
            USER_TYPE,
            REFERENCE_EXPRESSION,
        ],
        identifier,
    ));
    let mut list = vec![tree.new_leaf(LPAR, "(")];
    for (index, &argument) in arguments.iter().enumerate() {
        if index > 0 {
            list.push(tree.new_leaf(COMMA, ","));
            list.push(tree.new_leaf(WHITE_SPACE, " "));
        }
        list.push(argument);
    }
    list.push(tree.new_leaf(RPAR, ")"));
    children.push(tree.new_composite(VALUE_ARGUMENT_LIST, &list));
    tree.new_composite(ANNOTATION_ENTRY, &children)
}

fn annotation_name(tree: &Tree, entry: NodeId) -> Option<&'static str> {
    if !matches!(tree.kind(entry), ANNOTATION | ANNOTATION_ENTRY) {
        return None;
    }
    let name = tree
        .child_of_kind(entry, CONSTRUCTOR_CALLEE)
        .and_then(|n| tree.child_of_kind(n, TYPE_REFERENCE))
        .and_then(|n| tree.child_of_kind(n, USER_TYPE))
        .and_then(|n| tree.child_of_kind(n, REFERENCE_EXPRESSION))?;
    match &*tree.text(name) {
        "Suppress" => Some("Suppress"),
        "SuppressWarnings" => Some("SuppressWarnings"),
        _ => None,
    }
}

/// The `@Suppress`, or else `@SuppressWarnings`, entry already on `target`.
fn existing_annotation(tree: &Tree, target: NodeId) -> Option<(NodeId, &'static str)> {
    let holder = match tree.kind(target) {
        FILE => tree.child_of_kind(target, FILE_ANNOTATION_LIST)?,
        ANNOTATED_EXPRESSION => target,
        _ => tree.child_of_kind(target, MODIFIER_LIST)?,
    };
    ["Suppress", "SuppressWarnings"]
        .into_iter()
        .find_map(|name| {
            tree.children(holder)
                .filter(|&n| annotation_name(tree, n) == Some(name))
                .last()
                .map(|entry| (entry, name))
        })
}

fn existing_ids(tree: &Tree, entry: NodeId) -> Vec<(String, Option<NodeId>)> {
    if let Some(literal) = tree.find_descendant(entry, COLLECTION_LITERAL_EXPRESSION) {
        return tree
            .children(literal)
            .filter(|&n| tree.kind(n) == STRING_TEMPLATE)
            .map(|n| (tree.text(n).into_owned(), None))
            .collect();
    }
    let Some(list) = tree.child_of_kind(entry, VALUE_ARGUMENT_LIST) else {
        return Vec::new();
    };
    tree.children(list)
        .filter(|&n| tree.kind(n) == VALUE_ARGUMENT)
        .map(|n| (tree.text(n).into_owned(), Some(n)))
        .collect()
}

fn insert_suppression(tree: &mut Tree, node: NodeId, ids: &[String], force_file: bool) {
    if ids.is_empty() {
        return;
    }
    let target = suppression_target(tree, node, force_file);
    let existing = existing_annotation(tree, target);
    let mut all: Vec<(String, Option<NodeId>)> = match existing {
        Some((entry, _)) => existing_ids(tree, entry),
        None => Vec::new(),
    };
    all.extend(ids.iter().map(|id| (id.clone(), None)));
    if all.iter().any(|(id, _)| id == ALL_RULES_ID) {
        all.retain(|(id, _)| !id.trim_start_matches('"').starts_with("ktlint:"));
    }
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all.dedup_by(|a, b| a.0 == b.0);
    let arguments: Vec<NodeId> = all
        .into_iter()
        .map(|(id, argument)| match argument {
            Some(argument) => argument,
            None if id.starts_with('"') && id.len() >= 2 => string_argument(tree, &id),
            None => {
                let identifier = tree.new_leaf(IDENTIFIER, &id);
                leaf_chain(tree, &[VALUE_ARGUMENT, REFERENCE_EXPRESSION], identifier)
            }
        })
        .collect();

    match existing {
        Some((entry, name)) => {
            let file = tree.is_kind(tree.parent(entry), FILE_ANNOTATION_LIST);
            let new = annotation_entry(tree, name, file, &arguments);
            tree.replace(entry, new);
        }
        None => annotate(tree, target, &arguments),
    }
}

fn annotate(tree: &mut Tree, target: NodeId, arguments: &[NodeId]) {
    let kind = tree.kind(target);
    let indent = tree.indent(target);
    if kind == FILE {
        let entry = annotation_entry(tree, "Suppress", true, arguments);
        let list = tree.new_composite(FILE_ANNOTATION_LIST, &[entry]);
        if let Some(package) = tree.child_of_kind(target, PACKAGE_DIRECTIVE) {
            tree.insert(target, list, Some(package));
            let space = tree.new_leaf(WHITE_SPACE, &format!("\n{indent}"));
            tree.insert(target, space, Some(package));
        }
        return;
    }
    let entry = annotation_entry(tree, "Suppress", false, arguments);
    let Some(parent) = tree.parent(target) else {
        return;
    };
    if matches!(
        kind,
        CLASS | ENUM_ENTRY | FUN | SECONDARY_CONSTRUCTOR | PROPERTY | PROPERTY_ACCESSOR
    ) {
        let first = tree.first_child(target);
        let list = tree.new_composite(MODIFIER_LIST, &[entry]);
        tree.insert(target, list, first);
        let space = tree.new_leaf(WHITE_SPACE, &indent);
        tree.insert(target, space, first);
    } else if is_kt_expression(kind) && !matches!(kind, ANNOTATED_EXPRESSION | VALUE_PARAMETER) {
        let next = tree.next_sibling(target);
        let space = tree.new_leaf(WHITE_SPACE, &indent);
        let annotated = tree.new_composite(ANNOTATED_EXPRESSION, &[entry, space, target]);
        tree.insert(parent, annotated, next);
    } else {
        tree.insert(parent, entry, Some(target));
        let space = tree.new_leaf(WHITE_SPACE, &indent);
        tree.insert(parent, space, Some(target));
    }
}

fn remove_preceding_space(tree: &mut Tree, node: NodeId) {
    if let Some(previous) = tree.prev_leaf(node)
        && tree.is_white_space(previous)
    {
        tree.remove(previous);
    }
}

struct KtlintSuppression;

impl KtlintSuppression {
    fn qualify_annotation_id(&self, template: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if !tree
            .text(template)
            .trim_start_matches('"')
            .starts_with("ktlint:")
        {
            return;
        }
        let in_annotation = tree
            .find_parent(template, VALUE_ARGUMENT)
            .is_some_and(|argument| {
                tree.ancestors(argument)
                    .any(|n| matches!(tree.kind(n), ANNOTATION | ANNOTATION_ENTRY))
            });
        if !in_annotation {
            return;
        }
        let Some(entry) = tree.find_descendant(template, LITERAL_STRING_TEMPLATE_ENTRY) else {
            return;
        };
        let Some(leaf) = tree.first_child(entry) else {
            return;
        };
        let text = tree.text(leaf).into_owned();
        let qualified = suppression_id(&text);
        let qualified = qualified.trim_matches('"').to_string();
        if qualified == text || !is_known(&qualified_rule_id(&qualified)) {
            return;
        }
        let at = tree.start_offset(entry);
        let _ = cx.fix(
            at,
            "Identifier to suppress ktlint rule must be fully qualified with the rule set id",
            |tree| tree.replace_text(leaf, &qualified),
        );
    }

    fn migrate_directive(&self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let Some(found) = directive(tree, node) else {
            return;
        };
        let keyword = match found.kind {
            DirectiveType::Disable => "ktlint-disable",
            DirectiveType::Enable => "ktlint-enable",
        };
        let at = tree.start_offset(node) + tree.text(node).find(keyword).unwrap_or(0);
        if found.kind == DirectiveType::Enable {
            if still_ends_a_directive(tree, node) {
                return;
            }
            let _ = cx.fix(
                at,
                "Directive 'ktlint-enable' is obsolete after migrating to suppress annotations",
                |tree| {
                    remove_preceding_space(tree, node);
                    tree.remove(node);
                },
            );
            return;
        }
        let kind = tree.kind(node);
        if kind == EOL_COMMENT && tree.is_newline_space(tree.prev_leaf(node)) {
            let _ = cx.fix(
                at,
                "Directive 'ktlint-disable' in EOL comment is ignored as it is not preceded by \
                 a code element",
                |tree| {
                    remove_preceding_space(tree, node);
                    tree.remove(node);
                },
            );
            return;
        }
        let force_file = becomes_file_annotation(tree, node);
        if kind == BLOCK_COMMENT
            && !force_file
            && matching_enable(tree, node, &found.rules).is_none()
        {
            return;
        }
        let ids = disabled_ids(&found.rules);
        let origin = if kind == BLOCK_COMMENT && is_promoted(tree, node, &found.rules) {
            tree.parent(node)
                .and_then(|p| tree.parent(p))
                .unwrap_or(node)
        } else {
            node
        };
        let _ = cx.fix(
            at,
            "Directive 'ktlint-disable' is deprecated. Replace with @Suppress annotation",
            |tree| {
                insert_suppression(tree, origin, &ids, force_file);
                match tree.next_leaf(node) {
                    Some(next) if kind != EOL_COMMENT && tree.is_white_space_with_newline(next) => {
                        tree.remove(next);
                    }
                    _ => remove_preceding_space(tree, node),
                }
                tree.remove(node);
            },
        );
    }
}

impl Rule for KtlintSuppression {
    fn interests(&self) -> KindSet {
        KindSet::new(&[STRING_TEMPLATE, EOL_COMMENT, BLOCK_COMMENT])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        if cx.tree().kind(node) == STRING_TEMPLATE {
            self.qualify_annotation_id(node, cx);
        } else if cx.tree().parent(node).is_some() {
            self.migrate_directive(node, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn a_directive_on_a_locked_line_stays() {
        let source =
            "val a = 1 // ktlint-disable max-line-length\n\nval b = 2 /* ktlint-enable */\n";
        assert_eq!(
            format_line(ENTRY, source, 3),
            "val a = 1 // ktlint-disable max-line-length\n\nval b = 2\n"
        );
    }

    #[test]
    fn an_enable_stays_while_its_block_directive_does() {
        let source = "/* ktlint-disable max-line-length */\nval a = 1\n/* ktlint-enable max-line-length */\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
    }

    #[test]
    fn suppression_ids_are_qualified() {
        assert_eq!(suppression_id("\"ktlint:foo\""), "\"ktlint:standard:foo\"");
        assert_eq!(
            suppression_id("ktlint:experimental:foo"),
            "\"ktlint:standard:foo\""
        );
        assert_eq!(disabled_ids(""), [ALL_RULES_ID]);
        assert!(disabled_ids(" unknown-rule").is_empty());
    }
}
