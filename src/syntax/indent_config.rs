//! ktlint's `IndentConfig`.

use super::{NodeId, Tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndentStyle {
    Space,
    Tab,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndentConfig {
    pub style: IndentStyle,
    tab_width: usize,
    indent: String,
}

impl IndentConfig {
    /// A `tab_width` of zero or less disables indenting.
    pub fn new(style: IndentStyle, tab_width: i32) -> IndentConfig {
        let tab_width = usize::try_from(tab_width).unwrap_or(0);
        let indent = match style {
            _ if tab_width == 0 => String::new(),
            IndentStyle::Tab => "\t".to_string(),
            IndentStyle::Space => " ".repeat(tab_width),
        };
        IndentConfig {
            style,
            tab_width,
            indent,
        }
    }

    pub fn disabled(&self) -> bool {
        self.tab_width == 0
    }

    /// One level of indentation.
    pub fn indent(&self) -> &str {
        &self.indent
    }

    pub fn tab_width(&self) -> usize {
        self.tab_width
    }

    pub fn child_indent_of(&self, tree: &Tree, node: NodeId) -> String {
        tree.indent(node) + &self.indent
    }

    pub fn sibling_indent_of(&self, tree: &Tree, node: NodeId) -> String {
        self.parent_indent_of(tree, node) + &self.indent
    }

    pub fn parent_indent_of(&self, tree: &Tree, node: NodeId) -> String {
        tree.indent(tree.parent(node).unwrap_or(node))
    }

    /// The indent after the last newline of `text`, rewritten in this style.
    pub fn to_normalized_indent(&self, text: &str) -> String {
        match self.style {
            IndentStyle::Space => self.expand_tabs(after_last_newline(text)),
            IndentStyle::Tab => "\t".repeat(self.indent_level_from(text)),
        }
    }

    pub fn indent_level_from(&self, text: &str) -> usize {
        self.expand_tabs(after_last_newline(text))
            .len()
            .checked_div(self.tab_width)
            .unwrap_or(0)
    }

    pub fn contains_unexpected_indent_char(&self, indent: &str) -> bool {
        indent.contains(self.unexpected_indent_char())
    }

    pub fn index_of_first_unexpected_indent_char(&self, indent: &str) -> Option<usize> {
        indent.find(self.unexpected_indent_char())
    }

    pub fn unexpected_indent_char_description(&self) -> &'static str {
        match self.style {
            IndentStyle::Space => "tab",
            IndentStyle::Tab => "space",
        }
    }

    fn unexpected_indent_char(&self) -> char {
        match self.style {
            IndentStyle::Space => '\t',
            IndentStyle::Tab => ' ',
        }
    }

    fn expand_tabs(&self, indent: &str) -> String {
        indent.replace('\t', &" ".repeat(self.tab_width))
    }
}

impl Default for IndentConfig {
    fn default() -> IndentConfig {
        IndentConfig::new(IndentStyle::Space, 4)
    }
}

fn after_last_newline(text: &str) -> &str {
    text.rsplit('\n').next().unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_counts_levels() {
        let spaces = IndentConfig::new(IndentStyle::Space, 4);
        assert_eq!(spaces.to_normalized_indent("\n\t  "), "      ");
        assert_eq!(spaces.indent_level_from("\n        "), 2);
        let tabs = IndentConfig::new(IndentStyle::Tab, 4);
        assert_eq!(tabs.to_normalized_indent("\n        "), "\t\t");
        assert!(IndentConfig::new(IndentStyle::Space, -1).disabled());
    }
}
