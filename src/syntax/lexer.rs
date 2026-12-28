use super::SyntaxKind::{self, *};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: SyntaxKind,
    pub start: u32,
    pub len: u32,
}

impl Token {
    pub fn text<'a>(&self, source: &'a str) -> &'a str {
        &source[self.start as usize..(self.start + self.len) as usize]
    }
}

pub fn hard_keyword(text: &str) -> Option<SyntaxKind> {
    Some(match text {
        "package" => PACKAGE_KEYWORD,
        "as" => AS_KEYWORD,
        "typealias" => TYPEALIAS_KEYWORD,
        "class" => CLASS_KEYWORD,
        "this" => THIS_KEYWORD,
        "super" => SUPER_KEYWORD,
        "val" => VAL_KEYWORD,
        "var" => VAR_KEYWORD,
        "fun" => FUN_KEYWORD,
        "for" => FOR_KEYWORD,
        "null" => NULL_KEYWORD,
        "true" => TRUE_KEYWORD,
        "false" => FALSE_KEYWORD,
        "is" => IS_KEYWORD,
        "in" => IN_KEYWORD,
        "throw" => THROW_KEYWORD,
        "return" => RETURN_KEYWORD,
        "break" => BREAK_KEYWORD,
        "continue" => CONTINUE_KEYWORD,
        "object" => OBJECT_KEYWORD,
        "if" => IF_KEYWORD,
        "try" => TRY_KEYWORD,
        "else" => ELSE_KEYWORD,
        "while" => WHILE_KEYWORD,
        "do" => DO_KEYWORD,
        "when" => WHEN_KEYWORD,
        "interface" => INTERFACE_KEYWORD,
        "typeof" => TYPEOF_KEYWORD,
        _ => return None,
    })
}

pub fn soft_keyword(text: &str) -> Option<SyntaxKind> {
    Some(match text {
        "file" => FILE_KEYWORD,
        "field" => FIELD_KEYWORD,
        "property" => PROPERTY_KEYWORD,
        "receiver" => RECEIVER_KEYWORD,
        "param" => PARAM_KEYWORD,
        "setparam" => SETPARAM_KEYWORD,
        "delegate" => DELEGATE_KEYWORD,
        "import" => IMPORT_KEYWORD,
        "where" => WHERE_KEYWORD,
        "by" => BY_KEYWORD,
        "get" => GET_KEYWORD,
        "set" => SET_KEYWORD,
        "constructor" => CONSTRUCTOR_KEYWORD,
        "init" => INIT_KEYWORD,
        "abstract" => ABSTRACT_KEYWORD,
        "enum" => ENUM_KEYWORD,
        "open" => OPEN_KEYWORD,
        "inner" => INNER_KEYWORD,
        "override" => OVERRIDE_KEYWORD,
        "private" => PRIVATE_KEYWORD,
        "public" => PUBLIC_KEYWORD,
        "internal" => INTERNAL_KEYWORD,
        "protected" => PROTECTED_KEYWORD,
        "catch" => CATCH_KEYWORD,
        "out" => OUT_KEYWORD,
        "vararg" => VARARG_KEYWORD,
        "reified" => REIFIED_KEYWORD,
        "dynamic" => DYNAMIC_KEYWORD,
        "companion" => COMPANION_KEYWORD,
        "sealed" => SEALED_KEYWORD,
        "finally" => FINALLY_KEYWORD,
        "final" => FINAL_KEYWORD,
        "lateinit" => LATEINIT_KEYWORD,
        "data" => DATA_KEYWORD,
        "value" => VALUE_KEYWORD,
        "context" => CONTEXT_KEYWORD,
        "inline" => INLINE_KEYWORD,
        "noinline" => NOINLINE_KEYWORD,
        "tailrec" => TAILREC_KEYWORD,
        "external" => EXTERNAL_KEYWORD,
        "annotation" => ANNOTATION_KEYWORD,
        "crossinline" => CROSSINLINE_KEYWORD,
        "operator" => OPERATOR_KEYWORD,
        "infix" => INFIX_KEYWORD,
        "const" => CONST_KEYWORD,
        "suspend" => SUSPEND_KEYWORD,
        "expect" => EXPECT_KEYWORD,
        "actual" => ACTUAL_KEYWORD,
        _ => return None,
    })
}

pub fn lex(source: &str) -> Vec<Token> {
    let mut lexer = Lexer {
        source,
        bytes: source.as_bytes(),
        pos: 0,
        tokens: Vec::with_capacity(source.len() / 3),
        modes: Vec::new(),
    };
    lexer.run();
    lexer.tokens
}

enum Mode {
    String { raw: bool, dollars: usize },
    Template { braces: usize },
}

struct Lexer<'a> {
    source: &'a str,
    bytes: &'a [u8],
    pos: usize,
    tokens: Vec<Token>,
    modes: Vec<Mode>,
}

fn is_identifier_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

fn is_identifier_part(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

impl Lexer<'_> {
    fn peek(&self, offset: usize) -> u8 {
        self.bytes.get(self.pos + offset).copied().unwrap_or(0)
    }

    fn char_at(&self, pos: usize) -> Option<char> {
        self.source.get(pos..).and_then(|rest| rest.chars().next())
    }

    fn push(&mut self, kind: SyntaxKind, end: usize) {
        self.tokens.push(Token {
            kind,
            start: self.pos as u32,
            len: (end - self.pos) as u32,
        });
        self.pos = end;
    }

    fn take(&mut self, kind: SyntaxKind, len: usize) {
        self.push(kind, self.pos + len);
    }

    fn run(&mut self) {
        if self.bytes.starts_with(b"#!") {
            let end = self.line_end(self.pos);
            self.push(SHEBANG_COMMENT, end);
        }
        while self.pos < self.bytes.len() {
            match self.modes.last() {
                Some(&Mode::String { raw, dollars }) => self.string_part(raw, dollars),
                _ => self.code_token(),
            }
        }
    }

    fn line_end(&self, from: usize) -> usize {
        self.bytes[from..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(self.bytes.len(), |i| from + i)
    }

    fn identifier_end(&self, from: usize) -> usize {
        let mut end = from;
        while let Some(c) = self.char_at(end) {
            if !is_identifier_part(c) {
                break;
            }
            end += c.len_utf8();
        }
        end
    }

    fn backtick_end(&self, from: usize) -> Option<usize> {
        let mut end = from + 1;
        while end < self.bytes.len() {
            match self.bytes[end] {
                b'`' if end > from + 1 => return Some(end + 1),
                b'`' | b'\n' => return None,
                _ => end += 1,
            }
        }
        None
    }

    fn run_length(&self, from: usize, byte: u8) -> usize {
        self.bytes[from..]
            .iter()
            .take_while(|&&b| b == byte)
            .count()
    }

    fn string_part(&mut self, raw: bool, dollars: usize) {
        let required = dollars.max(1);
        match self.peek(0) {
            b'"' if !raw => {
                self.modes.pop();
                self.take(CLOSING_QUOTE, 1);
            }
            b'"' => {
                let quotes = self.run_length(self.pos, b'"');
                if quotes < 3 {
                    self.take(REGULAR_STRING_PART, quotes);
                } else if quotes > 3 {
                    self.take(REGULAR_STRING_PART, quotes - 3);
                } else {
                    self.modes.pop();
                    self.take(CLOSING_QUOTE, 3);
                }
            }
            b'\n' if !raw => {
                self.modes.pop();
                self.take(DANGLING_NEWLINE, 1);
            }
            b'\n' => self.take(REGULAR_STRING_PART, 1),
            b'\\' if !raw => {
                let len = match self.peek(1) {
                    b'u' => {
                        2 + self.bytes[self.pos + 2..]
                            .iter()
                            .take(4)
                            .take_while(|b| b.is_ascii_hexdigit())
                            .count()
                    }
                    b'\n' | 0 => 1,
                    _ => 1 + self.char_at(self.pos + 1).map_or(0, char::len_utf8),
                };
                self.take(ESCAPE_SEQUENCE, len);
            }
            b'$' => self.dollar(required),
            _ => {
                let mut end = self.pos + 1;
                while end < self.bytes.len() {
                    match self.bytes[end] {
                        b'"' | b'$' | b'\n' => break,
                        b'\\' if !raw => break,
                        _ => end += 1,
                    }
                }
                self.push(REGULAR_STRING_PART, end);
            }
        }
    }

    fn dollar(&mut self, required: usize) {
        let count = self.run_length(self.pos, b'$');
        if count < required {
            self.take(REGULAR_STRING_PART, count);
            return;
        }
        let after = self.pos + count;
        let next = self.char_at(after);
        let starts_entry =
            matches!(next, Some('{') | Some('`')) || next.is_some_and(is_identifier_start);
        if !starts_entry {
            self.take(REGULAR_STRING_PART, count);
            return;
        }
        if count > required {
            self.take(REGULAR_STRING_PART, count - required);
            return;
        }
        if next == Some('{') {
            self.modes.push(Mode::Template { braces: 0 });
            self.take(LONG_TEMPLATE_ENTRY_START, required + 1);
            return;
        }
        let end = if next == Some('`') {
            self.backtick_end(after)
        } else {
            Some(self.identifier_end(after))
        };
        match end {
            Some(end) => {
                self.take(SHORT_TEMPLATE_ENTRY_START, required);
                let kind = if &self.source[after..end] == "this" {
                    THIS_KEYWORD
                } else {
                    IDENTIFIER
                };
                self.push(kind, end);
            }
            None => self.take(REGULAR_STRING_PART, count),
        }
    }

    fn open_string(&mut self, dollars: usize) {
        if self.run_length(self.pos, b'"') >= 3 {
            self.modes.push(Mode::String { raw: true, dollars });
            self.take(OPEN_QUOTE, 3);
        } else {
            self.modes.push(Mode::String {
                raw: false,
                dollars,
            });
            self.take(OPEN_QUOTE, 1);
        }
    }

    fn block_comment(&mut self) {
        let kind = if self.peek(2) == b'*' && self.peek(3) != b'/' {
            KDOC
        } else {
            BLOCK_COMMENT
        };
        let mut depth = 0usize;
        let mut end = self.pos;
        while end < self.bytes.len() {
            if self.bytes[end..].starts_with(b"/*") {
                depth += 1;
                end += 2;
            } else if self.bytes[end..].starts_with(b"*/") {
                depth -= 1;
                end += 2;
                if depth == 0 {
                    break;
                }
            } else {
                end += 1;
            }
        }
        self.push(kind, end);
    }

    fn char_literal(&mut self) {
        let mut end = self.pos + 1;
        while end < self.bytes.len() {
            match self.bytes[end] {
                b'\\' if end + 1 < self.bytes.len() && self.bytes[end + 1] != b'\n' => {
                    end += 1 + self.char_at(end + 1).map_or(1, char::len_utf8);
                }
                b'\'' => {
                    self.push(CHARACTER_LITERAL, end + 1);
                    return;
                }
                b'\n' => break,
                _ => end += 1,
            }
        }
        self.push(ERROR_TOKEN, end);
    }

    fn digits_end(&self, from: usize, accept: fn(u8) -> bool) -> usize {
        let mut end = from;
        while end < self.bytes.len() && (accept(self.bytes[end]) || self.bytes[end] == b'_') {
            end += 1;
        }
        end
    }

    fn number(&mut self) {
        let dec = |b: u8| b.is_ascii_digit();
        let at = |i: usize| self.bytes.get(i).copied().unwrap_or(0);
        let mut end;
        let mut float = false;
        let radix_prefix =
            self.peek(0) == b'0' && matches!(self.peek(1), b'x' | b'X' | b'b' | b'B');
        if radix_prefix {
            end = self.digits_end(self.pos + 2, |b| b.is_ascii_hexdigit());
        } else {
            end = self.digits_end(self.pos, dec);
            if at(end) == b'.' && at(end + 1).is_ascii_digit() {
                float = true;
                end = self.digits_end(end + 1, dec);
            }
            if matches!(at(end), b'e' | b'E') {
                let sign = usize::from(matches!(at(end + 1), b'+' | b'-'));
                if at(end + 1 + sign).is_ascii_digit() {
                    float = true;
                    end = self.digits_end(end + 1 + sign, dec);
                }
            }
        }
        if !radix_prefix && matches!(at(end), b'f' | b'F') {
            float = true;
            end += 1;
        } else {
            if matches!(at(end), b'u' | b'U') {
                end += 1;
            }
            if at(end) == b'L' {
                end += 1;
            }
        }
        let kind = if float {
            FLOAT_LITERAL
        } else {
            INTEGER_LITERAL
        };
        self.push(kind, end);
    }

    fn code_token(&mut self) {
        let byte = self.peek(0);
        match byte {
            b' ' | b'\t' | b'\n' | b'\r' | 0x0c => {
                let end = self.pos
                    + self.bytes[self.pos..]
                        .iter()
                        .take_while(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0c))
                        .count();
                self.push(WHITE_SPACE, end);
            }
            b'/' if self.peek(1) == b'/' => {
                let end = self.line_end(self.pos);
                self.push(EOL_COMMENT, end);
            }
            b'/' if self.peek(1) == b'*' => self.block_comment(),
            b'"' => self.open_string(0),
            b'$' => {
                let count = self.run_length(self.pos, b'$');
                if self.peek(count) == b'"' {
                    self.take(INTERPOLATION_PREFIX, count);
                    self.open_string(count);
                } else {
                    self.take(ERROR_TOKEN, 1);
                }
            }
            b'\'' => self.char_literal(),
            b'0'..=b'9' => self.number(),
            b'.' if self.peek(1).is_ascii_digit() => self.number(),
            b'`' => match self.backtick_end(self.pos) {
                Some(end) => self.push(IDENTIFIER, end),
                None => self.take(ERROR_TOKEN, 1),
            },
            b'{' => {
                if let Some(Mode::Template { braces }) = self.modes.last_mut() {
                    *braces += 1;
                }
                self.take(LBRACE, 1);
            }
            b'}' => match self.modes.last_mut() {
                Some(Mode::Template { braces: 0 }) => {
                    self.modes.pop();
                    self.take(LONG_TEMPLATE_ENTRY_END, 1);
                }
                Some(Mode::Template { braces }) => {
                    *braces -= 1;
                    self.take(RBRACE, 1);
                }
                _ => self.take(RBRACE, 1),
            },
            _ => self.operator_or_word(),
        }
    }

    fn operator_or_word(&mut self) {
        let c = self.char_at(self.pos).unwrap_or('\0');
        if is_identifier_start(c) {
            let end = self.identifier_end(self.pos);
            let word = &self.source[self.pos..end];
            if word == "as" && self.bytes.get(end) == Some(&b'?') {
                self.push(AS_SAFE, end + 1);
            } else {
                self.push(hard_keyword(word).unwrap_or(IDENTIFIER), end);
            }
            return;
        }
        let rest = &self.bytes[self.pos..];
        if rest[0] == b'!' && (rest[1..].starts_with(b"in") || rest[1..].starts_with(b"is")) {
            let boundary = self
                .char_at(self.pos + 3)
                .is_none_or(|c| !is_identifier_part(c));
            if boundary {
                let kind = if rest[2] == b'n' { NOT_IN } else { NOT_IS };
                self.take(kind, 3);
                return;
            }
        }
        const OPERATORS: &[(&str, SyntaxKind)] = &[
            ("===", EQEQEQ),
            ("!==", EXCLEQEQEQ),
            ("..<", RANGE_UNTIL),
            ("++", PLUSPLUS),
            ("--", MINUSMINUS),
            ("+=", PLUSEQ),
            ("-=", MINUSEQ),
            ("*=", MULTEQ),
            ("/=", DIVEQ),
            ("%=", PERCEQ),
            ("->", ARROW),
            ("=>", DOUBLE_ARROW),
            ("==", EQEQ),
            ("!=", EXCLEQ),
            ("!!", EXCLEXCL),
            ("<=", LTEQ),
            (">=", GTEQ),
            ("&&", ANDAND),
            ("||", OROR),
            ("&", AND),
            ("?.", SAFE_ACCESS),
            ("?:", ELVIS),
            ("::", COLONCOLON),
            (";;", DOUBLE_SEMICOLON),
            ("..", RANGE),
            ("[", LBRACKET),
            ("]", RBRACKET),
            ("(", LPAR),
            (")", RPAR),
            (".", DOT),
            ("*", MUL),
            ("+", PLUS),
            ("-", MINUS),
            ("!", EXCL),
            ("/", DIV),
            ("%", PERC),
            ("<", LT),
            (">", GT),
            ("?", QUEST),
            (":", COLON),
            (";", SEMICOLON),
            ("=", EQ),
            ("#", HASH),
            ("@", AT),
            (",", COMMA),
        ];
        if rest.starts_with(b"?::") {
            self.take(QUEST, 1);
            return;
        }
        match OPERATORS
            .iter()
            .find(|(text, _)| rest.starts_with(text.as_bytes()))
        {
            Some(&(text, kind)) => self.take(kind, text.len()),
            None => self.take(ERROR_TOKEN, c.len_utf8()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<SyntaxKind> {
        let tokens = lex(source);
        let joined: String = tokens.iter().map(|t| t.text(source)).collect();
        assert_eq!(joined, source);
        tokens
            .iter()
            .map(|t| t.kind)
            .filter(|&k| k != WHITE_SPACE)
            .collect()
    }

    #[test]
    fn soft_keywords_are_identifiers() {
        assert_eq!(kinds("data value by"), [IDENTIFIER; 3]);
        assert_eq!(soft_keyword("data"), Some(DATA_KEYWORD));
    }

    #[test]
    fn nested_block_comments_and_kdoc() {
        assert_eq!(kinds("/* a /* b */ c */"), [BLOCK_COMMENT]);
        assert_eq!(kinds("/** doc */ /**/"), [KDOC, BLOCK_COMMENT]);
    }

    #[test]
    fn nested_string_templates() {
        assert_eq!(
            kinds(r#""a${ "b$c" }d""#),
            [
                OPEN_QUOTE,
                REGULAR_STRING_PART,
                LONG_TEMPLATE_ENTRY_START,
                OPEN_QUOTE,
                REGULAR_STRING_PART,
                SHORT_TEMPLATE_ENTRY_START,
                IDENTIFIER,
                CLOSING_QUOTE,
                LONG_TEMPLATE_ENTRY_END,
                REGULAR_STRING_PART,
                CLOSING_QUOTE,
            ]
        );
    }

    #[test]
    fn raw_and_multi_dollar_strings() {
        assert_eq!(
            kinds("\"\"\"a\n\"b\"\"\"\""),
            [
                OPEN_QUOTE,
                REGULAR_STRING_PART,
                REGULAR_STRING_PART,
                REGULAR_STRING_PART,
                REGULAR_STRING_PART,
                REGULAR_STRING_PART,
                CLOSING_QUOTE,
            ]
        );
        assert_eq!(
            kinds("$$\"$a $$b\""),
            [
                INTERPOLATION_PREFIX,
                OPEN_QUOTE,
                REGULAR_STRING_PART,
                REGULAR_STRING_PART,
                SHORT_TEMPLATE_ENTRY_START,
                IDENTIFIER,
                CLOSING_QUOTE,
            ]
        );
    }

    #[test]
    fn number_and_char_literals() {
        assert_eq!(
            kinds("1 1_000L 0xFFu 0b1010 1.5 .5 1e-3 2f"),
            [
                INTEGER_LITERAL,
                INTEGER_LITERAL,
                INTEGER_LITERAL,
                INTEGER_LITERAL,
                FLOAT_LITERAL,
                FLOAT_LITERAL,
                FLOAT_LITERAL,
                FLOAT_LITERAL,
            ]
        );
        assert_eq!(kinds("1..2"), [INTEGER_LITERAL, RANGE, INTEGER_LITERAL]);
        assert_eq!(kinds(r"'a' '\n' '\u0041'"), [CHARACTER_LITERAL; 3]);
    }

    #[test]
    fn any_input_round_trips() {
        for source in ["\"abc", "/* open", "'x", "`", "\"${", "§ ¤ \\", "$", "é.ü"] {
            kinds(source);
        }
    }
}
