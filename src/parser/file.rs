//! The file header and the top level.

use crate::syntax::SyntaxKind::*;

use super::Parser;

pub(super) fn file(p: &mut Parser<'_>) {
    if at_file_annotation(p) {
        let list = p.start();
        while at_file_annotation(p) {
            p.annotation();
        }
        p.done(list, FILE_ANNOTATION_LIST);
    }
    package_directive(p);
    import_list(p);
    while !p.eof() {
        if !p.eat(SEMICOLON) {
            p.member();
        }
    }
}

fn at_file_annotation(p: &Parser<'_>) -> bool {
    p.at(AT) && p.nth_soft(1) == Some(FILE_KEYWORD)
}

fn package_directive(p: &mut Parser<'_>) {
    let directive = p.start();
    if p.eat(PACKAGE_KEYWORD) {
        qualified_name(p);
        p.eat(SEMICOLON);
    }
    p.done(directive, PACKAGE_DIRECTIVE);
}

fn import_list(p: &mut Parser<'_>) {
    let list = p.start();
    while p.at_soft(IMPORT_KEYWORD) {
        let directive = p.start();
        p.bump_as(IMPORT_KEYWORD);
        qualified_name(p);
        if p.at(DOT) && p.nth(1) == MUL {
            p.bump();
            p.bump();
        } else if p.at(AS_KEYWORD) {
            let alias = p.start();
            p.bump();
            p.expect(IDENTIFIER, "an import alias");
            p.done(alias, IMPORT_ALIAS);
        }
        p.eat(SEMICOLON);
        p.done(directive, IMPORT_DIRECTIVE);
    }
    p.done(list, IMPORT_LIST);
}

fn reference(p: &mut Parser<'_>) -> super::Completed {
    let marker = p.start();
    p.expect(IDENTIFIER, "a name");
    p.done(marker, REFERENCE_EXPRESSION)
}

fn qualified_name(p: &mut Parser<'_>) {
    let mut name = reference(p);
    while p.at(DOT) && p.nth(1) == IDENTIFIER {
        let qualified = p.precede(name);
        p.bump();
        reference(p);
        name = p.done(qualified, DOT_QUALIFIED_EXPRESSION);
    }
}
