use ktdelta::parser::parse;

const SAMPLE: &str = "package a\n\nimport b.C\n\n/** [C] */\nclass A<T : C>(val x: T = y) : C() {\n    \
                      fun f(g: (Int) -> Unit) = when (x) {\n        is C -> g(1) { a, (b, c) -> \"é${x}\" }\n        \
                      else -> x?.y ?: return\n    }\n}\n";

#[test]
fn errors_carry_line_and_column() {
    let error = parse("fun f() {\n    val é = )\n}\n").unwrap_err();
    assert_eq!((error.line, error.column), (2, 13));
    assert_eq!(error.to_string(), "2:13: expecting an expression");
}

#[test]
fn broken_files_are_errors() {
    for source in [
        "fun f( {}",
        "class A {",
        "}",
        "val a = \"abc\nval b = 1",
        "val a = \"\"\"abc",
        "/* open",
        "/* /* */",
        "val a = 'x",
        "fun f() { a() b() }",
        "val a = ¤",
        "fun f() { if }",
        "val a = b +",
        "import\n",
    ] {
        assert!(parse(source).is_err(), "{source:?} parsed");
    }
}

#[test]
fn truncated_files_never_panic() {
    assert!(parse(SAMPLE).is_ok(), "{:?}", parse(SAMPLE).err());
    for (end, _) in SAMPLE.char_indices() {
        let _ = parse(&SAMPLE[..end]);
        let _ = parse(&SAMPLE[end..]);
    }
}

#[test]
fn deep_nesting_is_an_error_not_a_crash() {
    let deep = 100_000;
    for source in [
        format!("val a = {}1{}", "(".repeat(deep), ")".repeat(deep)),
        format!("val a = {}", "-".repeat(deep)),
        format!("val a = {}", "f {".repeat(deep)),
        format!("val a: {}Int", "(".repeat(deep)),
        format!("val a: {}", "A<".repeat(deep)),
        "class A { ".repeat(deep),
    ] {
        let error = parse(&source).unwrap_err();
        assert_eq!(error.message, "nesting is too deep");
    }
}

#[test]
fn long_operator_chains_parse() {
    let source = format!("val a = 1{}\n", " + 1".repeat(50_000));
    assert!(parse(&source).is_ok());
}
