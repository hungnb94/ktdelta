//! ktlint's `PatternEntry` and `ImportSorter`.

use crate::syntax::SyntaxKind::*;
use crate::syntax::{NodeId, Tree};

const IDEA_LAYOUT: &str = "*,java.**,javax.**,kotlin.**,^";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Entry {
    BlankLine,
    AllOther,
    AllOtherAliases,
    Package {
        name: String,
        with_subpackages: bool,
        has_alias: bool,
    },
}

/// What an import directive imports.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ImportPath {
    /// The qualified name without backticks.
    pub(super) name: String,
    pub(super) all_under: bool,
    pub(super) alias: Option<String>,
}

impl ImportPath {
    pub(super) fn path(&self) -> String {
        if self.all_under {
            format!("{}.*", self.name)
        } else {
            self.name.clone()
        }
    }

    /// The text imports are sorted by.
    pub(super) fn sort_text(&self) -> String {
        match &self.alias {
            Some(alias) => format!("{} as {alias}", self.path()),
            None => self.path(),
        }
    }
}

/// The dotted name in `node`, without backticks, comments and spaces.
pub(super) fn qualified_name(tree: &Tree, node: NodeId) -> String {
    tree.descendants(node)
        .filter(|&n| tree.is_leaf(n) && !tree.is_white_space(n) && !tree.is_part_of_comment(n))
        .map(|n| tree.text(n).replace('`', ""))
        .collect()
}

pub(super) fn import_path(tree: &Tree, directive: NodeId) -> Option<ImportPath> {
    let name = tree.children(directive).find(|&n| {
        matches!(
            tree.kind(n),
            DOT_QUALIFIED_EXPRESSION | REFERENCE_EXPRESSION
        )
    })?;
    Some(ImportPath {
        name: qualified_name(tree, name),
        all_under: tree.child_of_kind(directive, MUL).is_some(),
        alias: tree
            .child_of_kind(directive, IMPORT_ALIAS)
            .and_then(|alias| tree.child_of_kind(alias, IDENTIFIER))
            .map(|n| tree.text(n).replace('`', "")),
    })
}

fn entry(text: &str) -> Entry {
    if text == "|" {
        return Entry::BlankLine;
    }
    let (has_alias, text) = match text.strip_prefix('^') {
        Some(rest) => (true, rest.trim()),
        None => (false, text),
    };
    let (with_subpackages, text) = match text.strip_suffix("**") {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    if text == "*" || (text.is_empty() && with_subpackages && !has_alias) {
        Entry::AllOther
    } else if text.is_empty() && has_alias {
        Entry::AllOtherAliases
    } else {
        Entry::Package {
            name: text
                .strip_suffix(".*")
                .unwrap_or(text)
                .trim_end_matches('.')
                .to_string(),
            with_subpackages,
            has_alias,
        }
    }
}

fn parse_entries(layout: &str) -> Option<Vec<Entry>> {
    let parts: Vec<&str> = layout.split(',').map(str::trim).collect();
    let blank_edge = parts.first() == Some(&"|") || parts.last() == Some(&"|");
    if blank_edge || !parts.contains(&"*") {
        return None;
    }
    Some(parts.into_iter().map(entry).collect())
}

/// The entries of `ij_kotlin_imports_layout`; an invalid value means the
/// default layout.
pub(super) fn parse(layout: &str) -> Vec<Entry> {
    let layout = match layout {
        "idea" => IDEA_LAYOUT,
        "ascii" => "*",
        other => other,
    };
    parse_entries(layout)
        .or_else(|| parse_entries(IDEA_LAYOUT))
        .unwrap_or_default()
}

impl Entry {
    fn has_alias(&self) -> bool {
        match self {
            Entry::AllOtherAliases => true,
            Entry::Package { has_alias, .. } => *has_alias,
            _ => false,
        }
    }

    fn matches(&self, path: &str) -> bool {
        match self {
            Entry::AllOther | Entry::AllOtherAliases => true,
            Entry::BlankLine => false,
            Entry::Package {
                name,
                with_subpackages,
                ..
            } => path.strip_prefix(name.as_str()).is_some_and(|rest| {
                rest.is_empty() || (*with_subpackages && rest.starts_with('.'))
            }),
        }
    }

    fn is_better_than(&self, best: Option<&Entry>, import: &ImportPath) -> bool {
        if self.has_alias() != import.alias.is_some() || !self.matches(&import.path()) {
            return false;
        }
        let Some(best) = best else {
            return true;
        };
        if best.has_alias() != self.has_alias() || *self == Entry::AllOther {
            return false;
        }
        if *best == Entry::AllOther {
            return true;
        }
        let describe = |entry: &Entry| match entry {
            Entry::Package {
                name,
                with_subpackages,
                ..
            } => (*with_subpackages, name.matches('.').count()),
            _ => (true, 0),
        };
        let (best_wide, best_depth) = describe(best);
        let (wide, depth) = describe(self);
        if best_wide != wide {
            !wide
        } else {
            best_depth < depth
        }
    }
}

/// The position of the layout entry `import` belongs to.
pub(super) fn index_of(layout: &[Entry], import: &ImportPath) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (index, entry) in layout.iter().enumerate() {
        if entry.is_better_than(best.map(|i| &layout[i]), import) {
            best = Some(index);
        }
    }
    if best.is_none() && import.alias.is_some() && !layout.contains(&Entry::AllOtherAliases) {
        return layout.iter().position(|e| *e == Entry::AllOther);
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_idea_layout_puts_java_and_aliases_last() {
        let layout = parse(IDEA_LAYOUT);
        let import = |name: &str, alias: Option<&str>| ImportPath {
            name: name.to_string(),
            all_under: false,
            alias: alias.map(str::to_string),
        };
        assert_eq!(index_of(&layout, &import("a.B", None)), Some(0));
        assert_eq!(index_of(&layout, &import("java.util.List", None)), Some(1));
        assert_eq!(index_of(&layout, &import("a.B", Some("C"))), Some(4));
    }
}
