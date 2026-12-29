//! Expressions by operator precedence.

use crate::syntax::SyntaxKind::{self, *};

use super::{Completed, Parser};

/// Binding powers, loosest first.
const ASSIGNMENT: u8 = 1;
const INFIX_FUNCTION: u8 = 8;

fn binding_power(kind: SyntaxKind) -> Option<u8> {
    Some(match kind {
        EQ | PLUSEQ | MINUSEQ | MULTEQ | DIVEQ | PERCEQ => ASSIGNMENT,
        OROR => 2,
        ANDAND => 3,
        EQEQ | EXCLEQ | EQEQEQ | EXCLEQEQEQ => 4,
        LT | GT | LTEQ | GTEQ => 5,
        IN_KEYWORD | NOT_IN | IS_KEYWORD | NOT_IS => 6,
        ELVIS => 7,
        IDENTIFIER => INFIX_FUNCTION,
        RANGE | RANGE_UNTIL => 9,
        PLUS | MINUS => 10,
        MUL | DIV | PERC => 11,
        AS_KEYWORD | AS_SAFE => 12,
        _ => return None,
    })
}

fn continues_after_newline(kind: SyntaxKind) -> bool {
    matches!(kind, OROR | ANDAND | ELVIS | AS_KEYWORD | AS_SAFE)
}

impl Parser<'_> {
    pub(super) fn expression(&mut self) {
        self.binary(ASSIGNMENT);
    }

    pub(super) fn super_type_delegate(&mut self) {
        let previous = std::mem::replace(&mut self.brace_opens_class_body, true);
        self.expression();
        self.brace_opens_class_body = previous;
    }

    fn binary(&mut self, min_power: u8) {
        self.nested((), |p| {
            let Some(mut left) = p.prefix() else {
                return;
            };
            loop {
                let operator = p.current();
                let Some(power) = binding_power(operator) else {
                    break;
                };
                if power < min_power || (p.newline_before() && !continues_after_newline(operator)) {
                    break;
                }
                let marker = p.precede(left);
                p.leaf_node(OPERATION_REFERENCE, operator);
                let kind = match operator {
                    AS_KEYWORD | AS_SAFE => {
                        p.type_reference();
                        BINARY_WITH_TYPE
                    }
                    IS_KEYWORD | NOT_IS => {
                        p.type_reference();
                        IS_EXPRESSION
                    }
                    _ => {
                        let right = if power == ASSIGNMENT {
                            power
                        } else {
                            power + 1
                        };
                        p.binary(right);
                        BINARY_EXPRESSION
                    }
                };
                left = p.done(marker, kind);
            }
        });
    }

    fn prefix(&mut self) -> Option<Completed> {
        self.nested(None, |p| match p.current() {
            MINUS | PLUS | MINUSMINUS | PLUSPLUS | EXCL => {
                let marker = p.start();
                p.leaf_node(OPERATION_REFERENCE, p.current());
                p.prefix();
                Some(p.done(marker, PREFIX_EXPRESSION))
            }
            EXCLEXCL => p.double_negation(),
            AT => {
                let marker = p.start();
                while p.at(AT) {
                    p.annotation();
                }
                p.prefix();
                Some(p.done(marker, ANNOTATED_EXPRESSION))
            }
            IDENTIFIER if p.nth(1) == AT && p.glued(1) => {
                let marker = p.start();
                let qualifier = p.start();
                let label = p.start();
                p.bump();
                p.bump();
                p.done(label, LABEL);
                p.done(qualifier, LABEL_QUALIFIER);
                p.prefix();
                Some(p.done(marker, LABELED_EXPRESSION))
            }
            _ => p.postfix(),
        })
    }

    /// `!!x` is two negations.
    fn double_negation(&mut self) -> Option<Completed> {
        let both = self.tokens[self.pos];
        let mut first = both;
        first.kind = EXCL;
        first.len = 1;
        let mut second = first;
        second.start += 1;
        second.glued = true;
        second.newline_before = false;
        self.tokens.splice(self.pos..=self.pos, [first, second]);
        self.prefix()
    }

    fn postfix(&mut self) -> Option<Completed> {
        let is_name = self.at(IDENTIFIER);
        let mut left = self.primary()?;
        let mut callable = is_name;
        loop {
            let same_line = !self.newline_before();
            match self.current() {
                PLUSPLUS | MINUSMINUS | EXCLEXCL if same_line => {
                    let marker = self.precede(left);
                    self.leaf_node(OPERATION_REFERENCE, self.current());
                    left = self.done(marker, POSTFIX_EXPRESSION);
                    callable = false;
                }
                LPAR | LT | LBRACE | IDENTIFIER | AT
                    if same_line
                        && (!matches!(self.current(), IDENTIFIER | AT) || self.at_lambda()) =>
                {
                    let Some(call) = self.call_suffix(left, callable) else {
                        break;
                    };
                    left = call;
                    callable = false;
                }
                LBRACKET if same_line => {
                    let marker = self.precede(left);
                    self.indices();
                    left = self.done(marker, ARRAY_ACCESS_EXPRESSION);
                    callable = false;
                }
                DOT | SAFE_ACCESS => {
                    let safe = self.at(SAFE_ACCESS);
                    let marker = self.precede(left);
                    self.bump();
                    self.selector();
                    left = self.done(
                        marker,
                        if safe {
                            SAFE_ACCESS_EXPRESSION
                        } else {
                            DOT_QUALIFIED_EXPRESSION
                        },
                    );
                    callable = false;
                }
                COLONCOLON => {
                    let marker = self.precede(left);
                    left = self.reference_suffix(marker);
                    callable = false;
                }
                QUEST if self.nth(1) == COLONCOLON => {
                    let marker = self.precede(left);
                    self.bump();
                    left = self.reference_suffix(marker);
                    callable = false;
                }
                _ => break,
            }
        }
        Some(left)
    }

    /// `::name` or `::class`.
    fn reference_suffix(&mut self, marker: super::Marker) -> Completed {
        self.expect(COLONCOLON, "'::'");
        if self.eat(CLASS_KEYWORD) {
            self.done(marker, CLASS_LITERAL_EXPRESSION)
        } else {
            let reference = self.start();
            self.expect(IDENTIFIER, "a name");
            self.done(reference, REFERENCE_EXPRESSION);
            self.done(marker, CALLABLE_REFERENCE_EXPRESSION)
        }
    }

    fn selector(&mut self) {
        if !self.at(IDENTIFIER) {
            self.prefix();
            return;
        }
        let reference = self.leaf_node(REFERENCE_EXPRESSION, IDENTIFIER);
        if (matches!(self.current(), LPAR | LT) || self.at_lambda()) && !self.newline_before() {
            self.call_suffix(reference, true);
        }
    }

    /// Type arguments, value arguments and trailing lambdas after `callee`.
    /// `None` if the current token does not start a call.
    fn call_suffix(&mut self, callee: Completed, name: bool) -> Option<Completed> {
        let type_arguments = self.at(LT);
        if type_arguments && !(name && self.try_type_arguments()) {
            return None;
        }
        if type_arguments && self.at(COLONCOLON) {
            return Some(callee);
        }
        let has_lambda = self.at_lambda() && !self.newline_before();
        if !(self.at(LPAR) && !self.newline_before() || has_lambda || type_arguments) {
            return None;
        }
        let marker = self.precede(callee);
        let parentheses = self.at(LPAR) && !self.newline_before();
        if parentheses {
            self.value_arguments();
        }
        while self.at_lambda() && (parentheses || !self.newline_before()) {
            self.lambda_argument();
            if !parentheses {
                break;
            }
        }
        Some(self.done(marker, CALL_EXPRESSION))
    }

    /// Reads `<` as type arguments only if what follows allows it.
    fn try_type_arguments(&mut self) -> bool {
        let (position, events) = (self.pos, self.events.len());
        let had_error = self.error.is_some();
        self.type_arguments();
        let accepted = self.error.is_some() == had_error
            && (self.newline_before()
                || matches!(
                    self.current(),
                    LPAR | LBRACE
                        | DOT
                        | SAFE_ACCESS
                        | COLONCOLON
                        | RPAR
                        | COMMA
                        | RBRACE
                        | RBRACKET
                        | SEMICOLON
                        | EOF
                ));
        if !accepted {
            self.pos = position;
            self.events.truncate(events);
            if !had_error {
                self.error = None;
            }
        }
        accepted
    }

    pub(super) fn value_arguments(&mut self) {
        let list = self.start();
        self.expect(LPAR, "'('");
        self.with_newlines(false, |p| {
            while !p.eof() && !p.at(RPAR) {
                let argument = p.start();
                if p.at(IDENTIFIER) && p.nth(1) == EQ {
                    let name = p.start();
                    p.leaf_node(REFERENCE_EXPRESSION, IDENTIFIER);
                    p.done(name, VALUE_ARGUMENT_NAME);
                    p.bump();
                }
                p.eat(MUL);
                p.expression();
                p.done(argument, VALUE_ARGUMENT);
                if !p.eat(COMMA) {
                    break;
                }
            }
            p.expect(RPAR, "')'");
        });
        self.done(list, VALUE_ARGUMENT_LIST);
    }

    fn indices(&mut self) {
        let indices = self.start();
        self.bracketed_expressions();
        self.done(indices, INDICES);
    }

    fn bracketed_expressions(&mut self) {
        self.expect(LBRACKET, "'['");
        self.with_newlines(false, |p| {
            while !p.eof() && !p.at(RBRACKET) {
                p.expression();
                if !p.eat(COMMA) {
                    break;
                }
            }
            p.expect(RBRACKET, "']'");
        });
    }

    fn primary(&mut self) -> Option<Completed> {
        Some(match self.current() {
            IDENTIFIER => self.leaf_node(REFERENCE_EXPRESSION, IDENTIFIER),
            LPAR => {
                let marker = self.start();
                self.bump();
                self.with_newlines(false, |p| {
                    p.expression();
                    p.expect(RPAR, "')'");
                });
                self.done(marker, PARENTHESIZED)
            }
            LBRACKET => {
                let marker = self.start();
                self.bracketed_expressions();
                self.done(marker, COLLECTION_LITERAL_EXPRESSION)
            }
            COLONCOLON => {
                let marker = self.start();
                self.reference_suffix(marker)
            }
            NULL_KEYWORD | TRUE_KEYWORD | FALSE_KEYWORD | INTEGER_LITERAL | FLOAT_LITERAL
            | CHARACTER_LITERAL => self.constant(),
            OPEN_QUOTE | INTERPOLATION_PREFIX => self.string_template(),
            THIS_KEYWORD => self.this_expression(),
            SUPER_KEYWORD => self.super_expression(),
            IF_KEYWORD => self.if_expression(),
            WHEN_KEYWORD => self.when_expression(),
            TRY_KEYWORD => self.try_expression(),
            FOR_KEYWORD => self.for_loop(),
            WHILE_KEYWORD => self.while_loop(),
            DO_KEYWORD => self.do_while_loop(),
            THROW_KEYWORD | RETURN_KEYWORD | BREAK_KEYWORD | CONTINUE_KEYWORD => self.jump(),
            LBRACE => self.lambda(),
            FUN_KEYWORD => self.anonymous_function(),
            OBJECT_KEYWORD => self.object_literal(),
            _ => {
                self.fail("expecting an expression");
                return None;
            }
        })
    }
}
