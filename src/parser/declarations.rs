//! Classes, functions, properties and the other declarations.

use crate::syntax::SyntaxKind::{self, *};

use super::Parser;

impl Parser<'_> {
    /// A top level or class member declaration.
    pub(super) fn member(&mut self) {
        self.declaration(false);
    }

    /// Whether the modifiers and annotations ahead lead to a declaration.
    pub(super) fn at_declaration(&self) -> bool {
        let mut n = 0;
        let mut companion = false;
        loop {
            if let Some(modifier) = self.nth_modifier(n) {
                companion |= modifier == COMPANION_KEYWORD;
                n += 1;
                continue;
            }
            match self.nth(n) {
                CLASS_KEYWORD | INTERFACE_KEYWORD | VAL_KEYWORD | VAR_KEYWORD
                | TYPEALIAS_KEYWORD => return true,
                OBJECT_KEYWORD => return companion || self.nth(n + 1) == IDENTIFIER,
                FUN_KEYWORD => {
                    return self.nth(n + 1) != LPAR
                        || self
                            .matching(n + 1)
                            .is_some_and(|end| self.nth(end + 1) == DOT);
                }
                AT => match self.after_annotation(n) {
                    Some(after) => n = after,
                    None => return false,
                },
                IDENTIFIER if self.nth_soft(n) == Some(CONTEXT_KEYWORD) => {
                    match self.matching(n + 1) {
                        Some(end) if self.nth(n + 1) == LPAR => n = end + 1,
                        _ => return false,
                    }
                }
                _ => return false,
            }
        }
    }

    /// The position following the annotation starting at position `at`.
    fn after_annotation(&self, at: usize) -> Option<usize> {
        let mut n = at + 1;
        if self.nth(n + 1) == COLON {
            n += 2;
        }
        if self.nth(n) == LBRACKET {
            return self.matching(n).map(|end| end + 1);
        }
        n += 1;
        while self.nth(n) == DOT {
            n += 2;
        }
        if self.nth(n) == LT {
            let mut depth = 0usize;
            loop {
                match self.nth(n) {
                    LT => depth += 1,
                    GT => depth = depth.saturating_sub(1),
                    EOF => return None,
                    _ => {}
                }
                n += 1;
                if depth == 0 {
                    break;
                }
            }
        }
        if self.nth(n) == LPAR && self.glued(n) {
            n = self.matching(n)? + 1;
        }
        Some(n)
    }

    /// Parses one declaration. A `local` one leaves `;` to the block.
    pub(super) fn declaration(&mut self, local: bool) {
        self.nested((), |p| p.unguarded_declaration(local));
    }

    fn unguarded_declaration(&mut self, local: bool) {
        let marker = self.start();
        let is_enum = self.has_modifier_ahead(ENUM_KEYWORD);
        self.modifiers();
        let kind = match self.current() {
            CLASS_KEYWORD | INTERFACE_KEYWORD => {
                self.class_rest(is_enum);
                CLASS
            }
            OBJECT_KEYWORD => {
                self.object_rest();
                OBJECT_DECLARATION
            }
            FUN_KEYWORD => {
                self.function_rest();
                FUN
            }
            VAL_KEYWORD | VAR_KEYWORD => self.property_rest(local),
            TYPEALIAS_KEYWORD => {
                self.type_alias_rest(local);
                TYPEALIAS
            }
            _ if self.at_soft(CONSTRUCTOR_KEYWORD) => {
                self.secondary_constructor_rest();
                SECONDARY_CONSTRUCTOR
            }
            _ if self.at_soft(INIT_KEYWORD) => {
                self.bump_as(INIT_KEYWORD);
                self.block();
                CLASS_INITIALIZER
            }
            _ => {
                self.fail("expecting a declaration");
                ERROR_ELEMENT
            }
        };
        self.done(marker, kind);
    }

    fn has_modifier_ahead(&self, keyword: SyntaxKind) -> bool {
        let mut n = 0;
        loop {
            if let Some(modifier) = self.nth_modifier(n) {
                if modifier == keyword {
                    return true;
                }
                n += 1;
            } else if self.nth(n) == AT {
                match self.after_annotation(n) {
                    Some(after) => n = after,
                    None => return false,
                }
            } else {
                return false;
            }
        }
    }

    fn class_rest(&mut self, is_enum: bool) {
        self.bump();
        self.expect(IDENTIFIER, "a class name");
        if self.at(LT) {
            self.type_parameters();
        }
        self.primary_constructor();
        self.super_types();
        self.type_constraints();
        if self.at(LBRACE) {
            self.class_body(is_enum);
        }
    }

    fn primary_constructor(&mut self) {
        let explicit = self.at_soft(CONSTRUCTOR_KEYWORD);
        let modified =
            (self.at(AT) || self.nth_modifier(0).is_some()) && self.leads_to_constructor();
        if !(explicit || modified || self.at(LPAR)) {
            return;
        }
        let marker = self.start();
        if !self.at(LPAR) {
            self.modifiers();
            if self.at_soft(CONSTRUCTOR_KEYWORD) {
                self.bump_as(CONSTRUCTOR_KEYWORD);
            }
        }
        self.value_parameters();
        self.done(marker, PRIMARY_CONSTRUCTOR);
    }

    fn leads_to_constructor(&self) -> bool {
        let mut n = 0;
        loop {
            if self.nth_soft(n) == Some(CONSTRUCTOR_KEYWORD) {
                return true;
            }
            if self.nth(n) == AT {
                match self.after_annotation(n) {
                    Some(after) => n = after,
                    None => return false,
                }
            } else if self.nth_modifier(n).is_some() {
                n += 1;
            } else {
                return false;
            }
        }
    }

    fn super_types(&mut self) {
        if self.eat(COLON) {
            self.object_super_types();
        }
    }

    pub(super) fn object_super_types(&mut self) {
        let list = self.start();
        loop {
            let entry = self.start();
            let callee = self.start();
            self.type_reference();
            let kind = if self.at(LPAR) {
                self.done(callee, CONSTRUCTOR_CALLEE);
                self.value_arguments();
                SUPER_TYPE_CALL_ENTRY
            } else if self.at_soft(BY_KEYWORD) {
                self.bump_as(BY_KEYWORD);
                self.delegate_expression();
                DELEGATED_SUPER_TYPE_ENTRY
            } else {
                SUPER_TYPE_ENTRY
            };
            self.done(entry, kind);
            if !self.eat(COMMA) {
                break;
            }
        }
        self.done(list, SUPER_TYPE_LIST);
    }

    pub(super) fn class_body(&mut self, is_enum: bool) {
        let body = self.start();
        self.expect(LBRACE, "'{'");
        self.with_newlines(true, |p| {
            if is_enum {
                p.enum_entries();
            }
            while !p.eof() && !p.at(RBRACE) {
                if !p.eat(SEMICOLON) {
                    p.member();
                }
            }
            p.expect(RBRACE, "'}'");
        });
        self.done(body, CLASS_BODY);
    }

    fn enum_entries(&mut self) {
        while self.at(AT) || self.at(IDENTIFIER) {
            let entry = self.start();
            self.modifiers();
            self.expect(IDENTIFIER, "an enum entry name");
            if self.at(LPAR) {
                let initializer = self.start();
                let call = self.start();
                let callee = self.start();
                let reference = self.start();
                self.done(reference, ENUM_ENTRY_SUPERCLASS_REFERENCE_EXPRESSION);
                self.done(callee, CONSTRUCTOR_CALLEE);
                self.value_arguments();
                self.done(call, SUPER_TYPE_CALL_ENTRY);
                self.done(initializer, INITIALIZER_LIST);
            }
            if self.at(LBRACE) {
                self.class_body(false);
            }
            let more = self.eat(COMMA);
            let ended = self.eat(SEMICOLON);
            self.done(entry, ENUM_ENTRY);
            if ended || !more {
                break;
            }
        }
    }

    fn object_rest(&mut self) {
        self.bump();
        if self.at(IDENTIFIER) && !self.newline_before() {
            self.bump();
        }
        self.super_types();
        self.type_constraints();
        if self.at(LBRACE) {
            self.class_body(false);
        }
    }

    pub(super) fn value_parameters(&mut self) {
        let list = self.start();
        self.expect(LPAR, "'('");
        self.with_newlines(false, |p| {
            while !p.eof() && !p.at(RPAR) {
                p.value_parameter();
                if !p.eat(COMMA) {
                    break;
                }
            }
            p.expect(RPAR, "')'");
        });
        self.done(list, VALUE_PARAMETER_LIST);
    }

    fn value_parameter(&mut self) {
        let parameter = self.start();
        self.modifiers();
        if self.at(VAL_KEYWORD) || self.at(VAR_KEYWORD) {
            self.bump();
        }
        self.expect(IDENTIFIER, "a parameter name");
        if self.eat(COLON) {
            self.type_reference();
        }
        if self.eat(EQ) {
            self.expression();
        }
        self.done(parameter, VALUE_PARAMETER);
    }

    /// The position of the dot that ends a receiver type, if there is one.
    fn receiver_dot(&self) -> Option<usize> {
        let mut depth = 0usize;
        let mut dot = None;
        for n in 0.. {
            let kind = self.nth(n);
            if n > 0
                && depth == 0
                && self.nth_newline_before(n)
                && !matches!(kind, DOT | SAFE_ACCESS)
            {
                break;
            }
            match kind {
                LPAR if depth == 0 && n > 0 && self.nth(n - 1) == IDENTIFIER => break,
                LPAR | LT => depth += 1,
                RPAR | GT => depth = depth.saturating_sub(1),
                DOT | SAFE_ACCESS if depth == 0 => dot = Some(n),
                COLON | EQ | LBRACE | SEMICOLON | RBRACE if depth == 0 => break,
                IDENTIFIER if depth == 0 && n > 0 && self.nth_soft(n) == Some(BY_KEYWORD) => break,
                EOF => break,
                _ => {}
            }
        }
        dot
    }

    /// The receiver type and dot of an extension declaration, if present.
    fn receiver(&mut self) {
        let Some(dot) = self.receiver_dot() else {
            return;
        };
        let index = self.pos + dot;
        if self.tokens[index].kind == SAFE_ACCESS {
            let both = self.tokens[index];
            let mut question = both;
            question.kind = QUEST;
            question.len = 1;
            let mut point = both;
            point.kind = DOT;
            point.start += 1;
            point.len = 1;
            point.glued = true;
            point.newline_before = false;
            self.tokens.splice(index..=index, [question, point]);
        }
        let end = index + usize::from(self.tokens[index].kind == QUEST);
        let previous = std::mem::replace(&mut self.receiver_end, end);
        self.type_reference();
        self.receiver_end = previous;
        self.expect(DOT, "'.'");
    }

    fn function_rest(&mut self) {
        self.bump();
        if self.at(LT) {
            self.type_parameters();
        }
        self.receiver();
        if self.at(IDENTIFIER) {
            self.bump();
        }
        self.value_parameters();
        if self.eat(COLON) {
            self.type_reference();
        }
        self.type_constraints();
        self.function_body();
    }

    pub(super) fn function_body(&mut self) {
        if self.at(LBRACE) {
            self.block();
        } else if self.eat(EQ) {
            self.expression();
        }
    }

    fn property_rest(&mut self, local: bool) -> SyntaxKind {
        self.bump();
        if self.at(LT) {
            self.type_parameters();
        }
        let destructuring =
            self.at(LPAR) && !self.matching(0).is_some_and(|end| self.nth(end + 1) == DOT);
        if destructuring {
            self.destructuring_entries();
        } else {
            self.receiver();
            self.expect(IDENTIFIER, "a property name");
            if self.eat(COLON) {
                self.type_reference();
            }
        }
        self.type_constraints();
        if self.eat(EQ) {
            self.expression();
        } else if self.at_soft(BY_KEYWORD) {
            let delegate = self.start();
            self.bump_as(BY_KEYWORD);
            self.delegate_expression();
            self.done(delegate, PROPERTY_DELEGATE);
        }
        if destructuring {
            return DESTRUCTURING_DECLARATION;
        }
        if !local {
            self.accessors();
            self.eat(SEMICOLON);
        }
        PROPERTY
    }

    pub(super) fn destructuring_entries(&mut self) {
        self.expect(LPAR, "'('");
        self.with_newlines(false, |p| {
            while !p.eof() && !p.at(RPAR) {
                let entry = p.start();
                p.modifiers();
                p.expect(IDENTIFIER, "a name");
                if p.eat(COLON) {
                    p.type_reference();
                }
                p.done(entry, DESTRUCTURING_DECLARATION_ENTRY);
                if !p.eat(COMMA) {
                    break;
                }
            }
            p.expect(RPAR, "')'");
        });
    }

    fn at_accessor(&self) -> bool {
        let mut n = usize::from(self.nth(0) == SEMICOLON);
        loop {
            if self.nth(n) == AT {
                match self.after_annotation(n) {
                    Some(after) => n = after,
                    None => return false,
                }
            } else if self.nth_modifier(n).is_some() {
                n += 1;
            } else {
                break;
            }
        }
        matches!(self.nth_soft(n), Some(GET_KEYWORD | SET_KEYWORD))
            && (self.nth(n + 1) == LPAR
                || self.nth_newline_before(n + 1)
                || matches!(self.nth(n + 1), SEMICOLON | RBRACE | EOF))
    }

    fn accessors(&mut self) {
        while self.at_accessor() {
            self.eat(SEMICOLON);
            let accessor = self.start();
            self.modifiers();
            let setter = self.at_soft(SET_KEYWORD);
            self.bump_as(if setter { SET_KEYWORD } else { GET_KEYWORD });
            if self.at(LPAR) {
                self.bump();
                self.with_newlines(false, |p| {
                    if setter && !p.at(RPAR) {
                        let list = p.start();
                        p.value_parameter();
                        p.eat(COMMA);
                        p.done(list, VALUE_PARAMETER_LIST);
                    }
                    p.expect(RPAR, "')'");
                });
                if self.eat(COLON) {
                    self.type_reference();
                }
                self.function_body();
            }
            self.done(accessor, PROPERTY_ACCESSOR);
        }
    }

    fn type_alias_rest(&mut self, local: bool) {
        self.bump();
        self.expect(IDENTIFIER, "a type alias name");
        if self.at(LT) {
            self.type_parameters();
        }
        self.expect(EQ, "'='");
        self.type_reference();
        if !local {
            self.eat(SEMICOLON);
        }
    }

    fn secondary_constructor_rest(&mut self) {
        self.bump_as(CONSTRUCTOR_KEYWORD);
        self.value_parameters();
        if self.eat(COLON) {
            let call = self.start();
            let reference = self.start();
            if self.at(THIS_KEYWORD) || self.at(SUPER_KEYWORD) {
                self.bump();
            } else {
                self.fail("expecting 'this' or 'super'");
            }
            self.done(reference, CONSTRUCTOR_DELEGATION_REFERENCE);
            self.value_arguments();
            self.done(call, CONSTRUCTOR_DELEGATION_CALL);
        }
        if self.at(LBRACE) {
            self.block();
        }
    }
}
