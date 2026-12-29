//! ktlint's `import-ordering`.

use super::import_layout::{self, Entry, ImportPath};
use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("import-ordering"),
    create: || Box::new(ImportOrdering::default()),
};

#[derive(Default)]
struct ImportOrdering {
    layout: Vec<Entry>,
}

fn message(layout: &[Entry]) -> &'static str {
    if layout == import_layout::parse("idea") {
        "Imports must be ordered in lexicographic order without any empty lines in-between with \
         \"java\", \"javax\", \"kotlin\" and aliases in the end"
    } else if layout == import_layout::parse("ascii") {
        "Imports must be ordered in lexicographic order without any empty lines in-between"
    } else {
        "Imports must be ordered according to the pattern specified in .editorconfig"
    }
}

/// The wanted list: imports in order, `None` where a blank line goes.
fn sorted_with_blank_lines(
    tree: &Tree,
    layout: &[Entry],
    imports: &[NodeId],
) -> Vec<Option<NodeId>> {
    let mut keyed: Vec<(Option<usize>, String, NodeId)> = imports
        .iter()
        .filter_map(|&node| {
            let path: ImportPath = import_layout::import_path(tree, node)?;
            Some((
                import_layout::index_of(layout, &path),
                path.sort_text(),
                node,
            ))
        })
        .collect();
    keyed.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    let mut result = Vec::new();
    let mut previous: Option<Option<usize>> = None;
    for (index, _, node) in keyed {
        if let Some(previous) = previous {
            let from = previous.map_or(0, |i| i + 1);
            let blank = (from..index.unwrap_or(0)).any(|i| layout[i] == Entry::BlankLine);
            if blank {
                result.push(None);
            }
        }
        result.push(Some(node));
        previous = Some(index);
    }
    result
}

fn rebuild(tree: &mut Tree, list: NodeId, wanted: &[Option<NodeId>]) {
    let old: Vec<NodeId> = tree.children(list).collect();
    for child in old {
        tree.remove(child);
    }
    let mut after_import = false;
    for &item in wanted {
        match item {
            Some(node) => {
                if after_import {
                    let newline = tree.new_leaf(WHITE_SPACE, "\n");
                    tree.insert(list, newline, None);
                }
                tree.insert(list, node, None);
                after_import = true;
            }
            None => {
                let blank = tree.new_leaf(WHITE_SPACE, "\n\n");
                tree.insert(list, blank, None);
                after_import = false;
            }
        }
    }
}

impl Rule for ImportOrdering {
    fn interests(&self) -> KindSet {
        KindSet::new(&[IMPORT_LIST])
    }

    fn before_first_node(&mut self, cx: &mut RuleContext<'_>) {
        self.layout = import_layout::parse(&cx.config().imports_layout);
    }

    fn before_children(&mut self, list: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let children: Vec<NodeId> = tree.children(list).collect();
        if children.is_empty() {
            return;
        }
        // Imports and the blank lines between them, without duplicates.
        let mut kept: Vec<NodeId> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        let mut duplicates: Vec<(usize, String)> = Vec::new();
        for &child in &children {
            if tree.is_white_space(child) && tree.text(child).matches('\n').count() > 1 {
                kept.push(child);
            } else if tree.kind(child) == IMPORT_DIRECTIVE {
                let text = tree.text(child).into_owned();
                if seen.contains(&text) {
                    duplicates.push((tree.start_offset(child), text));
                } else {
                    seen.push(text);
                    kept.push(child);
                }
            }
        }
        let has_comments = children
            .iter()
            .any(|&n| matches!(tree.kind(n), BLOCK_COMMENT | EOL_COMMENT));
        let wanted = sorted_with_blank_lines(tree, &self.layout, &kept);
        if wanted.is_empty() {
            return;
        }
        let same = kept.len() == wanted.len()
            && kept.iter().zip(&wanted).all(|(&actual, &item)| match item {
                Some(node) => actual == node,
                None => tree.is_white_space(actual) && tree.text(actual) == "\n\n",
            });
        let custom = self.layout != import_layout::parse("idea")
            && self.layout != import_layout::parse("ascii");
        let extra_space = !custom
            && children
                .iter()
                .any(|&n| tree.is_white_space_without_newline(n));
        if has_comments {
            return;
        }
        let at = tree.start_offset(list);
        if !same || extra_space {
            let message = message(&self.layout);
            let _ = cx.fix(at, message, |tree| rebuild(tree, list, &wanted));
        } else if let Some((at, text)) = duplicates.first() {
            let message = format!("Duplicate '{text}' found");
            let _ = cx.fix(*at, message, |tree| rebuild(tree, list, &wanted));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn reordering_locked_imports_is_skipped() {
        let source = "import c.C\nimport b.B\nimport a.A\n";
        assert_eq!(format_line(ENTRY, source, 3), source);
    }

    #[test]
    fn a_changed_import_moves_past_a_locked_one() {
        let source = "import b.B\nimport a.A\n";
        assert_eq!(format_line(ENTRY, source, 2), "import a.A\nimport b.B\n");
    }
}
