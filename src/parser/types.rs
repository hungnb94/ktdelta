//! Type references, type arguments and type parameters.

use crate::syntax::SyntaxKind::*;

use super::{Completed, Parser};

impl Parser<'_> {
    pub(super) fn type_reference(&mut self) -> Completed {
        let fallback = Completed(self.events.len());
        self.nested(fallback, Self::unguarded_type_reference)
    }

    fn unguarded_type_reference(&mut self) -> Completed {
        let marker = self.start();
        self.type_modifiers();
        self.type_element();
        let mut completed = self.done(marker, TYPE_REFERENCE);
        if self.at(AND) {
            let intersection = self.precede(completed);
            self.bump();
            self.type_reference();
            let inner = self.done(intersection, INTERSECTION_TYPE);
            let outer = self.precede(inner);
            completed = self.done(outer, TYPE_REFERENCE);
        }
        completed
    }

    fn type_modifiers(&mut self) {
        let suspend =
            |p: &Self| p.at_soft(SUSPEND_KEYWORD) && matches!(p.nth(1), LPAR | IDENTIFIER);
        if !(self.at(AT) || suspend(self)) {
            return;
        }
        let list = self.start();
        loop {
            if self.at(AT) {
                self.annotation();
            } else if suspend(self) {
                self.bump_as(SUSPEND_KEYWORD);
            } else {
                break;
            }
        }
        self.done(list, MODIFIER_LIST);
    }

    /// Whether the `(` at the current position opens function type parameters.
    fn at_function_type_parameters(&self) -> bool {
        self.matching(0)
            .is_some_and(|end| self.nth(end + 1) == ARROW)
    }

    /// The position of the bracket closing the one at position `open`.
    pub(super) fn matching(&self, open: usize) -> Option<usize> {
        let mut depth = 0usize;
        let mut n = open;
        loop {
            match self.nth(n) {
                LPAR | LBRACKET | LBRACE => depth += 1,
                RPAR | RBRACKET | RBRACE => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        return Some(n);
                    }
                }
                EOF => return None,
                _ => {}
            }
            n += 1;
        }
    }

    /// Splits the `?.` token at `index` into `?` and `.`.
    pub(super) fn split_safe_access(&mut self, index: usize) {
        let mut question = self.tokens[index];
        question.kind = QUEST;
        question.len = 1;
        let mut point = question;
        point.kind = DOT;
        point.start += 1;
        point.glued = true;
        point.newline_before = false;
        self.tokens.splice(index..=index, [question, point]);
    }

    fn type_element(&mut self) {
        let mut marker = self.start();
        let mut base = None;
        if self.at(LPAR) && self.at_function_type_parameters() {
            let function = self.start();
            base = Some(self.function_type_rest(function));
        } else if self.eat(LPAR) {
            self.with_newlines(false, |p| {
                p.type_modifiers();
                p.nested((), Self::type_element);
                p.expect(RPAR, "')'");
            });
        } else if self.at_soft(DYNAMIC_KEYWORD) {
            base = Some(self.leaf_node(DYNAMIC_TYPE, DYNAMIC_KEYWORD));
        } else {
            base = Some(self.user_type());
        }
        loop {
            if self.at(SAFE_ACCESS) && self.nth(1) == LPAR {
                self.split_safe_access(self.pos);
            }
            if !self.eat(QUEST) {
                break;
            }
            let nullable = self.done(marker, NULLABLE_TYPE);
            base = Some(nullable);
            marker = self.precede(nullable);
        }
        if self.at(DOT)
            && self.nth(1) == LPAR
            && self.pos != self.receiver_end
            && let Some(receiver) = base
        {
            let reference = self.precede(receiver);
            let reference = self.done(reference, TYPE_REFERENCE);
            let wrapper = self.precede(reference);
            let wrapper = self.done(wrapper, FUNCTION_TYPE_RECEIVER);
            let function = self.precede(wrapper);
            self.bump();
            self.function_type_rest(function);
        }
    }

    fn function_type_rest(&mut self, function: super::Marker) -> Completed {
        let list = self.start();
        self.with_newlines(false, |p| {
            p.expect(LPAR, "'('");
            while !p.eof() && !p.at(RPAR) {
                let parameter = p.start();
                if p.nth(1) == COLON {
                    p.expect(IDENTIFIER, "a name");
                    p.bump();
                }
                p.type_reference();
                p.done(parameter, VALUE_PARAMETER);
                if !p.eat(COMMA) {
                    break;
                }
            }
            p.expect(RPAR, "')'");
        });
        self.done(list, VALUE_PARAMETER_LIST);
        self.expect(ARROW, "'->'");
        self.type_reference();
        self.done(function, FUNCTION_TYPE)
    }

    pub(super) fn user_type(&mut self) -> Completed {
        let marker = self.start();
        self.type_segment();
        let mut completed = self.done(marker, USER_TYPE);
        while self.at(DOT) && self.nth(1) == IDENTIFIER && self.pos != self.receiver_end {
            let qualified = self.precede(completed);
            self.bump();
            self.type_segment();
            completed = self.done(qualified, USER_TYPE);
        }
        completed
    }

    fn type_segment(&mut self) {
        let reference = self.start();
        self.expect(IDENTIFIER, "a type");
        self.done(reference, REFERENCE_EXPRESSION);
        if self.at(LT) {
            self.type_arguments();
        }
    }

    pub(super) fn type_arguments(&mut self) {
        let list = self.start();
        self.expect(LT, "'<'");
        self.with_newlines(false, |p| {
            while !p.eof() && !p.at(GT) {
                let projection = p.start();
                if matches!(p.current(), IN_KEYWORD) || p.at_variance() {
                    let modifiers = p.start();
                    let keyword = p.nth_soft(0).unwrap_or(IN_KEYWORD);
                    p.bump_as(keyword);
                    p.done(modifiers, MODIFIER_LIST);
                }
                if !p.eat(MUL) {
                    p.type_reference();
                }
                p.done(projection, TYPE_PROJECTION);
                if !p.eat(COMMA) {
                    break;
                }
            }
            p.expect(GT, "'>'");
        });
        self.done(list, TYPE_ARGUMENT_LIST);
    }

    fn at_variance(&self) -> bool {
        self.at_soft(OUT_KEYWORD) && !matches!(self.nth(1), GT | COMMA | DOT)
    }

    pub(super) fn type_parameters(&mut self) {
        let list = self.start();
        self.expect(LT, "'<'");
        self.with_newlines(false, |p| {
            while !p.eof() && !p.at(GT) {
                let parameter = p.start();
                p.modifiers();
                p.expect(IDENTIFIER, "a type parameter name");
                if p.eat(COLON) {
                    p.type_reference();
                }
                p.done(parameter, TYPE_PARAMETER);
                if !p.eat(COMMA) {
                    break;
                }
            }
            p.expect(GT, "'>'");
        });
        self.done(list, TYPE_PARAMETER_LIST);
    }

    /// `where T : A, T : B`, if present.
    pub(super) fn type_constraints(&mut self) {
        if !self.at_soft(WHERE_KEYWORD) {
            return;
        }
        self.bump_as(WHERE_KEYWORD);
        let list = self.start();
        loop {
            let constraint = self.start();
            while self.at(AT) {
                self.annotation();
            }
            let reference = self.start();
            self.expect(IDENTIFIER, "a type parameter name");
            self.done(reference, REFERENCE_EXPRESSION);
            self.expect(COLON, "':'");
            self.type_reference();
            self.done(constraint, TYPE_CONSTRAINT);
            if !self.eat(COMMA) {
                break;
            }
        }
        self.done(list, TYPE_CONSTRAINT_LIST);
    }
}
