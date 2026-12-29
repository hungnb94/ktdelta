use crate::engine::{Rule, RuleContext, RuleEntry, RuleMeta, RunAfter};
use crate::syntax::SyntaxKind::*;
use crate::syntax::{IndentConfig, IndentStyle, KindSet, NodeId, Tree};

pub(super) const ENTRY: RuleEntry = RuleEntry {
    meta: RuleMeta::new("string-template-indent")
        .run_after(const { &[RunAfter::only_when_enabled("indent")] })
        .official_code_style_only(),
    create: || Box::new(StringTemplateIndent::default()),
};

const QUOTES: &str = "\"\"\"";

#[derive(Default)]
struct StringTemplateIndent {
    indent: IndentConfig,
}

fn has_newline_entry(tree: &Tree, template: NodeId) -> bool {
    tree.children(template)
        .any(|n| tree.kind(n) == LITERAL_STRING_TEMPLATE_ENTRY && tree.text(n) == "\n")
}

fn is_followed_by_trim_indent(tree: &Tree, template: NodeId) -> bool {
    tree.next_siblings(template)
        .find(|&n| tree.kind(n) != DOT)
        .is_some_and(|n| tree.kind(n) == CALL_EXPRESSION && tree.text(n) == "trimIndent()")
}

fn is_body_on_signature_line(tree: &Tree, template: NodeId) -> bool {
    tree.prev_code_leaf(template)
        .filter(|&n| tree.kind(n) == EQ && tree.parent_kind(n) == Some(FUN))
        .and_then(|n| tree.prev_code_leaf(n))
        .filter(|&n| tree.kind(n) == RPAR)
        .is_some_and(|n| tree.is_newline_space(tree.prev_leaf(n)))
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Splits `line` behind at most `length` bytes of its indent.
fn split_indent(line: &str, length: usize) -> (&str, &str) {
    let mut at = indent_of(line).min(length);
    while !line.is_char_boundary(at) {
        at -= 1;
    }
    line.split_at(at)
}

fn has_mixed_indentation(text: &str) -> bool {
    let lines: Vec<&str> = text
        .split('\n')
        .map(|line| line.strip_prefix(QUOTES).unwrap_or(line))
        .map(|line| line.strip_suffix(QUOTES).unwrap_or(line))
        .filter(|line| !line.trim().is_empty())
        .collect();
    let prefix = lines.iter().map(|line| indent_of(line)).min().unwrap_or(0);
    let mut characters = lines
        .iter()
        .flat_map(|line| split_indent(line, prefix).0.chars());
    let first = characters.next();
    characters.any(|c| Some(c) != first)
}

fn common_indent(text: &str) -> usize {
    text.split('\n')
        .filter(|line| !line.starts_with(QUOTES))
        .map(|line| line.strip_suffix(QUOTES).unwrap_or(line))
        .filter(|line| !line.trim().is_empty())
        .map(indent_of)
        .min()
        .unwrap_or(0)
}

fn fix_surrounding_lines(indent: &IndentConfig, template: NodeId, cx: &mut RuleContext<'_>) {
    let tree = cx.tree();
    let after_line_break = tree.is_newline_space(tree.prev_leaf(template));
    let after_return = tree
        .prev_code_leaf(template)
        .is_some_and(|n| tree.kind(n) == RETURN_KEYWORD);
    if !after_line_break
        && !after_return
        && !is_body_on_signature_line(tree, template)
        && let Some(parent) = tree.parent(template)
    {
        let text = indent.child_indent_of(tree, parent);
        let at = tree.start_offset(template);
        let message = "Expected newline before multiline string template";
        let _ = cx.fix(at, message, |tree| {
            tree.upsert_whitespace_before(template, &text);
        });
    }
    let tree = cx.tree();
    let Some(parent) = tree.parent(template) else {
        return;
    };
    let Some(next) = tree.next_leaf(tree.last_leaf_or_self(parent)) else {
        return;
    };
    let continues = tree.is_white_space_with_newline(next)
        || tree.kind(next) == COMMA
        || tree.parent_kind(next) == Some(DOT_QUALIFIED_EXPRESSION)
        || (tree.parent_kind(next) == Some(BINARY_EXPRESSION)
            && tree
                .next_sibling(next)
                .is_some_and(|n| tree.kind(n) == OPERATION_REFERENCE));
    if !continues {
        let text = indent.child_indent_of(tree, parent);
        let at = tree.start_offset(next);
        let message = "Expected newline after multiline string template";
        let _ = cx.fix(at, message, |tree| {
            tree.upsert_whitespace_before(next, &text);
        });
    }
}

impl StringTemplateIndent {
    /// The indent of the line of the opening quotes, one level deeper when they
    /// do not start it.
    fn margin(&self, tree: &Tree, template: NodeId) -> String {
        let line_break = tree.prev_leaf_where(template, |n| tree.is_white_space_with_newline(n));
        let text = line_break
            .map(|n| {
                tree.text(n)
                    .rsplit('\n')
                    .next()
                    .unwrap_or_default()
                    .to_string()
            })
            .unwrap_or_default();
        if tree.prev_leaf(template) == line_break {
            text
        } else {
            text + self.indent.indent()
        }
    }

    fn indent_lines(&self, template: NodeId, margin: &str, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let prefix = common_indent(&tree.text(template));
        let opening = tree
            .child_of_kind(template, OPEN_QUOTE)
            .and_then(|n| tree.next_leaf(n));
        if let Some(first) = opening.filter(|&n| !tree.text(n).trim().is_empty()) {
            let at = tree.end_offset(first);
            let message = "Missing newline after the opening quotes of the raw string literal";
            let _ = cx.fix(at, message, |tree| {
                let part = tree.new_leaf(REGULAR_STRING_PART, &format!("\n{margin}"));
                tree.insert_before(first, part);
            });
        }
        let children: Vec<NodeId> = cx.tree().children(template).collect();
        for child in children {
            self.indent_line(child, margin, prefix, cx);
        }
        let tree = cx.tree();
        if let Some(last) = tree
            .last_child(template)
            .and_then(|n| tree.prev_leaf(n))
            .filter(|&n| !tree.text(n).trim().is_empty())
        {
            let at = tree.end_offset(last);
            let message = "Missing newline before the closing quotes of the raw string literal";
            let _ = cx.fix(at, message, |tree| {
                let part = tree.new_leaf(REGULAR_STRING_PART, &format!("\n{margin}"));
                tree.insert_after(last, part);
            });
        }
    }

    fn indent_line(&self, child: NodeId, margin: &str, prefix: usize, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        let text = tree.text(child).into_owned();
        if tree.kind(child) == OPEN_QUOTE
            || text == "\n"
            || !tree.prev_leaf(child).is_some_and(|n| tree.text(n) == "\n")
        {
            return;
        }
        let before_closing_quote = text.trim().is_empty()
            && tree
                .next_code_sibling(child)
                .is_some_and(|n| tree.kind(n) == CLOSING_QUOTE);
        let (current, content) = if before_closing_quote {
            (text.as_str(), "")
        } else {
            split_indent(&text, prefix)
        };
        let expected = if before_closing_quote || prefix > 0 {
            margin
        } else {
            ""
        };
        let (wrong, description) = match self.indent.style {
            IndentStyle::Space => ('\t', "tab"),
            IndentStyle::Tab => (' ', "space"),
        };
        let replacement = format!("{expected}{content}");
        let first = tree.first_leaf_or_self(child);
        let is_quote = tree.kind(child) == CLOSING_QUOTE;
        if let Some(position) = current.find(wrong) {
            let at = tree.start_offset(child) + position;
            let message =
                format!("Unexpected '{description}' character(s) in margin of multiline string");
            let _ = cx.fix(at, message, |tree| tree.replace_text(first, &replacement));
        } else if current != expected {
            let at = tree.start_offset(child) + current.len();
            let _ = cx.fix(at, "Unexpected indent of raw string literal", |tree| {
                if is_quote {
                    let part = tree.new_leaf(REGULAR_STRING_PART, expected);
                    tree.insert_before(child, part);
                } else {
                    tree.replace_text(first, &replacement);
                }
            });
        }
    }
}

impl Rule for StringTemplateIndent {
    fn interests(&self) -> KindSet {
        KindSet::new(&[STRING_TEMPLATE])
    }

    fn before_first_node(&mut self, cx: &mut RuleContext<'_>) {
        self.indent = cx.config().indent_config();
    }

    fn before_children(&mut self, node: NodeId, cx: &mut RuleContext<'_>) {
        let tree = cx.tree();
        if self.indent.disabled()
            || tree.kind(node) != STRING_TEMPLATE
            || !has_newline_entry(tree, node)
            || !is_followed_by_trim_indent(tree, node)
        {
            return;
        }
        // Indenting only some lines of a string would change its value.
        cx.fix_together(|cx| {
            fix_surrounding_lines(&self.indent, node, cx);
            let tree = cx.tree();
            if has_mixed_indentation(&tree.text(node)) {
                return;
            }
            let margin = self.margin(tree, node);
            self.indent_lines(node, &margin, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::format_line;

    #[test]
    fn moving_the_quotes_off_a_locked_line_is_skipped() {
        let source = "val x = \"\"\"\n    a\n    \"\"\".trimIndent()\n\nval y = 1\n";
        assert_eq!(format_line(ENTRY, source, 5), source);
    }

    /// The rule runs only along with `indent`.
    fn format(source: &str, changed: std::ops::RangeInclusive<usize>) -> String {
        let rules = [crate::rules::indent::ENTRY, ENTRY];
        let config = crate::editorconfig::Config::default();
        crate::engine::run_format(&rules, source, &config, Some(&[changed]))
            .unwrap()
            .output
    }

    #[test]
    fn a_string_with_an_unchanged_line_to_indent_is_left_whole() {
        let source = "val x =\n    \"\"\"\n  a:\n    b\n    \"\"\".trimIndent()\n";
        for line in 1..=5 {
            assert_eq!(format(source, line..=line), source);
        }
    }

    #[test]
    fn a_string_whose_lines_are_all_changed_is_indented() {
        let source = "val x =\n    \"\"\"\n  a\n    \"\"\".trimIndent()\n";
        assert_eq!(
            format(source, 1..=4),
            "val x =\n    \"\"\"\n    a\n    \"\"\".trimIndent()\n"
        );
    }
}
