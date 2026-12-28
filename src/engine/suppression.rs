//! `@Suppress` annotations and formatter tags, as ktlint's
//! `SuppressionLocator`.

use crate::editorconfig::Config;
use crate::syntax::SyntaxKind::*;
use crate::syntax::token_sets::COMMENTS;
use crate::syntax::{KindSet, NodeId, Tree};

const STANDARD_PREFIX: &str = "standard:";

struct Hint {
    start: usize,
    /// Inclusive.
    end: usize,
    /// Qualified rule ids; empty means every rule.
    rules: Vec<String>,
}

struct OpenTag {
    node: NodeId,
    rules: Vec<String>,
}

/// The suppressed ranges of one file, recomputed only after the tree changed.
pub struct Suppressions {
    revision: u64,
    hints: Vec<Hint>,
    formatter_tags: Option<(String, String)>,
}

impl Suppressions {
    pub fn new(config: &Config) -> Suppressions {
        Suppressions {
            revision: 0,
            hints: Vec::new(),
            formatter_tags: config.formatter_tags_enabled.then(|| {
                (
                    config.formatter_off_tag.clone(),
                    config.formatter_on_tag.clone(),
                )
            }),
        }
    }

    /// Whether the standard rule `rule` must not visit `node`.
    pub fn is_suppressed(&mut self, tree: &Tree, node: NodeId, rule: &str) -> bool {
        if self.revision != tree.revision() {
            self.revision = tree.revision();
            self.hints = self.find_hints(tree);
        }
        if self.hints.is_empty() || !tree.is_attached(node) {
            return false;
        }
        let offset = tree.start_offset(node);
        self.hints.iter().any(|hint| {
            (hint.start..=hint.end).contains(&offset)
                && (hint.rules.is_empty()
                    || hint
                        .rules
                        .iter()
                        .any(|id| id.strip_prefix(STANDARD_PREFIX) == Some(rule)))
        })
    }

    fn find_hints(&self, tree: &Tree) -> Vec<Hint> {
        const SOURCES: KindSet = COMMENTS.union(KindSet::new(&[ANNOTATION_ENTRY]));
        let mut hints = Vec::new();
        let mut open: Vec<OpenTag> = Vec::new();
        if !tree.summary(tree.root()).intersects(&SOURCES) {
            return hints;
        }
        for node in tree.descendants(tree.root()) {
            let kind = tree.kind(node);
            if kind == ANNOTATION_ENTRY {
                hints.extend(annotation_hint(tree, node));
            } else if COMMENTS.contains(kind)
                && let Some((off, on)) = &self.formatter_tags
            {
                let text = tree.text(node);
                let body = text.strip_prefix("//").unwrap_or(&text);
                let body = body.strip_prefix("/*").unwrap_or(body);
                let body = body.strip_suffix("*/").unwrap_or(body);
                let mut parts = body.trim().split(' ');
                let tag = parts.next().unwrap_or_default();
                if tag != off && tag != on {
                    continue;
                }
                let mut rules: Vec<String> = parts.map(str::to_string).collect();
                rules.sort();
                rules.dedup();
                if tag == off {
                    open.push(OpenTag { node, rules });
                } else if let Some(index) = open.iter().rposition(|t| t.rules == rules) {
                    let start = tree.start_offset(open.remove(index).node);
                    if let Some(end) = tree.start_offset(node).checked_sub(1) {
                        hints.push(Hint { start, end, rules });
                    }
                }
            }
        }
        hints.extend(open.into_iter().filter_map(|tag| unclosed_hint(tree, tag)));
        hints
    }
}

/// An unclosed tag lasts until the end of its block, or else its next sibling.
fn unclosed_hint(tree: &Tree, tag: OpenTag) -> Option<Hint> {
    let start = tree.start_offset(tag.node);
    let brace = tree
        .parent(tag.node)
        .and_then(|parent| tree.last_child(parent))
        .filter(|&last| tree.kind(last) == RBRACE);
    let end = match brace {
        Some(brace) => tree.start_offset(brace).checked_sub(1)?,
        None => tree.end_offset(tree.next_sibling(tag.node).unwrap_or(tag.node)),
    };
    Some(Hint {
        start,
        end,
        rules: tag.rules,
    })
}

fn annotation_hint(tree: &Tree, entry: NodeId) -> Option<Hint> {
    let name = tree
        .child_of_kind(entry, CONSTRUCTOR_CALLEE)
        .and_then(|callee| tree.child_of_kind(callee, TYPE_REFERENCE))?;
    if !matches!(&*tree.text(name), "Suppress" | "SuppressWarnings") {
        return None;
    }
    let mut rules = Vec::new();
    let mut all = false;
    for argument in tree
        .descendants(entry)
        .filter(|&n| tree.kind(n) == VALUE_ARGUMENT)
    {
        let text = tree.text(argument);
        let id = text
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .unwrap_or(&text);
        if id == "ktlint" {
            all = true;
        } else if let Some(rule) = id.strip_prefix("ktlint:") {
            if rule.contains(':') {
                rules.push(rule.to_string());
            } else {
                rules.push(format!("{STANDARD_PREFIX}{rule}"));
            }
        } else {
            rules.extend(
                aliased_rules(id)
                    .iter()
                    .map(|rule| format!("{STANDARD_PREFIX}{rule}")),
            );
        }
    }
    if rules.is_empty() && !all {
        return None;
    }
    if all {
        rules.clear();
    }
    let owner = tree.ancestors(entry).find(|&n| tree.is_annotated(n))?;
    let start = tree.start_offset(owner);
    Some(Hint {
        start,
        end: (start + tree.text_len(owner)).checked_sub(1)?,
        rules,
    })
}

/// The IntelliJ inspection names ktlint honours.
fn aliased_rules(inspection: &str) -> &'static [&'static str] {
    match inspection {
        "EnumEntryName" => &["enum-entry-name-case"],
        "RemoveCurlyBracesFromTemplate" => &["string-template"],
        "ClassName" => &["class-naming"],
        "FunctionName" => &["function-naming"],
        "LocalVariableName" => &["backing-property-naming"],
        "PackageName" => &["package-name"],
        "PropertyName" | "ObjectPropertyName" => &["property-naming", "backing-property-naming"],
        "ConstPropertyName" | "PrivatePropertyName" => &["property-naming"],
        "UnusedImport" => &["no-unused-imports"],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::parser::parse;

    /// Whether `rule` is suppressed on the property named `name`.
    fn suppressed(source: &str, config: &Config, name: &str, rule: &str) -> bool {
        let tree = parse(source).unwrap();
        let node = tree
            .descendants(tree.root())
            .find(|&n| tree.is_leaf(n) && tree.text(n) == name)
            .unwrap();
        Suppressions::new(config).is_suppressed(&tree, node, rule)
    }

    #[test]
    fn suppress_annotations_cover_their_owner() {
        let source =
            "@Suppress(\"ktlint:standard:indent\", \"PropertyName\")\nval a = 1\nval b = 2\n";
        let config = Config::default();
        assert!(suppressed(source, &config, "a", "indent"));
        assert!(suppressed(source, &config, "a", "property-naming"));
        assert!(!suppressed(source, &config, "a", "no-semi"));
        assert!(!suppressed(source, &config, "b", "indent"));
    }

    #[test]
    fn file_annotations_and_the_bare_id_cover_everything() {
        let source = "@file:Suppress(\"ktlint\")\n\nval a = 1\n";
        assert!(suppressed(source, &Config::default(), "a", "indent"));
    }

    #[test]
    fn formatter_tags_need_to_be_enabled() {
        let source = "val a = 1\n// @formatter:off\nval b = 2\n// @formatter:on\nval c = 3\n";
        assert!(!suppressed(source, &Config::default(), "b", "indent"));
        let properties =
            HashMap::from([("ij_formatter_tags_enabled".to_string(), "true".to_string())]);
        let config = Config::from_properties(&properties);
        assert!(suppressed(source, &config, "b", "indent"));
        assert!(!suppressed(source, &config, "a", "indent"));
        assert!(!suppressed(source, &config, "c", "indent"));
    }

    #[test]
    fn an_unclosed_tag_ends_with_its_block() {
        let source = "fun f() {\n    // @formatter:off\n    val a = 1\n}\nval b = 2\n";
        let properties =
            HashMap::from([("ij_formatter_tags_enabled".to_string(), "true".to_string())]);
        let config = Config::from_properties(&properties);
        assert!(suppressed(source, &config, "a", "indent"));
        assert!(!suppressed(source, &config, "b", "indent"));
    }
}
