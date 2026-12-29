use crate::syntax::SyntaxKind::{self, *};

use super::Parser;

fn is_modifier_word(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        ABSTRACT_KEYWORD
            | ENUM_KEYWORD
            | OPEN_KEYWORD
            | INNER_KEYWORD
            | OVERRIDE_KEYWORD
            | PRIVATE_KEYWORD
            | PUBLIC_KEYWORD
            | INTERNAL_KEYWORD
            | PROTECTED_KEYWORD
            | OUT_KEYWORD
            | VARARG_KEYWORD
            | REIFIED_KEYWORD
            | COMPANION_KEYWORD
            | SEALED_KEYWORD
            | FINAL_KEYWORD
            | LATEINIT_KEYWORD
            | DATA_KEYWORD
            | VALUE_KEYWORD
            | INLINE_KEYWORD
            | NOINLINE_KEYWORD
            | TAILREC_KEYWORD
            | EXTERNAL_KEYWORD
            | ANNOTATION_KEYWORD
            | CROSSINLINE_KEYWORD
            | OPERATOR_KEYWORD
            | INFIX_KEYWORD
            | CONST_KEYWORD
            | SUSPEND_KEYWORD
            | EXPECT_KEYWORD
            | ACTUAL_KEYWORD
    )
}

fn can_follow_modifier(kind: SyntaxKind) -> bool {
    !matches!(
        kind,
        COLON | COMMA | RPAR | EQ | GT | DOT | EOF | ARROW | RBRACE | LT
    )
}

impl Parser<'_> {
    pub(super) fn nth_modifier(&self, n: usize) -> Option<SyntaxKind> {
        match self.nth(n) {
            IN_KEYWORD => Some(IN_KEYWORD),
            FUN_KEYWORD if self.nth(n + 1) == INTERFACE_KEYWORD => Some(FUN_KEYWORD),
            IDENTIFIER => self
                .nth_soft(n)
                .filter(|&k| is_modifier_word(k) && can_follow_modifier(self.nth(n + 1))),
            _ => None,
        }
    }

    pub(super) fn at_context_receivers(&self) -> bool {
        self.at_soft(CONTEXT_KEYWORD) && self.nth(1) == LPAR
    }

    pub(super) fn modifiers(&mut self) {
        if !(self.at(AT) || self.nth_modifier(0).is_some() || self.at_context_receivers()) {
            return;
        }
        let list = self.start();
        loop {
            if self.at(AT) {
                self.annotation(true);
            } else if self.at_context_receivers() {
                self.context_receivers();
            } else if let Some(keyword) = self.nth_modifier(0) {
                self.bump_as(keyword);
            } else {
                break;
            }
        }
        self.done(list, MODIFIER_LIST);
    }

    fn context_receivers(&mut self) {
        let list = self.start();
        self.bump_as(CONTEXT_KEYWORD);
        self.with_newlines(false, |p| {
            p.expect(LPAR, "'('");
            while !p.eof() && !p.at(RPAR) {
                if p.nth(1) == COLON {
                    let parameter = p.start();
                    p.expect(IDENTIFIER, "a name");
                    p.bump();
                    p.type_reference();
                    p.done(parameter, VALUE_PARAMETER);
                } else {
                    let receiver = p.start();
                    p.type_reference();
                    p.done(receiver, CONTEXT_RECEIVER);
                }
                if !p.eat(COMMA) {
                    break;
                }
            }
            p.expect(RPAR, "')'");
        });
        self.done(list, CONTEXT_RECEIVER_LIST);
    }

    /// `@Name`, `@target:Name(args)` or `@target:[A B]`. Where no expression
    /// or function type can follow, `spaced_arguments` may follow whitespace.
    pub(super) fn annotation(&mut self, spaced_arguments: bool) {
        let marker = self.start();
        self.expect(AT, "'@'");
        if self.nth(1) == COLON
            && let Some(target) = self.nth_soft(0)
        {
            let node = self.start();
            self.bump_as(target);
            self.done(node, ANNOTATION_TARGET);
            self.bump();
        }
        if self.eat(LBRACKET) {
            while !self.eof() && !self.at(RBRACKET) {
                let entry = self.start();
                self.annotation_body(spaced_arguments);
                self.done(entry, ANNOTATION_ENTRY);
            }
            self.expect(RBRACKET, "']'");
            self.done(marker, ANNOTATION);
        } else {
            self.annotation_body(spaced_arguments);
            self.done(marker, ANNOTATION_ENTRY);
        }
    }

    fn annotation_body(&mut self, spaced_arguments: bool) {
        let callee = self.start();
        let reference = self.start();
        self.user_type();
        self.done(reference, TYPE_REFERENCE);
        self.done(callee, CONSTRUCTOR_CALLEE);
        if self.at(LPAR) && (spaced_arguments || self.glued(0)) {
            self.value_arguments();
        }
    }
}
