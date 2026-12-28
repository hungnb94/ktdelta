//! The node helpers rules share, ported from ktlint's `ASTNodeExtension.kt`.

use super::SyntaxKind::{self, *};
use super::token_sets::{COMMENTS, DECLARATION_TYPES};
use super::{KindSet, NodeId, Tree};

const ANNOTATED: KindSet = KindSet::new(&[
    FILE,
    CLASS,
    OBJECT_DECLARATION,
    FUN,
    PROPERTY,
    TYPEALIAS,
    SECONDARY_CONSTRUCTOR,
    PRIMARY_CONSTRUCTOR,
    VALUE_PARAMETER,
    TYPE_PARAMETER,
    TYPE_REFERENCE,
    DESTRUCTURING_DECLARATION,
    DESTRUCTURING_DECLARATION_ENTRY,
    ENUM_ENTRY,
    PROPERTY_ACCESSOR,
    CLASS_INITIALIZER,
    ANNOTATED_EXPRESSION,
]);

/// Length as ktlint counts it, in UTF-16 units.
pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Whether the Kotlin PSI class of `kind` is a `KtDeclaration`.
pub fn is_kt_declaration(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        CLASS
            | OBJECT_DECLARATION
            | FUN
            | PROPERTY
            | TYPEALIAS
            | ENUM_ENTRY
            | CLASS_INITIALIZER
            | SECONDARY_CONSTRUCTOR
            | PRIMARY_CONSTRUCTOR
            | PROPERTY_ACCESSOR
            | DESTRUCTURING_DECLARATION
            | DESTRUCTURING_DECLARATION_ENTRY
            | VALUE_PARAMETER
            | TYPE_PARAMETER
            | FUNCTION_LITERAL
    )
}

/// Whether the Kotlin PSI class of `kind` is a `KtExpression`, which includes
/// every declaration.
pub fn is_kt_expression(kind: SyntaxKind) -> bool {
    is_kt_declaration(kind)
        || matches!(
            kind,
            REFERENCE_EXPRESSION
                | ENUM_ENTRY_SUPERCLASS_REFERENCE_EXPRESSION
                | OPERATION_REFERENCE
                | NULL
                | BOOLEAN_CONSTANT
                | FLOAT_CONSTANT
                | CHARACTER_CONSTANT
                | INTEGER_CONSTANT
                | STRING_TEMPLATE
                | BINARY_EXPRESSION
                | BINARY_WITH_TYPE
                | IS_EXPRESSION
                | PREFIX_EXPRESSION
                | POSTFIX_EXPRESSION
                | CALL_EXPRESSION
                | DOT_QUALIFIED_EXPRESSION
                | SAFE_ACCESS_EXPRESSION
                | ARRAY_ACCESS_EXPRESSION
                | CALLABLE_REFERENCE_EXPRESSION
                | CLASS_LITERAL_EXPRESSION
                | COLLECTION_LITERAL_EXPRESSION
                | PARENTHESIZED
                | RETURN
                | THROW
                | CONTINUE
                | BREAK
                | IF
                | WHEN
                | TRY
                | FOR
                | WHILE
                | DO_WHILE
                | LAMBDA_EXPRESSION
                | ANNOTATED_EXPRESSION
                | LABELED_EXPRESSION
                | THIS_EXPRESSION
                | SUPER_EXPRESSION
                | OBJECT_LITERAL
                | BLOCK
        )
}

impl Tree {
    pub fn is_kind(&self, node: Option<NodeId>, kind: SyntaxKind) -> bool {
        node.is_some_and(|n| self.kind(n) == kind)
    }

    /// Whether `node` exists and is whitespace holding a line break.
    pub fn is_newline_space(&self, node: Option<NodeId>) -> bool {
        node.is_some_and(|n| self.is_white_space_with_newline(n))
    }

    /// Whether `node` exists and is whitespace within one line.
    pub fn is_inline_space(&self, node: Option<NodeId>) -> bool {
        node.is_some_and(|n| self.is_white_space_without_newline(n))
    }

    /// The siblings after `node`, nearest first.
    pub fn next_siblings(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self.next_sibling(node), move |&n| self.next_sibling(n))
    }

    /// The siblings before `node`, nearest first.
    pub fn prev_siblings(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self.prev_sibling(node), move |&n| self.prev_sibling(n))
    }

    pub fn parent_kind(&self, node: NodeId) -> Option<SyntaxKind> {
        self.parent(node).map(|parent| self.kind(parent))
    }

    pub fn is_white_space(&self, node: NodeId) -> bool {
        self.kind(node) == WHITE_SPACE
    }

    pub fn text_contains(&self, node: NodeId, c: char) -> bool {
        self.descendants(node)
            .any(|n| self.is_leaf(n) && self.leaf_text(n).contains(c))
    }

    pub fn is_white_space_with_newline(&self, node: NodeId) -> bool {
        self.is_white_space(node) && self.text_contains(node, '\n')
    }

    pub fn is_white_space_without_newline(&self, node: NodeId) -> bool {
        self.is_white_space(node) && !self.text_contains(node, '\n')
    }

    pub fn is_part_of_comment(&self, node: NodeId) -> bool {
        self.is_part_of_any(node, &COMMENTS)
    }

    pub fn is_code(&self, node: NodeId) -> bool {
        !self.is_white_space(node) && !self.is_part_of_comment(node)
    }

    pub fn is_declaration(&self, node: NodeId) -> bool {
        DECLARATION_TYPES.contains(self.kind(node))
    }

    pub fn is_annotated(&self, node: NodeId) -> bool {
        ANNOTATED.contains(self.kind(node))
    }

    pub fn is_val_or_var_keyword(&self, node: NodeId) -> bool {
        matches!(self.kind(node), VAL_KEYWORD | VAR_KEYWORD | VARARG_KEYWORD)
    }

    /// The nearest parent of `node` with this kind.
    pub fn find_parent(&self, node: NodeId, kind: SyntaxKind) -> Option<NodeId> {
        self.ancestors(node).find(|&n| self.kind(n) == kind)
    }

    pub fn is_part_of(&self, node: NodeId, kind: SyntaxKind) -> bool {
        self.kind(node) == kind || self.find_parent(node, kind).is_some()
    }

    pub fn is_part_of_any(&self, node: NodeId, kinds: &KindSet) -> bool {
        kinds.contains(self.kind(node))
            || self.ancestors(node).any(|n| kinds.contains(self.kind(n)))
    }

    pub fn is_part_of_string(&self, node: NodeId) -> bool {
        self.find_parent(node, STRING_TEMPLATE).is_some()
    }

    pub fn has_modifier(&self, node: NodeId, modifier: SyntaxKind) -> bool {
        self.child_of_kind(node, MODIFIER_LIST)
            .is_some_and(|list| self.child_of_kind(list, modifier).is_some())
    }

    /// The first node with this kind in `node` or below it.
    pub fn find_descendant(&self, node: NodeId, kind: SyntaxKind) -> Option<NodeId> {
        self.descendants(node).find(|&n| self.kind(n) == kind)
    }

    pub fn prev_leaf_where(
        &self,
        node: NodeId,
        predicate: impl Fn(NodeId) -> bool,
    ) -> Option<NodeId> {
        self.leaves_backward(node).find(|&n| predicate(n))
    }

    pub fn next_leaf_where(
        &self,
        node: NodeId,
        predicate: impl Fn(NodeId) -> bool,
    ) -> Option<NodeId> {
        self.leaves_forward(node).find(|&n| predicate(n))
    }

    /// The non-empty leaves after `node`.
    pub fn leaves_forward(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self.next_leaf(node), move |&n| self.next_leaf(n))
    }

    /// The non-empty leaves before `node`, nearest first.
    pub fn leaves_backward(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self.prev_leaf(node), move |&n| self.prev_leaf(n))
    }

    pub fn prev_code_leaf(&self, node: NodeId) -> Option<NodeId> {
        self.prev_leaf_where(node, |n| self.is_code(n))
    }

    pub fn next_code_leaf(&self, node: NodeId) -> Option<NodeId> {
        self.next_leaf_where(node, |n| self.is_code(n))
    }

    pub fn prev_code_sibling(&self, node: NodeId) -> Option<NodeId> {
        std::iter::successors(self.prev_sibling(node), move |&n| self.prev_sibling(n))
            .find(|&n| self.is_code(n))
    }

    pub fn next_code_sibling(&self, node: NodeId) -> Option<NodeId> {
        std::iter::successors(self.next_sibling(node), move |&n| self.next_sibling(n))
            .find(|&n| self.is_code(n))
    }

    pub fn is_after_code_sibling(&self, node: NodeId, kind: SyntaxKind) -> bool {
        self.prev_code_sibling(node)
            .is_some_and(|n| self.kind(n) == kind)
    }

    pub fn is_before_code_sibling(&self, node: NodeId, kind: SyntaxKind) -> bool {
        self.next_code_sibling(node)
            .is_some_and(|n| self.kind(n) == kind)
    }

    pub fn is_between_code_siblings(
        &self,
        node: NodeId,
        after: SyntaxKind,
        before: SyntaxKind,
    ) -> bool {
        self.is_after_code_sibling(node, after) && self.is_before_code_sibling(node, before)
    }

    /// The leaves from the first leaf of `from` to the last leaf of `to`.
    pub fn leaves_in_closed_range(&self, from: NodeId, to: NodeId) -> Vec<NodeId> {
        let first = self.first_leaf_or_self(from);
        let stop = self.last_leaf_or_self(to);
        let mut leaves = Vec::new();
        for leaf in std::iter::once(first).chain(self.leaves_forward(first)) {
            leaves.push(leaf);
            if leaf == stop {
                break;
            }
        }
        leaves
    }

    /// The leaves strictly between `from` and `to`.
    pub fn leaves_in_open_range(&self, from: NodeId, to: NodeId) -> Vec<NodeId> {
        let stop = self.first_leaf_or_self(to);
        self.leaves_forward(self.last_leaf_or_self(from))
            .take_while(|&leaf| leaf != stop)
            .collect()
    }

    pub fn has_newline_in_closed_range(&self, from: NodeId, to: NodeId) -> bool {
        self.leaves_in_closed_range(from, to)
            .into_iter()
            .any(|leaf| self.text_contains(leaf, '\n'))
    }

    pub fn has_newline_in_open_range(&self, from: NodeId, to: NodeId) -> bool {
        self.leaves_in_open_range(from, to)
            .into_iter()
            .any(|leaf| self.text_contains(leaf, '\n'))
    }

    fn indent_of(&self, node: NodeId) -> String {
        self.prev_leaf_where(node, |n| self.is_white_space_with_newline(n))
            .map(|space| {
                let text = self.leaf_text(space);
                text.rsplit('\n').next().unwrap_or(text).to_string()
            })
            .unwrap_or_default()
    }

    /// The indent of the line of `node`, starting with a newline.
    pub fn indent(&self, node: NodeId) -> String {
        format!("\n{}", self.indent_of(node))
    }

    pub fn indent_without_newline(&self, node: NodeId) -> String {
        self.indent_of(node)
    }

    /// The 1-based column of `node`.
    pub fn column(&self, node: NodeId) -> usize {
        let mut width = 0;
        for leaf in self.leaves_backward(node) {
            let text = self.leaf_text(leaf);
            if matches!(self.kind(leaf), WHITE_SPACE | REGULAR_STRING_PART)
                && let Some(newline) = text.rfind('\n')
            {
                width += utf16_len(&text[newline + 1..]);
                break;
            }
            width += utf16_len(text);
        }
        width + 1
    }

    /// The leaves of the line of `node`, starting with the leaf that holds the
    /// preceding newline.
    pub fn leaves_on_line(&self, node: NodeId) -> Vec<NodeId> {
        let first = self
            .prev_leaf_where(node, |n| {
                (self.text_contains(n, '\n') && !self.is_part_of_comment(n))
                    || self.prev_leaf(n).is_none()
            })
            .unwrap_or(node);
        let last = self
            .next_leaf_where(node, |n| self.text_contains(n, '\n'))
            .and_then(|n| self.prev_leaf(n));
        let mut leaves = Vec::new();
        for leaf in std::iter::once(first).chain(self.leaves_forward(first)) {
            if last.is_some() && self.prev_leaf(leaf) == last {
                break;
            }
            leaves.push(leaf);
        }
        leaves
    }

    /// The length of the line made of `leaves`, as returned by
    /// `leaves_on_line`.
    pub fn line_length(&self, leaves: &[NodeId]) -> usize {
        let line: String = leaves.iter().map(|&leaf| self.text(leaf)).collect();
        let line = line.trim_start_matches('\n');
        utf16_len(line.split('\n').next().unwrap_or(line))
    }
}

#[cfg(test)]
mod tests {
    use super::super::TreeBuilder;
    use super::*;

    #[test]
    fn indent_column_and_line_length() {
        let mut builder = TreeBuilder::new("{\n    é = b // c\n}".to_string(), FILE);
        for (kind, len) in [
            (LBRACE, 1),
            (WHITE_SPACE, 5),
            (IDENTIFIER, 2),
            (WHITE_SPACE, 1),
            (EQ, 1),
            (WHITE_SPACE, 1),
            (IDENTIFIER, 1),
            (WHITE_SPACE, 1),
            (EOL_COMMENT, 4),
            (WHITE_SPACE, 1),
            (RBRACE, 1),
        ] {
            builder.token(kind, len);
        }
        let tree = builder.build();
        let eq = tree.children(tree.root()).nth(4).unwrap();
        assert_eq!(tree.indent(eq), "\n    ");
        assert_eq!(tree.column(eq), 7);
        assert_eq!(tree.line_length(&tree.leaves_on_line(eq)), 14);
        assert_eq!(tree.next_code_leaf(eq).map(|n| tree.text_len(n)), Some(1));
    }
}
