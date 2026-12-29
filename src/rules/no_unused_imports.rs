//! ktlint's `no-unused-imports`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use std::collections::HashSet;

use super::import_layout::{self, ImportPath};
use crate::engine::Outcome;
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("no-unused-imports")
        .only_when_enabled_explicitly()
        .ignores_suppressions(),
    create: || Box::new(NoUnusedImports::default()),
};

/// Functions that are called without their name.
const OPERATORS: &[&str] = &[
    "unaryPlus",
    "unaryMinus",
    "not",
    "inc",
    "dec",
    "plus",
    "minus",
    "times",
    "div",
    "rem",
    "mod",
    "rangeTo",
    "rangeUntil",
    "contains",
    "get",
    "set",
    "invoke",
    "assign",
    "plusAssign",
    "minusAssign",
    "timesAssign",
    "divAssign",
    "modAssign",
    "equals",
    "compareTo",
    "iterator",
    "getValue",
    "setValue",
];

#[derive(Default)]
struct NoUnusedImports {
    references: HashSet<String>,
    /// References not reached through a qualifier.
    direct: HashSet<String>,
    parent_expressions: Vec<String>,
    imports: Vec<(ImportPath, NodeId)>,
    package: String,
    has_delegate: bool,
}

fn before_last_parenthesis(text: &str) -> &str {
    text.rfind('(').map_or(text, |at| &text[..at])
}

fn is_component(name: &str) -> bool {
    name.strip_prefix("component")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether `node`, or the call it names, is the selector of a qualified
/// expression.
fn is_selector(tree: &Tree, node: NodeId) -> bool {
    let subject = tree
        .parent(node)
        .filter(|&p| tree.kind(p) == CALL_EXPRESSION)
        .unwrap_or(node);
    tree.parent(subject).is_some_and(|parent| {
        tree.kind(parent) == DOT_QUALIFIED_EXPRESSION
            && tree
                .child_of_kind(parent, DOT)
                .and_then(|dot| tree.next_code_sibling(dot))
                == Some(subject)
    })
}

fn remove_newline_space(tree: &mut Tree, node: Option<NodeId>) {
    if let Some(space) = node
        && tree.is_white_space_with_newline(space)
    {
        tree.remove(space);
    }
}

/// Deletes as IntelliJ's PSI does, which leaves one of the two whitespaces that
/// would become adjacent: the one with more blank lines, or their join.
fn delete_import(tree: &mut Tree, import: NodeId) {
    let before = tree.prev_leaf(import);
    let after = tree.next_leaf(tree.last_leaf_or_self(import));
    tree.remove(import);
    let (Some(before), Some(after)) = (before, after) else {
        return;
    };
    if !tree.is_white_space(before) || !tree.is_white_space(after) {
        return;
    }
    let blank_lines = |node| tree.text(node).matches('\n').count().saturating_sub(1);
    match (blank_lines(before), blank_lines(after)) {
        (0, 0) => {
            let joined = format!("{}{}", tree.text(before), tree.text(after));
            tree.replace_text(before, &joined);
            tree.remove(after);
        }
        (left, right) if left < right => tree.remove(before),
        _ => tree.remove(after),
    }
}

/// Removes an import made redundant by the import of its parent.
fn remove_static_import(tree: &mut Tree, import: NodeId) {
    let parent = tree.parent(import);
    let neighbour = if parent.and_then(|p| tree.first_child(p)) == Some(import) {
        tree.next_sibling(import)
    } else if parent.and_then(|p| tree.last_child(p)) == Some(import) {
        tree.prev_sibling(import)
    } else {
        tree.next_leaf(tree.last_leaf_or_self(import))
    };
    remove_newline_space(tree, neighbour);
    tree.remove(import);
}

fn remove_unused_import(tree: &mut Tree, import: NodeId) {
    match tree.next_sibling(import) {
        None => {
            let last = tree.last_leaf_or_self(import);
            if let Some(space) = tree.next_leaf(last)
                && tree.is_white_space_with_newline(space)
            {
                if tree.prev_leaf(import).is_none() {
                    tree.remove(space);
                } else {
                    let rest = tree
                        .text(space)
                        .split_once('\n')
                        .map(|(_, rest)| rest.to_string());
                    if let Some(rest) = rest.filter(|r| !r.trim().is_empty()) {
                        tree.replace_text(space, &rest);
                    }
                }
            }
        }
        Some(next) => remove_newline_space(tree, Some(next)),
    }
    delete_import(tree, import);
}

impl NoUnusedImports {
    fn add_reference(&mut self, name: &str, selector: bool) {
        self.references.insert(name.to_string());
        if !selector {
            self.direct.insert(name.to_string());
        }
    }

    /// Notes `Parent.member(` calls whose parent and member are both imported.
    fn note_static_call(&mut self, tree: &Tree, node: NodeId) {
        let text = tree.text(node);
        if !text
            .rsplit('.')
            .next()
            .is_some_and(|last| last.contains('('))
        {
            return;
        }
        let call = before_last_parenthesis(&text);
        if !call.is_empty() && !call.starts_with(|c: char| c.is_ascii_uppercase()) {
            return;
        }
        let suffix = format!(".{call}");
        let shared = self.imports.iter().any(|(path, _)| {
            let path = path.path();
            if !path.ends_with(&suffix) {
                return false;
            }
            let prefix = path.find(call).map_or(path.as_str(), |at| &path[..at]);
            self.imports
                .iter()
                .filter(|(other, _)| other.path().starts_with(prefix))
                .count()
                > 1
        });
        if shared {
            self.parent_expressions.push(call.to_string());
        }
    }

    fn is_unused(&self, path: &ImportPath) -> bool {
        let full = path.path();
        let same_package = path.alias.is_none()
            && (self.package.is_empty() || full.starts_with(&format!("{}.", self.package)))
            && full
                .get(self.package.len() + 1..)
                .is_some_and(|rest| !rest.contains('.'));
        if same_package {
            return false;
        }
        let name = match &path.alias {
            Some(alias) => alias.as_str(),
            None if path.all_under => return false,
            None => path.name.rsplit('.').next().unwrap_or(&path.name),
        };
        let valid = self
            .imports
            .iter()
            .any(|(other, _)| other.path().contains(&full));
        (!self.references.contains(name) || !valid)
            && !OPERATORS.contains(&name)
            && !is_component(name)
            && !(full.ends_with(".provideDelegate") && self.has_delegate)
    }
}

impl Rule for NoUnusedImports {
    fn interests(&self) -> KindSet {
        KindSet::new(&[
            FILE,
            PACKAGE_DIRECTIVE,
            IMPORT_DIRECTIVE,
            DOT_QUALIFIED_EXPRESSION,
            KDOC_MARKDOWN_LINK,
            REFERENCE_EXPRESSION,
            OPERATION_REFERENCE,
            BY_KEYWORD,
        ])
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        match tree.kind(node) {
            PACKAGE_DIRECTIVE => {
                self.package = tree
                    .children(node)
                    .find(|&n| {
                        matches!(
                            tree.kind(n),
                            DOT_QUALIFIED_EXPRESSION | REFERENCE_EXPRESSION
                        )
                    })
                    .map(|n| import_layout::qualified_name(tree, n))
                    .unwrap_or_default();
            }
            IMPORT_DIRECTIVE => {
                let Some(path) = import_layout::import_path(tree, node) else {
                    return;
                };
                if self.imports.iter().any(|(other, _)| *other == path) {
                    let at = tree.start_offset(node);
                    let _ = cx.fix(at, "Unused import", |tree| delete_import(tree, node));
                } else {
                    self.imports.push((path, node));
                }
            }
            DOT_QUALIFIED_EXPRESSION => self.note_static_call(tree, node),
            KDOC_MARKDOWN_LINK => {
                let text = tree.text(node);
                let link = text.strip_prefix('[').and_then(|t| t.strip_suffix(']'));
                let link = link.unwrap_or(&text).replace('`', "");
                let link = link.trim();
                let first = link.split('.').next().unwrap_or(link);
                let last = link.rsplit('.').next().unwrap_or(link);
                self.add_reference(first, false);
                self.add_reference(last, false);
            }
            REFERENCE_EXPRESSION | OPERATION_REFERENCE => {
                if tree.is_part_of(node, IMPORT_DIRECTIVE) {
                    return;
                }
                if let Some(identifier) = tree.child_of_kind(node, IDENTIFIER) {
                    let name = tree.text(identifier).replace('`', "");
                    let selector = is_selector(tree, node);
                    self.add_reference(name.trim(), selector);
                }
            }
            BY_KEYWORD => self.has_delegate = true,
            _ => {}
        }
    }

    fn after_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        if cx.tree().kind(node) != FILE {
            return;
        }
        for parent in std::mem::take(&mut self.parent_expressions) {
            let suffix = format!(".{parent}");
            let redundant: Vec<NodeId> = self
                .imports
                .iter()
                .filter(|(path, _)| {
                    let path = path.path();
                    path.ends_with(&suffix)
                        && !self
                            .direct
                            .iter()
                            .any(|name| path.ends_with(&format!(".{name}")))
                })
                .map(|&(_, import)| import)
                .collect();
            for import in redundant {
                let at = cx.tree().start_offset(import);
                let outcome = cx.fix(at, "Unused import", |tree| {
                    remove_static_import(tree, import);
                });
                if outcome == Outcome::Fixed {
                    self.imports.retain(|&(_, other)| other != import);
                }
            }
        }
        let unused: Vec<NodeId> = self
            .imports
            .iter()
            .filter(|(path, _)| self.is_unused(path))
            .map(|&(_, import)| import)
            .collect();
        for import in unused {
            let at = cx.tree().start_offset(import);
            let _ = cx.fix(at, "Unused import", |tree| {
                remove_unused_import(tree, import)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ops::RangeInclusive;

    use super::*;
    use crate::editorconfig::Config;
    use crate::engine::run_format;

    fn format(source: &str, changed: usize) -> String {
        let properties = std::collections::HashMap::from([(
            "ktlint_standard_no-unused-imports".to_string(),
            "enabled".to_string(),
        )]);
        let config = Config::from_properties(&properties);
        run_format(
            &[ENTRY],
            source,
            &config,
            Some(&[RangeInclusive::new(changed, changed)]),
        )
        .unwrap()
        .output
    }

    #[test]
    fn a_locked_unused_import_stays() {
        let source = "import a.A\nimport b.B\n\nval c = 1\n";
        assert_eq!(format(source, 1), "import b.B\n\nval c = 1\n");
        assert_eq!(format(source, 4), source);
    }
}
