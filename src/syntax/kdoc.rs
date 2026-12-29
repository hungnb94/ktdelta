//! KDoc comments as a small tree of kinds and byte lengths, shaped like the
//! Kotlin compiler's KDoc PSI.

use super::SyntaxKind::{self, *};

#[derive(Debug, PartialEq, Eq)]
pub enum KDocElement {
    Token(SyntaxKind, usize),
    Node(SyntaxKind, Vec<KDocElement>),
}

use KDocElement::{Node, Token};

/// Keeps the nesting of qualified names, which is recursed over, bounded.
const MAX_NAME_PARTS: usize = 64;

impl KDocElement {
    pub fn kind(&self) -> SyntaxKind {
        match self {
            Token(kind, _) | Node(kind, _) => *kind,
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Token(_, len) => *len,
            Node(_, children) => children.iter().map(KDocElement::len).sum(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Returns the children of the `KDOC` node for a comment starting with `/**`.
pub fn parse(comment: &str) -> Vec<KDocElement> {
    let terminated = comment.len() >= 5 && comment.ends_with("*/");
    let body_end = if terminated {
        comment.len() - 2
    } else {
        comment.len()
    };
    let mut builder = Builder::default();
    lex_body(&comment[3.min(body_end)..body_end], &mut builder);
    builder.close_tag();
    builder.close_section();

    let mut children = vec![Token(KDOC_START, 3.min(comment.len()))];
    children.append(&mut builder.done);
    if terminated {
        children.push(Token(KDOC_END, 2));
    }
    children
}

#[derive(Default)]
struct Builder {
    done: Vec<KDocElement>,
    section: Option<Vec<KDocElement>>,
    tag: Option<Vec<KDocElement>>,
    pending_space: usize,
}

impl Builder {
    fn space(&mut self, len: usize) {
        self.pending_space += len;
    }

    fn target(&mut self) -> &mut Vec<KDocElement> {
        if let Some(tag) = &mut self.tag {
            tag
        } else if let Some(section) = &mut self.section {
            section
        } else {
            &mut self.done
        }
    }

    fn flush_space(&mut self) {
        let len = std::mem::take(&mut self.pending_space);
        if len > 0 {
            self.target().push(Token(WHITE_SPACE, len));
        }
    }

    fn push(&mut self, element: KDocElement) {
        self.flush_space();
        if self.section.is_none() {
            self.section = Some(Vec::new());
        }
        let target = self.target();
        match (target.last_mut(), &element) {
            (Some(Token(KDOC_TEXT, total)), Token(KDOC_TEXT, len)) => *total += len,
            _ => target.push(element),
        }
    }

    fn close_tag(&mut self) {
        if let Some(tag) = self.tag.take() {
            self.target().push(Node(KDOC_TAG, tag));
        }
    }

    fn close_section(&mut self) {
        if let Some(section) = self.section.take() {
            self.done.push(Node(KDOC_SECTION, section));
        }
    }

    fn open_tag(&mut self, name: &str) {
        self.close_tag();
        if matches!(name, "@constructor" | "@property") {
            self.close_section();
        }
        self.flush_space();
        if self.section.is_none() {
            self.section = Some(Vec::new());
        }
        self.tag = Some(vec![Token(KDOC_TAG_NAME, name.len())]);
    }

    fn finish_space(&mut self) {
        let len = std::mem::take(&mut self.pending_space);
        if len > 0 {
            self.close_tag();
            self.close_section();
            self.done.push(Token(WHITE_SPACE, len));
        }
    }
}

#[derive(Default)]
struct BlockState {
    fence: Option<&'static str>,
    previous_blank: bool,
    in_indented_code: bool,
}

fn lex_body(body: &str, builder: &mut Builder) {
    let mut state = BlockState {
        previous_blank: true,
        ..BlockState::default()
    };
    for (index, line) in body.split('\n').enumerate() {
        if index > 0 {
            builder.space(1);
        }
        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        let mut rest = line;
        if index > 0 {
            builder.space(indent);
            rest = &line[indent..];
            if let Some(after) = rest.strip_prefix('*') {
                builder.push(Token(KDOC_LEADING_ASTERISK, 1));
                rest = after;
            }
        }
        let trimmed = rest.trim_end_matches([' ', '\t']);
        lex_line(trimmed, &mut state, builder);
        builder.space(rest.len() - trimmed.len());
    }
    builder.finish_space();
}

fn lex_line(line: &str, state: &mut BlockState, builder: &mut Builder) {
    let content = line.trim_start_matches([' ', '\t']);
    let leading = line.len() - content.len();
    if content.is_empty() {
        builder.space(line.len());
        state.previous_blank = true;
        return;
    }
    if let Some(fence) = state.fence {
        if content.starts_with(fence) {
            state.fence = None;
            builder.push(Token(KDOC_TEXT, line.len()));
        } else {
            builder.push(Token(KDOC_CODE_BLOCK_TEXT, line.len()));
        }
        return;
    }
    if leading >= 5 && (state.previous_blank || state.in_indented_code) {
        state.in_indented_code = true;
        state.previous_blank = false;
        builder.push(Token(KDOC_CODE_BLOCK_TEXT, line.len()));
        return;
    }
    state.in_indented_code = false;
    state.previous_blank = false;
    state.fence = ["```", "~~~"]
        .into_iter()
        .find(|fence| content.starts_with(fence) && !content[3..].contains(fence));

    if let Some(name) = tag_name(content) {
        if leading > 0 {
            builder.space(leading);
        }
        builder.open_tag(name);
        lex_after_tag(name, &content[name.len()..], builder);
        return;
    }
    if leading > 0 {
        builder.push(Token(KDOC_TEXT, leading));
    }
    lex_inline(content, builder);
}

/// The `@name` that `content` starts with.
fn tag_name(content: &str) -> Option<&str> {
    let tag = content.strip_prefix('@')?;
    let len = 1 + tag
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(tag.len());
    (len > 1).then(|| &content[..len])
}

fn lex_after_tag(name: &str, rest: &str, builder: &mut Builder) {
    let content = rest.trim_start_matches([' ', '\t']);
    builder.space(rest.len() - content.len());
    let takes_reference = matches!(
        name,
        "@param" | "@see" | "@sample" | "@throws" | "@exception" | "@property"
    );
    let mut consumed = 0;
    if takes_reference && !content.starts_with('[') {
        let end = content.find([' ', '\t']).unwrap_or(content.len());
        if let Some(name_node) = qualified_name(&content[..end]) {
            builder.push(Node(KDOC_MARKDOWN_LINK, vec![name_node]));
            consumed = end;
        }
    }
    lex_inline(&content[consumed..], builder);
}

fn qualified_name(text: &str) -> Option<KDocElement> {
    if text.split('.').nth(MAX_NAME_PARTS).is_some() {
        return None;
    }
    let mut node: Option<KDocElement> = None;
    for part in text.split('.') {
        let valid = (part.len() > 2 && part.starts_with('`') && part.ends_with('`'))
            || (part.starts_with(|c: char| c == '_' || c.is_alphabetic())
                && part.chars().all(|c| c == '_' || c.is_alphanumeric()));
        if !valid {
            return None;
        }
        let identifier = Token(IDENTIFIER, part.len());
        node = Some(match node {
            None => Node(KDOC_NAME, vec![identifier]),
            Some(qualifier) => Node(KDOC_NAME, vec![qualifier, Token(DOT, 1), identifier]),
        });
    }
    node
}

fn lex_inline(text: &str, builder: &mut Builder) {
    let bytes = text.as_bytes();
    let mut pos = 0;
    let mut plain = 0;
    while pos < bytes.len() {
        let found = match bytes[pos] {
            b'\\' if bytes.get(pos + 1).is_some_and(u8::is_ascii_punctuation) => {
                Some((Token(KDOC_MARKDOWN_ESCAPED_CHAR, 2), 2))
            }
            b'`' => {
                if let Some(close) = text[pos + 1..].find('`') {
                    pos += close + 2;
                    continue;
                }
                None
            }
            b'[' => link_at(&text[pos..]),
            _ => None,
        };
        match found {
            Some((element, len)) => {
                if pos > plain {
                    builder.push(Token(KDOC_TEXT, pos - plain));
                }
                builder.push(element);
                pos += len;
                plain = pos;
            }
            None => pos += 1,
        }
    }
    if bytes.len() > plain {
        builder.push(Token(KDOC_TEXT, bytes.len() - plain));
    }
}

fn link_at(text: &str) -> Option<(KDocElement, usize)> {
    let close = text.find(']')?;
    let after = &text[close + 1..];
    if let Some(target) = after.strip_prefix('(') {
        let end = close + 2 + target.find(')')?;
        return Some((Token(KDOC_MARKDOWN_INLINE_LINK, end + 1), end + 1));
    }
    if after.starts_with('[') {
        return None;
    }
    let name = qualified_name(&text[1..close])?;
    let link = Node(
        KDOC_MARKDOWN_LINK,
        vec![Token(LBRACKET, 1), name, Token(RBRACKET, 1)],
    );
    Some((link, close + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total(children: &[KDocElement]) -> usize {
        children.iter().map(KDocElement::len).sum()
    }

    fn flatten(children: &[KDocElement], out: &mut Vec<SyntaxKind>) {
        for child in children {
            out.push(child.kind());
            if let Node(_, nested) = child {
                flatten(nested, out);
            }
        }
    }

    fn kinds(comment: &str) -> Vec<SyntaxKind> {
        let children = parse(comment);
        assert_eq!(total(&children), comment.len(), "{comment:?}");
        let mut out = Vec::new();
        flatten(&children, &mut out);
        out
    }

    #[test]
    fn single_line() {
        assert_eq!(
            kinds("/** Text */"),
            [KDOC_START, KDOC_SECTION, KDOC_TEXT, WHITE_SPACE, KDOC_END]
        );
    }

    #[test]
    fn tags_and_links() {
        let all = kinds("/**\n * See [a.b].\n *\n * @param x the [X]\n */");
        assert!(all.contains(&KDOC_TAG));
        assert!(all.contains(&KDOC_TAG_NAME));
        assert_eq!(all.iter().filter(|&&k| k == KDOC_MARKDOWN_LINK).count(), 3);
    }

    #[test]
    fn property_tag_opens_a_new_section() {
        let all = kinds("/**\n * A\n * @property a b\n */");
        assert_eq!(all.iter().filter(|&&k| k == KDOC_SECTION).count(), 2);
    }

    #[test]
    fn code_blocks_hold_no_links() {
        let all = kinds("/**\n * ```\n * [a]\n * ```\n */");
        assert!(all.contains(&KDOC_CODE_BLOCK_TEXT));
        assert!(!all.contains(&KDOC_MARKDOWN_LINK));
    }

    #[test]
    fn unterminated_and_empty_comments_keep_all_bytes() {
        for comment in ["/**", "/** a", "/**/ ", "/***/", "/**\n\n*/"] {
            kinds(comment);
        }
    }
}
