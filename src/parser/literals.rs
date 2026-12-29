use crate::syntax::SyntaxKind::*;

use super::{Completed, Parser};

impl Parser<'_> {
    pub(super) fn constant(&mut self) -> Completed {
        let token = self.current();
        let node = match token {
            NULL_KEYWORD => NULL,
            TRUE_KEYWORD | FALSE_KEYWORD => BOOLEAN_CONSTANT,
            INTEGER_LITERAL => INTEGER_CONSTANT,
            FLOAT_LITERAL => FLOAT_CONSTANT,
            _ => CHARACTER_CONSTANT,
        };
        self.leaf_node(node, token)
    }

    pub(super) fn string_template(&mut self) -> Completed {
        let marker = self.start();
        self.eat(INTERPOLATION_PREFIX);
        self.expect(OPEN_QUOTE, "'\"'");
        loop {
            match self.current() {
                REGULAR_STRING_PART => {
                    self.leaf_node(LITERAL_STRING_TEMPLATE_ENTRY, REGULAR_STRING_PART);
                }
                ESCAPE_SEQUENCE => {
                    self.leaf_node(ESCAPE_STRING_TEMPLATE_ENTRY, ESCAPE_SEQUENCE);
                }
                SHORT_TEMPLATE_ENTRY_START => {
                    let entry = self.start();
                    self.bump();
                    if self.at(THIS_KEYWORD) {
                        let this = self.start();
                        self.leaf_node(REFERENCE_EXPRESSION, THIS_KEYWORD);
                        self.done(this, THIS_EXPRESSION);
                    } else {
                        let reference = self.start();
                        self.expect(IDENTIFIER, "a name");
                        self.done(reference, REFERENCE_EXPRESSION);
                    }
                    self.done(entry, SHORT_STRING_TEMPLATE_ENTRY);
                }
                LONG_TEMPLATE_ENTRY_START => {
                    let entry = self.start();
                    self.bump();
                    self.with_newlines(false, |p| {
                        p.expression();
                        p.expect(LONG_TEMPLATE_ENTRY_END, "'}'");
                    });
                    self.done(entry, LONG_STRING_TEMPLATE_ENTRY);
                }
                _ => break,
            }
        }
        self.expect(CLOSING_QUOTE, "a closing quote");
        self.done(marker, STRING_TEMPLATE)
    }

    pub(super) fn this_expression(&mut self) -> Completed {
        let marker = self.start();
        self.leaf_node(REFERENCE_EXPRESSION, THIS_KEYWORD);
        if self.at(AT) && self.glued(0) {
            self.label_reference();
        }
        self.done(marker, THIS_EXPRESSION)
    }

    pub(super) fn super_expression(&mut self) -> Completed {
        let marker = self.start();
        self.leaf_node(REFERENCE_EXPRESSION, SUPER_KEYWORD);
        if self.eat(LT) {
            self.type_reference();
            self.expect(GT, "'>'");
        }
        if self.at(AT) && self.glued(0) {
            self.label_reference();
        }
        self.done(marker, SUPER_EXPRESSION)
    }

    pub(super) fn at_lambda(&self) -> bool {
        if self.brace_opens_class_body {
            return false;
        }
        let mut n = 0;
        while self.nth(n) == AT {
            match self.after_annotation(n) {
                Some(after) => n = after,
                None => return false,
            }
        }
        if self.nth(n) == IDENTIFIER && self.nth(n + 1) == AT && self.glued(n + 1) {
            n += 2;
        }
        self.nth(n) == LBRACE
    }

    pub(super) fn lambda_argument(&mut self) {
        let argument = self.start();
        let annotated = self.at(AT).then(|| self.start());
        while self.at(AT) {
            self.annotation(false);
        }
        if self.at(LBRACE) {
            self.lambda();
        } else {
            let labeled = self.start();
            let qualifier = self.start();
            let label = self.start();
            self.bump();
            self.bump();
            self.done(label, LABEL);
            self.done(qualifier, LABEL_QUALIFIER);
            self.lambda();
            self.done(labeled, LABELED_EXPRESSION);
        }
        if let Some(annotated) = annotated {
            self.done(annotated, ANNOTATED_EXPRESSION);
        }
        self.done(argument, LAMBDA_ARGUMENT);
    }

    pub(super) fn lambda(&mut self) -> Completed {
        let expression = self.start();
        let literal = self.start();
        self.expect(LBRACE, "'{'");
        self.with_newlines(true, |p| {
            if p.has_lambda_parameters(0) {
                p.lambda_parameters();
                p.expect(ARROW, "'->'");
            }
            let block = p.start();
            p.statements();
            p.done(block, BLOCK);
            p.expect(RBRACE, "'}'");
        });
        self.done(literal, FUNCTION_LITERAL);
        self.done(expression, LAMBDA_EXPRESSION)
    }

    /// Whether the braces of a control structure hold a lambda, not a block.
    pub(super) fn braces_open_a_lambda(&self) -> bool {
        matches!(self.nth(1), ARROW | IDENTIFIER | LPAR) && self.has_lambda_parameters(1)
    }

    /// Whether an `->` follows tokens that can all belong to a parameter list.
    fn has_lambda_parameters(&self, from: usize) -> bool {
        let mut depth = 0usize;
        for n in from.. {
            match self.nth(n) {
                ARROW if depth == 0 => return true,
                LPAR | LT => depth += 1,
                RPAR | GT => match depth.checked_sub(1) {
                    Some(less) => depth = less,
                    None => return false,
                },
                IDENTIFIER | COMMA | COLON | QUEST | DOT | SAFE_ACCESS | MUL | AT | ARROW
                | IN_KEYWORD => {}
                _ => return false,
            }
        }
        false
    }

    fn lambda_parameters(&mut self) {
        let list = self.start();
        self.with_newlines(false, |p| {
            while !p.eof() && !p.at(ARROW) {
                let parameter = p.start();
                while p.at(AT) {
                    p.annotation(false);
                }
                if p.at(LPAR) {
                    let declaration = p.start();
                    p.destructuring_entries();
                    p.done(declaration, DESTRUCTURING_DECLARATION);
                } else {
                    p.expect(IDENTIFIER, "a parameter name");
                }
                if p.eat(COLON) {
                    p.type_reference();
                }
                p.done(parameter, VALUE_PARAMETER);
                if !p.eat(COMMA) {
                    break;
                }
            }
        });
        self.done(list, VALUE_PARAMETER_LIST);
    }

    pub(super) fn anonymous_function(&mut self) -> Completed {
        let marker = self.start();
        self.bump();
        if !self.at(LPAR) || self.matching(0).is_some_and(|end| self.nth(end + 1) == DOT) {
            let previous = self.receiver_end;
            let skip = if self.at(LPAR) {
                self.matching(0).map_or(1, |end| end + 1)
            } else {
                1
            };
            self.receiver_end = self.pos + skip;
            self.type_reference();
            self.receiver_end = previous;
            self.expect(DOT, "'.'");
        }
        self.value_parameters();
        if self.eat(COLON) {
            self.type_reference();
        }
        self.function_body();
        self.done(marker, FUN)
    }

    pub(super) fn object_literal(&mut self) -> Completed {
        let marker = self.start();
        let declaration = self.start();
        self.bump();
        if self.eat(COLON) {
            self.object_super_types();
        }
        if self.at(LBRACE) {
            self.class_body(false);
        }
        self.done(declaration, OBJECT_DECLARATION);
        self.done(marker, OBJECT_LITERAL)
    }
}
