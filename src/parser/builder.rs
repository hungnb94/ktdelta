use crate::syntax::SyntaxKind::{self, *};
use crate::syntax::kdoc::{self, KDocElement};
use crate::syntax::lexer::Token;
use crate::syntax::{Tree, TreeBuilder};

use super::Event;
use super::binders;

enum Step {
    Open(SyntaxKind),
    Token {
        kind: SyntaxKind,
        start: u32,
        len: u32,
    },
    Close,
}

fn flatten(mut events: Vec<Event>) -> Vec<Step> {
    let mut steps = Vec::with_capacity(events.len());
    let mut kinds = Vec::new();
    for index in 0..events.len() {
        match std::mem::replace(
            &mut events[index],
            Event::Start {
                kind: None,
                forward_parent: None,
            },
        ) {
            Event::Start {
                kind,
                mut forward_parent,
            } => {
                kinds.extend(kind);
                let mut current = index;
                while let Some(offset) = forward_parent {
                    current += offset;
                    forward_parent = None;
                    if let Event::Start {
                        kind,
                        forward_parent: next,
                    } = &mut events[current]
                    {
                        kinds.extend(kind.take());
                        forward_parent = next.take();
                    }
                }
                steps.extend(kinds.drain(..).rev().map(Step::Open));
            }
            Event::Token { kind, start, len } => steps.push(Step::Token { kind, start, len }),
            Event::Finish => steps.push(Step::Close),
        }
    }
    steps
}

struct Builder<'a> {
    source: &'a str,
    raw: &'a [Token],
    next: usize,
    offset: usize,
    tree: TreeBuilder,
}

impl<'a> Builder<'a> {
    /// The raw tokens not yet emitted that lie before `end`.
    fn pending(&self, end: usize) -> &'a [Token] {
        let raw = self.raw;
        let rest = &raw[self.next..];
        let count = rest
            .iter()
            .take_while(|t| (t.start as usize) < end && super::is_trivia(t.kind))
            .count();
        &rest[..count]
    }

    fn trivia(&mut self, count: usize) {
        let raw = self.raw;
        for token in &raw[self.next..self.next + count] {
            let start = token.start as usize;
            if start >= self.offset {
                self.emit(token.kind, start, token.len as usize);
            }
        }
        self.next += count;
    }

    fn emit(&mut self, kind: SyntaxKind, start: usize, len: usize) {
        if kind == KDOC {
            self.tree.start(KDOC);
            self.kdoc(&kdoc::parse(&self.source[start..start + len]));
            self.tree.finish();
        } else {
            self.tree.token(kind, len);
        }
        self.offset = start + len;
    }

    fn kdoc(&mut self, elements: &[KDocElement]) {
        for element in elements {
            match element {
                KDocElement::Token(kind, len) => self.tree.token(*kind, *len),
                KDocElement::Node(kind, children) => {
                    self.tree.start(*kind);
                    self.kdoc(children);
                    self.tree.finish();
                }
            }
        }
    }

    /// Skips raw tokens already covered by a parser token.
    fn skip_covered(&mut self) {
        while self
            .raw
            .get(self.next)
            .is_some_and(|t| (t.start as usize) < self.offset)
        {
            self.next += 1;
        }
    }
}

pub(super) fn build(source: &str, raw: &[Token], events: Vec<Event>) -> Tree {
    let steps = flatten(events);
    let mut builder = Builder {
        source,
        raw,
        next: 0,
        offset: 0,
        tree: TreeBuilder::new(source.to_string(), FILE),
    };
    if raw.first().is_some_and(|t| t.kind == SHEBANG_COMMENT) {
        builder.trivia(1);
    }
    let mut closing = Vec::new();
    let mut index = 0;
    while index < steps.len() {
        match steps[index] {
            Step::Open(_) => {
                let opens: Vec<SyntaxKind> = steps[index..]
                    .iter()
                    .map_while(|step| match step {
                        Step::Open(kind) => Some(*kind),
                        _ => None,
                    })
                    .collect();
                index += opens.len();
                let token_start = match steps.get(index) {
                    Some(Step::Token { start, .. }) => Some(*start as usize),
                    _ => None,
                };
                open(&mut builder, &closing, &opens, token_start, &steps[index..]);
                closing.extend_from_slice(&opens);
                continue;
            }
            Step::Token { kind, start, len } => {
                builder.skip_covered();
                let count = builder.pending(start as usize).len();
                builder.trivia(count);
                builder.emit(kind, start as usize, len as usize);
                builder.skip_covered();
            }
            Step::Close => {
                if let Some(kind) = closing.pop() {
                    let following = &builder.raw[builder.next..];
                    if binders::binds_all_comments(kind, closing.last().copied()) {
                        builder.trivia(binders::all_comments_count(following));
                    } else if binders::binds_trailing(kind) {
                        builder.trivia(binders::trailing_count(source, following));
                    }
                }
                builder.tree.finish();
            }
        }
        index += 1;
    }
    builder.skip_covered();
    let count = builder.pending(source.len()).len();
    builder.trivia(count);
    builder.tree.build()
}

/// Opens a chain of nested nodes around the trivia preceding its first token.
fn open(
    builder: &mut Builder<'_>,
    ancestors: &[SyntaxKind],
    opens: &[SyntaxKind],
    token: Option<usize>,
    rest: &[Step],
) {
    let next_start = token.or_else(|| {
        rest.iter().find_map(|step| match step {
            Step::Token { start, .. } => Some(*start as usize),
            _ => None,
        })
    });
    let header = token.is_none()
        && opens
            .iter()
            .any(|&k| matches!(k, PACKAGE_DIRECTIVE | IMPORT_LIST));
    let pending: &[Token] = if header {
        &[]
    } else {
        builder.pending(next_start.unwrap_or(builder.source.len()))
    };
    let mut pending = pending;
    let mut opened = 0;
    let parent_of = |i: usize| opens[..i].last().or(ancestors.last()).copied();
    let lambda_body =
        (0..opens.len()).find(|&i| binders::binds_all_comments(opens[i], parent_of(i)));
    if let Some(i) = lambda_body {
        let split = binders::first_comment(pending).unwrap_or(pending.len());
        builder.trivia(split);
        for &kind in &opens[..=i] {
            builder.tree.start(kind);
        }
        pending = &pending[split..];
        opened = i + 1;
        if token.is_none() && opens.len() == opened {
            return;
        }
    }
    let binder = (0..opens.len()).find(|&i| {
        let outer = ancestors.iter().chain(&opens[..i]).rev().nth(1).copied();
        binders::binds_preceding(opens[i])
            && (opens[i] != VALUE_PARAMETER || binders::is_declared_parameter(parent_of(i), outer))
    });
    let split = match binder {
        Some(i) if token.is_some() || opens.len() > 1 => {
            declaration_split(builder, opens[i], parent_of(i), pending)
        }
        _ => pending.len(),
    };
    let bound = pending.len() - split;
    builder.trivia(split);
    let inner = binder.map_or(opens.len(), |i| i + 1);
    for &kind in &opens[opened..inner] {
        builder.tree.start(kind);
    }
    builder.trivia(bound);
    for &kind in &opens[inner..] {
        builder.tree.start(kind);
    }
}

/// The index in `pending` from which it belongs to the declaration `kind`.
fn declaration_split(
    builder: &Builder<'_>,
    kind: SyntaxKind,
    parent: Option<SyntaxKind>,
    pending: &[Token],
) -> usize {
    if binders::binds_doc_comment_only(kind, parent) {
        binders::doc_split(pending).unwrap_or(pending.len())
    } else {
        binders::preceding_split(builder.source, pending, builder.offset > 0)
    }
}
