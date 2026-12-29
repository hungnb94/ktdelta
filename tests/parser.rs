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

#[test]
fn types() {
    assert_eq!(
        first("val a: ((Int) -> Unit)?", SyntaxKind::NULLABLE_TYPE),
        "NULLABLE_TYPE(LPAR FUNCTION_TYPE(VALUE_PARAMETER_LIST(LPAR \
         VALUE_PARAMETER(TYPE_REFERENCE(USER_TYPE(REFERENCE_EXPRESSION(IDENTIFIER)))) RPAR) \
         ARROW TYPE_REFERENCE(USER_TYPE(REFERENCE_EXPRESSION(IDENTIFIER)))) RPAR QUEST)"
    );
    parsed("context(a: A, B)\nfun <reified T : Any> List<out T>.f(g: suspend String.() -> T)\n");
    parsed("fun <T> T?.g(x: Map<String, *>): T & Any where T : CharSequence, T : Any\n");
}

#[test]
fn class_with_members() {
    let source = "/** Doc. */\n@Foo\ninternal data class A<T>(\n    private val x: T,\n) : B(), C {\n    \
                  companion object\n\n    constructor() : this(null)\n\n    init {\n    }\n}\n";
    let tree = parsed(source);
    let class = tree.child_of_kind(tree.root(), SyntaxKind::CLASS).unwrap();
    assert_eq!(
        tree.first_child(class).map(|n| tree.kind(n)),
        Some(SyntaxKind::KDOC)
    );
}

#[test]
fn enum_entries_own_their_separators() {
    assert_eq!(
        first("enum class E { A, B; }", SyntaxKind::CLASS_BODY),
        "CLASS_BODY(LBRACE ENUM_ENTRY(IDENTIFIER COMMA) ENUM_ENTRY(IDENTIFIER SEMICOLON) RBRACE)"
    );
}

#[test]
fn precedence_and_suffixes() {
    assert_eq!(
        first("val a = b + c * d", SyntaxKind::BINARY_EXPRESSION),
        "BINARY_EXPRESSION(REFERENCE_EXPRESSION(IDENTIFIER) OPERATION_REFERENCE(PLUS) \
         BINARY_EXPRESSION(REFERENCE_EXPRESSION(IDENTIFIER) OPERATION_REFERENCE(MUL) \
         REFERENCE_EXPRESSION(IDENTIFIER)))"
    );
    assert_eq!(
        first(
            "val a = b?.c<D>(e = *f)",
            SyntaxKind::SAFE_ACCESS_EXPRESSION
        ),
        "SAFE_ACCESS_EXPRESSION(REFERENCE_EXPRESSION(IDENTIFIER) SAFE_ACCESS \
         CALL_EXPRESSION(REFERENCE_EXPRESSION(IDENTIFIER) TYPE_ARGUMENT_LIST(LT \
         TYPE_PROJECTION(TYPE_REFERENCE(USER_TYPE(REFERENCE_EXPRESSION(IDENTIFIER)))) GT) \
         VALUE_ARGUMENT_LIST(LPAR VALUE_ARGUMENT(VALUE_ARGUMENT_NAME(\
         REFERENCE_EXPRESSION(IDENTIFIER)) EQ MUL REFERENCE_EXPRESSION(IDENTIFIER)) RPAR)))"
    );
    parsed("val a = x as? Y ?: z[0]!!\nval b = i < n && j > 0\nval c = A::class to ::d\n");
    parsed("val a = b\n    ?: c\n    .d\nval e by lazy\n");
}

#[test]
fn control_flow() {
    parsed(
        "fun f(x: Any) {\n    if (x is A) return else g()\n    when (val y = x) {\n        \
         is B, !in c -> {}\n        1 if y -> if (y) z\n        else -> Unit\n    }\n    \
         for ((a, b) in m) loop@ while (true) break@loop\n    do { i++ } while (i < 2)\n    \
         try {\n    } catch (e: E) {\n    } finally {\n    }\n}\n",
    );
}

#[test]
fn lambdas_objects_and_strings() {
    assert_eq!(
        first("val a = f { x -> x }", SyntaxKind::CALL_EXPRESSION),
        "CALL_EXPRESSION(REFERENCE_EXPRESSION(IDENTIFIER) LAMBDA_ARGUMENT(LAMBDA_EXPRESSION(\
         FUNCTION_LITERAL(LBRACE VALUE_PARAMETER_LIST(VALUE_PARAMETER(IDENTIFIER)) ARROW \
         BLOCK(REFERENCE_EXPRESSION(IDENTIFIER)) RBRACE))))"
    );
    parsed("val o = object : A by b, C() {}\nval f = fun Int.(x: Int): Int = this@f + x\n");
    parsed("val s = \"a\\n$b ${c.d(\"$this\")}\"\nval t = \"\"\"\n  $x\n\"\"\"\n");
    parsed("val x: Int\n    get() = field\n    private set\nfun g() = listOf(1).map(::h) {}\n");
}

#[test]
fn a_local_property_leaves_a_plain_comment_to_its_block() {
    let property = |source| first(source, SyntaxKind::PROPERTY);
    assert_eq!(
        property("fun f() {\n    // c\n    val a = b\n}\n"),
        "PROPERTY(VAL_KEYWORD IDENTIFIER EQ REFERENCE_EXPRESSION(IDENTIFIER))"
    );
    assert!(property("fun f() {\n    /** d */\n    val a = b\n}\n").starts_with("PROPERTY(KDOC("));
    assert!(property("// c\nval a = b\n").starts_with("PROPERTY(EOL_COMMENT "));
    assert!(
        first("fun f() {\n    // c\n    class A\n}\n", SyntaxKind::CLASS)
            .starts_with("CLASS(EOL_COMMENT ")
    );
}

#[test]
fn a_call_takes_a_labelled_trailing_lambda() {
    for source in [
        "val a = b.forEach outer@{ }\n",
        "val a = forEach outer@{ }\n",
    ] {
        let call = first(source, SyntaxKind::CALL_EXPRESSION);
        assert!(
            call.contains("LAMBDA_ARGUMENT(LABELED_EXPRESSION("),
            "{call}"
        );
    }
}

#[test]
fn a_super_type_delegate_leaves_the_brace_to_the_class_body() {
    for source in [
        "class A(b: B) : B by b {\n    var x = 0\n        private set\n}\n",
        "class A : B by b.c, D by d(1) {\n    fun f() {}\n}\n",
        "object A : B by b {\n    val a = 1\n}\n",
        "val a = object : B by b {\n    val a = 1\n}\n",
    ] {
        let tree = parsed(source);
        let body = tree
            .descendants(tree.root())
            .find(|&node| tree.kind(node) == SyntaxKind::CLASS_BODY);
        assert!(body.is_some(), "{source:?}");
        let lambda = tree
            .descendants(tree.root())
            .find(|&node| tree.kind(node) == SyntaxKind::LAMBDA_ARGUMENT);
        assert!(lambda.is_none(), "{source:?}");
    }
}

#[test]
fn delegates_keep_the_lambdas_that_belong_to_them() {
    assert!(
        first("val a by lazy { 1 }\n", SyntaxKind::PROPERTY_DELEGATE).contains("LAMBDA_ARGUMENT(")
    );
    for source in [
        "class A : B by f({ g { } }) {}\n",
        "class A : B by (f { }) {}\n",
        "class A : B by b[f { }] {}\n",
        "class A : B by object : B { val a by lazy { 1 } } {}\n",
    ] {
        let entry = first(source, SyntaxKind::DELEGATED_SUPER_TYPE_ENTRY);
        assert!(entry.contains("LAMBDA_"), "{entry}");
    }
}

#[test]
fn a_nullable_receiver_of_a_function_type_splits_the_safe_access_token() {
    let receiver = "FUNCTION_TYPE_RECEIVER(TYPE_REFERENCE(NULLABLE_TYPE(\
                    USER_TYPE(REFERENCE_EXPRESSION(IDENTIFIER)) QUEST)))";
    for source in [
        "fun f(block: String?.() -> Unit) {}\n",
        "val a: String?.() -> Unit = {}\n",
        "typealias A = String?.(Int) -> Unit\n",
        "val a: (String?.() -> Unit)? = null\n",
        "val a: (Int) -> String?.() -> Unit = b\n",
        "val a: List<String?.() -> Unit> = b\n",
        "val a = f<String?.() -> Unit>()\n",
        "val a = { b: String?.() -> Unit -> b }\n",
    ] {
        let function = first(source, SyntaxKind::FUNCTION_TYPE_RECEIVER);
        assert_eq!(function, receiver, "{source:?}");
    }
}

#[test]
fn a_call_takes_an_annotated_trailing_lambda() {
    for source in [
        "val a = setContent @Composable { }\n",
        "val a = b.setContent @Composable { }\n",
        "val a = f(x) @Composable { }\n",
        "val a = f @A @B(1) { }\n",
        "val a = f @Composable content@{ }\n",
        "val a = f(x)\n@Composable { }\n",
    ] {
        let call = first(source, SyntaxKind::CALL_EXPRESSION);
        assert!(
            call.contains("LAMBDA_ARGUMENT(ANNOTATED_EXPRESSION(ANNOTATION_ENTRY("),
            "{source:?}: {call}"
        );
    }
}

#[test]
fn an_annotation_on_the_next_line_starts_the_next_statement() {
    for source in [
        "fun f() {\n    g()\n    @Suppress(\"a\")\n    val b = 1\n}\n",
        "fun f() {\n    g\n    @Ann { }\n}\n",
        "fun f() {\n    g()\n    @Ann\n    h()\n}\n",
    ] {
        let tree = parsed(source);
        let lambda = tree
            .descendants(tree.root())
            .find(|&node| tree.kind(node) == SyntaxKind::LAMBDA_ARGUMENT);
        assert!(lambda.is_none(), "{source:?}");
    }
}

#[test]
fn a_when_condition_runs_on_to_its_arrow() {
    assert_eq!(
        first(
            "val x = when {\n    a\n        == b\n    -> c\n    else\n    -> d\n}\n",
            SyntaxKind::WHEN_CONDITION_WITH_EXPRESSION
        ),
        "WHEN_CONDITION_WITH_EXPRESSION(BINARY_EXPRESSION(REFERENCE_EXPRESSION(IDENTIFIER) \
         OPERATION_REFERENCE(EQEQ) REFERENCE_EXPRESSION(IDENTIFIER)))"
    );
    parsed(
        "val x = when (y) {\n    1,\n    2\n    -> a\n    3\n    , 4 -> a\n    is A\n    -> a\n    \
         !is A\n    -> a\n    in 1..2\n    -> a\n    is B if y == 1\n    -> a\n    \
         5 // c\n    // d\n    -> a\n    else if z\n    -> a\n}\n",
    );
}

#[test]
fn a_braced_body_with_parameters_is_a_lambda() {
    assert_eq!(
        first("val f = if (on) { a -> a } else null", SyntaxKind::THEN),
        "THEN(LAMBDA_EXPRESSION(FUNCTION_LITERAL(LBRACE \
         VALUE_PARAMETER_LIST(VALUE_PARAMETER(IDENTIFIER)) ARROW \
         BLOCK(REFERENCE_EXPRESSION(IDENTIFIER)) RBRACE)))"
    );
    for (source, kind) in [
        ("val f = if (on) null else { a, b -> a }", SyntaxKind::ELSE),
        ("val f = if (on) null else { -> a }", SyntaxKind::ELSE),
        (
            "val f = when (x) { 1 -> { (a, b): P -> a } }",
            SyntaxKind::WHEN_ENTRY,
        ),
        ("fun f() { for (i in a) { x -> x } }", SyntaxKind::BODY),
        ("fun f() { while (a) { x: Int -> x } }", SyntaxKind::BODY),
        ("fun f() { do { _ -> } while (a) }", SyntaxKind::BODY),
    ] {
        assert!(
            first(source, kind).contains("LAMBDA_EXPRESSION("),
            "{source}"
        );
    }
}

#[test]
fn a_braced_body_without_parameters_stays_a_block() {
    for source in [
        "fun f() { if (a) { b } }",
        "fun f() { if (a) { b.c(d) } }",
        "fun f() { if (a) { (b) } }",
        "fun f() { if (a) { { x -> x } } }",
        "fun f() { if (a) { val g: (Int) -> Unit = h } }",
    ] {
        assert!(
            first(source, SyntaxKind::THEN).starts_with("THEN(BLOCK("),
            "{source}"
        );
    }
}

#[test]
fn an_object_name_may_be_on_the_next_line() {
    assert_eq!(
        first("object\nFoo\n", SyntaxKind::OBJECT_DECLARATION),
        "OBJECT_DECLARATION(OBJECT_KEYWORD IDENTIFIER)"
    );
}

#[test]
fn declaration_annotations_take_arguments_across_space() {
    for source in [
        "@A (1)\nval a = 1\n",
        "@A\n\n(1)\nval a = 1\n",
        "fun f() {\n    @A\n    (1)\n    val a = 1\n}\n",
        "fun f() {\n    @A (x, y)\n    g()\n}\n",
    ] {
        assert!(
            first(source, SyntaxKind::ANNOTATION_ENTRY).contains("VALUE_ARGUMENT_LIST("),
            "{source}"
        );
    }
    assert!(
        first("val a: @A () -> Unit = b", SyntaxKind::TYPE_REFERENCE).contains("FUNCTION_TYPE(")
    );
}

#[test]
fn a_reference_on_the_next_line_starts_a_new_statement() {
    assert_eq!(
        first("val f = {\n    a\n    ::b\n}\n", SyntaxKind::BLOCK),
        "BLOCK(REFERENCE_EXPRESSION(IDENTIFIER) \
         CALLABLE_REFERENCE_EXPRESSION(COLONCOLON REFERENCE_EXPRESSION(IDENTIFIER)))"
    );
}

#[test]
fn a_soft_keyword_ending_a_branch_is_not_a_modifier_of_the_next_declaration() {
    for word in [
        "data",
        "value",
        "inner",
        "open",
        "inline",
        "enum",
        "annotation",
        "sealed",
        "internal",
        "override",
    ] {
        for source in [
            format!("fun a() = if (c) x else {word}\n\nfun b() = 1\n"),
            format!("val a = if (c) {word}\nval b = 1\n"),
            format!("fun a() {{\n    while (c) {word}\n    val b = 1\n}}\n"),
            format!("fun a() {{\n    for (i in x) {word}\n    fun b() = 1\n}}\n"),
            format!(
                "fun a() {{\n    val v =\n        when {{\n            else -> {word}\n        }}\n}}\n"
            ),
        ] {
            let tree = parsed(&source);
            assert!(
                tree.descendants(tree.root())
                    .all(|node| tree.kind(node) != SyntaxKind::MODIFIER_LIST),
                "{source:?}"
            );
        }
    }
}

#[test]
fn a_modifier_on_its_own_line_belongs_to_the_declaration_below() {
    for source in [
        "data\nclass A(val x: Int)\n",
        "fun a() {\n    run {\n        data\n        fun x() = 1\n    }\n}\n",
    ] {
        first(source, SyntaxKind::MODIFIER_LIST);
    }
}

#[test]
fn a_declaration_is_not_a_branch_body() {
    assert!(parse("fun a() {\n    if (c) val x = 1\n}\n").is_err());
}
