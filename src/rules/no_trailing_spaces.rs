//! ktlint's `no-trailing-spaces`.

use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("no-trailing-spaces"),
    create: || Box::new(NoTrailingSpaces),
};

struct NoTrailingSpaces;

/// `text` with the spaces in front of each newline removed.
fn trim_before_newlines(text: &str) -> String {
    let mut parts: Vec<&str> = text.split('\n').collect();
    let last = parts.len() - 1;
    for part in &mut parts[..last] {
        *part = part.trim_end_matches(' ');
    }
    parts.join("\n")
}

fn trim_kdoc_space(tree: &Tree, node: NodeId) -> Option<(usize, String)> {
    let text = tree.text(node);
    let first = text.find(" \n")?;
    let at = tree.start_offset(node) + text[..first].trim_end_matches(' ').len();
    Some((at, trim_before_newlines(&text)))
}

impl Rule for NoTrailingSpaces {
    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if tree.is_part_of(node, KDOC) {
            if tree.is_white_space(node)
                && let Some((at, new)) = trim_kdoc_space(tree, node)
            {
                let _ = cx.fix(at, "Trailing space(s)", |tree| {
                    tree.replace_text(node, &new)
                });
            }
            return;
        }
        if tree.is_code(node) {
            return;
        }
        let text = tree.text(node).into_owned();
        let lines: Vec<&str> = text.split('\n').collect();
        let keeps_last = tree.kind(node) != EOL_COMMENT && tree.next_leaf(node).is_some();
        let mut offset = tree.start_offset(node);
        let mut first_trailing = None;
        let trimmed: Vec<&str> = lines
            .iter()
            .enumerate()
            .map(|(index, &line)| {
                let indentation = keeps_last && index == lines.len() - 1;
                let new = if !indentation && line.ends_with(' ') {
                    let new = line.trim_end();
                    first_trailing.get_or_insert(offset + new.len());
                    new
                } else {
                    line
                };
                offset += line.len() + 1;
                new
            })
            .collect();
        if let Some(at) = first_trailing {
            let new = trimmed.join("\n");
            let _ = cx.fix(at, "Trailing space(s)", |tree| {
                tree.replace_text(node, &new)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn only_the_changed_line_is_fixed() {
        assert_eq!(
            format_line(ENTRY, "val a = 1 \nval b = 2 \n", 2),
            "val a = 1 \nval b = 2\n"
        );
    }
}
