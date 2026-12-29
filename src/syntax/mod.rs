mod ext;
mod indent_config;
mod journal;
pub mod kdoc;
mod kind;
pub mod lexer;
mod tree;

pub use ext::{is_kt_declaration, is_kt_expression, utf16_len};
pub use indent_config::{IndentConfig, IndentStyle};
pub use journal::{Mark, TextChange};
pub use kind::{KindSet, SyntaxKind, token_sets};
pub use tree::{NodeId, Tree, TreeBuilder};

#[cfg(test)]
mod tests {
    use super::SyntaxKind::*;
    use super::*;

    fn sample() -> Tree {
        let mut builder = TreeBuilder::new("a = b".to_string(), FILE);
        builder.start(BINARY_EXPRESSION);
        builder.token(IDENTIFIER, 1);
        builder.token(WHITE_SPACE, 1);
        builder.token(EQ, 1);
        builder.token(WHITE_SPACE, 1);
        builder.start(PACKAGE_DIRECTIVE);
        builder.finish();
        builder.token(IDENTIFIER, 1);
        builder.build()
    }

    #[test]
    fn navigation_offsets_and_text() {
        let tree = sample();
        let binary = tree.first_child(tree.root()).unwrap();
        let first = tree.first_child(binary).unwrap();
        let last = tree.last_child(binary).unwrap();
        assert_eq!(tree.text(binary), "a = b");
        assert_eq!(tree.start_offset(last), 4);
        assert_eq!(tree.next_leaf(binary), Some(first));
        assert_eq!(tree.prev_leaf(first), None);
        assert_eq!(tree.prev_leaf(binary), None);
        assert!(tree.summary(tree.root()).contains(EQ));
        assert_eq!(tree.descendants(tree.root()).count(), 8);
        let space = tree.prev_leaf(last).unwrap();
        assert_eq!(tree.kind(space), WHITE_SPACE);
    }
}
