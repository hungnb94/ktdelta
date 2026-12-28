use ktdelta::parser::parse;
use ktdelta::syntax::{NodeId, SyntaxKind, Tree};

/// The tree without whitespace, comments kept, as `KIND(child child)`.
fn shape(tree: &Tree, node: NodeId) -> String {
    let kind = tree.kind(node);
    if tree.is_leaf(node) {
        return format!("{kind:?}");
    }
    let children: Vec<String> = tree
        .children(node)
        .filter(|&child| tree.kind(child) != SyntaxKind::WHITE_SPACE)
        .map(|child| shape(tree, child))
        .collect();
    format!("{kind:?}({})", children.join(" "))
}

fn parsed(source: &str) -> Tree {
    let tree = parse(source).unwrap_or_else(|error| panic!("{source:?}: {error:?}"));
    let text: String = tree
        .descendants(tree.root())
        .filter(|&node| tree.is_leaf(node))
        .map(|node| tree.text(node).into_owned())
        .collect();
    assert_eq!(text, source);
    tree
}

/// The shape of the first node of this kind.
fn first(source: &str, kind: SyntaxKind) -> String {
    let tree = parsed(source);
    let node = tree
        .descendants(tree.root())
        .find(|&node| tree.kind(node) == kind)
        .unwrap_or_else(|| panic!("no {kind:?} in {source:?}"));
    shape(&tree, node)
}

#[test]
fn package_and_imports() {
    let source = "// header\n\npackage a.b\n\nimport c.d.*\nimport e.F as G // last\n";
    assert_eq!(
        first(source, SyntaxKind::IMPORT_LIST),
        "IMPORT_LIST(IMPORT_DIRECTIVE(IMPORT_KEYWORD \
         DOT_QUALIFIED_EXPRESSION(REFERENCE_EXPRESSION(IDENTIFIER) DOT \
         REFERENCE_EXPRESSION(IDENTIFIER)) DOT MUL) IMPORT_DIRECTIVE(IMPORT_KEYWORD \
         DOT_QUALIFIED_EXPRESSION(REFERENCE_EXPRESSION(IDENTIFIER) DOT \
         REFERENCE_EXPRESSION(IDENTIFIER)) IMPORT_ALIAS(AS_KEYWORD IDENTIFIER) EOL_COMMENT))"
    );
}

#[test]
fn empty_header_nodes_are_always_present() {
    let tree = parsed("");
    assert_eq!(
        shape(&tree, tree.root()),
        "FILE(PACKAGE_DIRECTIVE IMPORT_LIST)"
    );
}

#[test]
fn file_annotation() {
    assert_eq!(
        first("@file:JvmName\n", SyntaxKind::FILE_ANNOTATION_LIST),
        "FILE_ANNOTATION_LIST(ANNOTATION_ENTRY(AT ANNOTATION_TARGET(FILE_KEYWORD) COLON \
         CONSTRUCTOR_CALLEE(TYPE_REFERENCE(USER_TYPE(REFERENCE_EXPRESSION(IDENTIFIER))))))"
    );
}
