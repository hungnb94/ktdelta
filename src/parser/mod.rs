//! A recursive descent parser producing the tree shape of the Kotlin PSI. It
//! stops at the first syntax error.

mod binders;
mod builder;
mod control_flow;
mod declarations;
mod error;
mod expressions;
mod file;
mod literals;
mod modifiers;
mod types;

pub use error::SyntaxError;

use crate::syntax::SyntaxKind::{self, *};
use crate::syntax::Tree;
use crate::syntax::lexer::{self, Token};

const MAX_DEPTH: usize = 600;

/// Parses a file whose line endings are already `\n`.
pub fn parse(source: &str) -> Result<Tree, SyntaxError> {
    if u32::try_from(source.len()).is_err() {
        return Err(SyntaxError::new(source, 0, "file is too large"));
    }
    let raw = lexer::lex(source);
    if let Some((offset, message)) = error::lexical_error(source, &raw) {
        return Err(SyntaxError::new(source, offset, message));
    }
    let mut parser = Parser::new(source, &raw);
    file::file(&mut parser);
    match parser.error {
        Some((offset, message)) => Err(SyntaxError::new(source, offset, &message)),
        None => Ok(builder::build(source, &raw, parser.events)),
    }
}

#[derive(Clone, Copy, Debug)]
struct Significant {
    kind: SyntaxKind,
    start: u32,
    len: u32,
    newline_before: bool,
    glued: bool,
}

enum Event {
    Start {
        kind: Option<SyntaxKind>,
        forward_parent: Option<usize>,
    },
    Token {
        kind: SyntaxKind,
        start: u32,
        len: u32,
    },
    Finish,
}

#[derive(Clone, Copy)]
struct Marker(usize);

#[derive(Clone, Copy)]
struct Completed(usize);

struct Parser<'a> {
    source: &'a str,
    tokens: Vec<Significant>,
    pos: usize,
    events: Vec<Event>,
    error: Option<(usize, String)>,
    newlines: bool,
    brace_opens_class_body: bool,
    depth: usize,
    /// Token index of the dot ending the receiver type being parsed.
    receiver_end: usize,
    /// Token index the latest expression statement began at.
    statement_start: usize,
}

fn is_trivia(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        WHITE_SPACE | EOL_COMMENT | BLOCK_COMMENT | KDOC | SHEBANG_COMMENT
    )
}

impl<'a> Parser<'a> {
    fn new(source: &'a str, raw: &[Token]) -> Parser<'a> {
        let mut tokens = Vec::with_capacity(raw.len() / 2);
        let mut newline_before = false;
        let mut glued = true;
        for token in raw {
            if is_trivia(token.kind) {
                newline_before |= token.text(source).contains('\n');
                glued = false;
                continue;
            }
            tokens.push(Significant {
                kind: token.kind,
                start: token.start,
                len: token.len,
                newline_before,
                glued,
            });
            newline_before = false;
            glued = true;
        }
        Parser {
            source,
            events: Vec::with_capacity(tokens.len() * 2),
            tokens,
            pos: 0,
            error: None,
            newlines: true,
            brace_opens_class_body: false,
            depth: 0,
            receiver_end: usize::MAX,
            statement_start: usize::MAX,
        }
    }

    fn nth(&self, n: usize) -> SyntaxKind {
        self.tokens.get(self.pos + n).map_or(EOF, |t| t.kind)
    }

    fn current(&self) -> SyntaxKind {
        self.nth(0)
    }

    fn at(&self, kind: SyntaxKind) -> bool {
        self.current() == kind
    }

    fn eof(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    fn nth_text(&self, n: usize) -> &'a str {
        let source = self.source;
        self.tokens.get(self.pos + n).map_or("", |t| {
            &source[t.start as usize..(t.start + t.len) as usize]
        })
    }

    fn nth_soft(&self, n: usize) -> Option<SyntaxKind> {
        if self.nth(n) == IDENTIFIER {
            lexer::soft_keyword(self.nth_text(n))
        } else {
            None
        }
    }

    fn at_soft(&self, keyword: SyntaxKind) -> bool {
        self.nth_soft(0) == Some(keyword)
    }

    fn nth_newline_before(&self, n: usize) -> bool {
        self.tokens
            .get(self.pos + n)
            .is_some_and(|t| t.newline_before)
    }

    /// Whether a line break that can end an expression precedes this token.
    fn newline_before(&self) -> bool {
        self.newlines && self.nth_newline_before(0)
    }

    fn glued(&self, n: usize) -> bool {
        self.tokens.get(self.pos + n).is_some_and(|t| t.glued)
    }

    fn with_newlines<T>(&mut self, newlines: bool, parse: impl FnOnce(&mut Self) -> T) -> T {
        let previous = std::mem::replace(&mut self.newlines, newlines);
        let by_clause = std::mem::replace(&mut self.brace_opens_class_body, false);
        let result = parse(self);
        self.newlines = previous;
        self.brace_opens_class_body = by_clause;
        result
    }

    fn bump_as(&mut self, kind: SyntaxKind) {
        if let Some(token) = self.tokens.get(self.pos) {
            self.events.push(Event::Token {
                kind,
                start: token.start,
                len: token.len,
            });
            self.pos += 1;
        }
    }

    fn bump(&mut self) {
        let kind = self.current();
        self.bump_as(kind);
    }

    fn eat(&mut self, kind: SyntaxKind) -> bool {
        let found = self.at(kind);
        if found {
            self.bump();
        }
        found
    }

    fn expect(&mut self, kind: SyntaxKind, what: &str) {
        if !self.eat(kind) {
            self.fail(format!("expecting {what}"));
        }
    }

    /// Records the first error and skips to the end of the file, which ends
    /// every parsing loop.
    fn fail(&mut self, message: impl Into<String>) {
        if self.error.is_none() {
            let offset = self
                .tokens
                .get(self.pos)
                .map_or(self.source.len(), |t| t.start as usize);
            self.error = Some((offset, message.into()));
        }
        self.pos = self.tokens.len();
    }

    /// Parses one level of nesting, failing instead of exhausting the stack.
    fn nested<T>(&mut self, fallback: T, parse: impl FnOnce(&mut Self) -> T) -> T {
        if self.depth >= MAX_DEPTH {
            self.fail("nesting is too deep");
            return fallback;
        }
        self.depth += 1;
        let result = parse(self);
        self.depth -= 1;
        result
    }

    fn start(&mut self) -> Marker {
        self.events.push(Event::Start {
            kind: None,
            forward_parent: None,
        });
        Marker(self.events.len() - 1)
    }

    fn done(&mut self, marker: Marker, node: SyntaxKind) -> Completed {
        if let Some(Event::Start { kind, .. }) = self.events.get_mut(marker.0) {
            *kind = Some(node);
        }
        self.events.push(Event::Finish);
        Completed(marker.0)
    }

    /// Opens a node that will wrap the already completed one.
    fn precede(&mut self, completed: Completed) -> Marker {
        let marker = self.start();
        if let Some(Event::Start { forward_parent, .. }) = self.events.get_mut(completed.0) {
            *forward_parent = Some(marker.0 - completed.0);
        }
        marker
    }

    fn leaf_node(&mut self, node: SyntaxKind, token: SyntaxKind) -> Completed {
        let marker = self.start();
        self.bump_as(token);
        self.done(marker, node)
    }
}
