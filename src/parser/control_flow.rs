use crate::syntax::SyntaxKind::*;

use super::{Completed, Parser};

impl Parser<'_> {
    pub(super) fn block(&mut self) {
        let block = self.start();
        self.expect(LBRACE, "'{'");
        self.with_newlines(true, |p| {
            p.statements();
            p.expect(RBRACE, "'}'");
        });
        self.done(block, BLOCK);
    }

    /// Statements up to the closing brace, which is left in place.
    pub(super) fn statements(&mut self) {
        while !self.eof() && !self.at(RBRACE) {
            if self.eat(SEMICOLON) || self.eat(DOUBLE_SEMICOLON) {
                continue;
            }
            self.statement();
            if !(self.eof()
                || self.at(RBRACE)
                || self.at(SEMICOLON)
                || self.at(DOUBLE_SEMICOLON)
                || self.nth_newline_before(0))
            {
                self.fail("expecting a new line or ';'");
            }
        }
    }

    fn statement(&mut self) {
        if self.at_declaration() {
            self.declaration(true);
        } else {
            self.expression_statement();
        }
    }

    fn expression_statement(&mut self) {
        self.statement_start = self.pos;
        self.expression();
    }

    /// The body of a branch or loop: a block, an expression or nothing.
    fn body(&mut self, node: crate::syntax::SyntaxKind) {
        let marker = self.start();
        if self.at(LBRACE) {
            self.braced_body();
        } else if !matches!(
            self.current(),
            SEMICOLON | ELSE_KEYWORD | RBRACE | RPAR | EOF
        ) {
            self.nested((), Parser::expression_statement);
        }
        self.done(marker, node);
    }

    fn braced_body(&mut self) {
        if self.braces_open_a_lambda() {
            self.lambda();
        } else {
            self.block();
        }
    }

    fn parenthesized_condition(&mut self) {
        self.expect(LPAR, "'('");
        self.with_newlines(false, |p| {
            let condition = p.start();
            p.expression();
            p.done(condition, CONDITION);
            p.expect(RPAR, "')'");
        });
    }

    pub(super) fn if_expression(&mut self) -> Completed {
        let marker = self.start();
        self.bump();
        self.parenthesized_condition();
        if !self.at(ELSE_KEYWORD) {
            self.body(THEN);
        }
        if self.at(SEMICOLON) && self.nth(1) == ELSE_KEYWORD {
            self.bump();
        }
        if self.at(ELSE_KEYWORD) && self.nth(1) != ARROW {
            self.bump();
            self.body(ELSE);
        }
        self.done(marker, IF)
    }

    pub(super) fn when_expression(&mut self) -> Completed {
        let marker = self.start();
        self.bump();
        if self.eat(LPAR) {
            self.with_newlines(false, |p| {
                if p.at_declaration() {
                    p.declaration(true);
                } else {
                    p.expression();
                }
                p.expect(RPAR, "')'");
            });
        }
        self.expect(LBRACE, "'{'");
        self.with_newlines(true, |p| {
            while !p.eof() && !p.at(RBRACE) {
                p.when_entry();
            }
            p.expect(RBRACE, "'}'");
        });
        self.done(marker, WHEN)
    }

    fn when_entry(&mut self) {
        let entry = self.start();
        if !self.eat(ELSE_KEYWORD) {
            loop {
                self.with_newlines(false, Parser::when_condition);
                if !self.eat(COMMA) || self.at(ARROW) {
                    break;
                }
            }
        }
        if self.eat(IF_KEYWORD) {
            self.expression();
        }
        self.expect(ARROW, "'->'");
        if self.at(LBRACE) {
            self.braced_body();
        } else {
            self.expression_statement();
        }
        self.eat(SEMICOLON);
        self.done(entry, WHEN_ENTRY);
    }

    fn when_condition(&mut self) {
        let condition = self.start();
        let kind = match self.current() {
            IN_KEYWORD | NOT_IN => {
                self.leaf_node(OPERATION_REFERENCE, self.current());
                self.expression();
                WHEN_CONDITION_IN_RANGE
            }
            IS_KEYWORD | NOT_IS => {
                self.bump();
                self.type_reference();
                WHEN_CONDITION_IS_PATTERN
            }
            _ => {
                self.expression();
                WHEN_CONDITION_WITH_EXPRESSION
            }
        };
        self.done(condition, kind);
    }

    pub(super) fn try_expression(&mut self) -> Completed {
        let marker = self.start();
        self.bump();
        self.block();
        while self.at_soft(CATCH_KEYWORD) {
            let catch = self.start();
            self.bump_as(CATCH_KEYWORD);
            self.value_parameters();
            self.block();
            self.done(catch, CATCH);
        }
        if self.at_soft(FINALLY_KEYWORD) {
            let finally = self.start();
            self.bump_as(FINALLY_KEYWORD);
            self.block();
            self.done(finally, FINALLY);
        }
        self.done(marker, TRY)
    }

    pub(super) fn for_loop(&mut self) -> Completed {
        let marker = self.start();
        self.bump();
        self.expect(LPAR, "'('");
        self.with_newlines(false, |p| {
            let parameter = p.start();
            while p.at(AT) {
                p.annotation(false);
            }
            if p.at(VAL_KEYWORD) || p.at(VAR_KEYWORD) {
                p.bump();
            }
            if p.at(LPAR) {
                let declaration = p.start();
                p.destructuring_entries();
                p.done(declaration, DESTRUCTURING_DECLARATION);
            } else {
                p.expect(IDENTIFIER, "a loop variable");
                if p.eat(COLON) {
                    p.type_reference();
                }
            }
            p.done(parameter, VALUE_PARAMETER);
            p.expect(IN_KEYWORD, "'in'");
            let range = p.start();
            p.expression();
            p.done(range, LOOP_RANGE);
            p.expect(RPAR, "')'");
        });
        self.body(BODY);
        self.done(marker, FOR)
    }

    pub(super) fn while_loop(&mut self) -> Completed {
        let marker = self.start();
        self.bump();
        self.parenthesized_condition();
        self.body(BODY);
        self.done(marker, WHILE)
    }

    pub(super) fn do_while_loop(&mut self) -> Completed {
        let marker = self.start();
        self.bump();
        if !self.at(WHILE_KEYWORD) {
            self.body(BODY);
        }
        self.expect(WHILE_KEYWORD, "'while'");
        self.parenthesized_condition();
        self.done(marker, DO_WHILE)
    }

    pub(super) fn jump(&mut self) -> Completed {
        let marker = self.start();
        let keyword = self.current();
        self.bump();
        if keyword != THROW_KEYWORD && self.at(AT) && self.glued(0) {
            self.label_reference();
        }
        let kind = match keyword {
            THROW_KEYWORD => {
                self.expression();
                THROW
            }
            RETURN_KEYWORD => {
                let ends = matches!(
                    self.current(),
                    RBRACE | RPAR | RBRACKET | SEMICOLON | COMMA | ELSE_KEYWORD | EOF
                );
                if !ends && !self.nth_newline_before(0) {
                    self.expression();
                }
                RETURN
            }
            BREAK_KEYWORD => BREAK,
            _ => CONTINUE,
        };
        self.done(marker, kind)
    }

    /// `@label` after a keyword.
    pub(super) fn label_reference(&mut self) {
        let qualifier = self.start();
        let label = self.start();
        self.bump();
        self.expect(IDENTIFIER, "a label");
        self.done(label, LABEL);
        self.done(qualifier, LABEL_QUALIFIER);
    }
}
