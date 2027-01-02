//! A story as words, marks of paragraphs and tables, which can be compared.

use crate::content::*;
use crate::{Document, Str};
use ferroui_openxml::xml::Node;
use ferroui_openxml::{Element, Ns};
use rustc_hash::{FxHashMap, FxHasher};
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TokenKind {
    /// Letters that belong together.
    Word,
    Space,
    /// A sign, an object or a whole field.
    Other,
    /// The end of a paragraph.
    Mark,
    /// A table, or a block the model does not know.
    Block,
}

/// The smallest part of a text that is the same or is not.
#[derive(Clone, Debug)]
pub(super) struct Token {
    pub kind: TokenKind,
    /// The same number for what counts as the same.
    pub key: u32,
    /// How much it counts for a reader.
    pub weight: u32,
    pub block: u32,
    /// Where it is in the text of its paragraph.
    pub span: Range<u32>,
    /// The field of more than one paragraph that it is a part of.
    pub field: Option<u32>,
}

/// One of the two stories.
#[derive(Debug, Default)]
pub(super) struct Side {
    pub tokens: Vec<Token>,
    /// The first token of each block.
    pub starts: Vec<usize>,
    /// The first and the last mark of each field of more than one paragraph.
    pub fields: Vec<(usize, usize)>,
}

impl Side {
    pub fn tokens_of(&self, blocks: Range<usize>) -> Range<usize> {
        let start = |block: usize| self.starts.get(block).copied();
        let end = self.tokens.len();
        start(blocks.start).unwrap_or(end)..start(blocks.end).unwrap_or(end)
    }
}

/// What does not count in a comparison.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Blind {
    pub case: bool,
    pub spaces: bool,
    pub fields: bool,
    /// Every letter is compared, and not whole words.
    pub by_characters: bool,
    /// Words end where a tracked change does.
    pub by_revisions: bool,
}

/// Numbers for what was seen in both documents.
pub(super) struct Keys {
    known: FxHashMap<Vec<u16>, u32>,
    blind: Blind,
}

impl Keys {
    pub fn new(blind: Blind) -> Self {
        Self {
            known: FxHashMap::default(),
            blind,
        }
    }

    pub fn of(&mut self, name: &[u16]) -> u32 {
        if let Some(known) = self.known.get(name) {
            return *known;
        }
        let new = self.known.len() as u32;
        self.known.insert(name.to_vec(), new);
        new
    }

    fn of_hash(&mut self, kind: u16, hash: u64) -> u32 {
        let parts = [0, 16, 32, 48].map(|by| (hash >> by) as u16);
        self.of(&[0, kind, parts[0], parts[1], parts[2], parts[3]])
    }

    fn of_text(&mut self, kind: TokenKind, text: &[u16]) -> u32 {
        if kind == TokenKind::Space && self.blind.spaces {
            return self.of(&[u16::from(b' ')]);
        }
        if kind == TokenKind::Word && self.blind.case {
            let lower: Vec<u16> = char::decode_utf16(text.iter().copied())
                .flat_map(|char| char.unwrap_or('\u{FFFD}').to_lowercase())
                .flat_map(|char| char.encode_utf16(&mut [0; 2]).to_vec())
                .collect();
            return self.of(&lower);
        }
        self.of(text)
    }

    /// The tokens of a story. `tables` has the numbers of its tables: one that was changed has the
    /// same in both documents.
    pub fn tokens(&mut self, document: &Document, blocks: &[Arc<Block>], tables: &[u32]) -> Side {
        let mut tables = tables.iter().copied();
        let mut side = Side::default();
        let mut open = Vec::new();
        for (index, block) in blocks.iter().enumerate() {
            side.starts.push(side.tokens.len());
            let mut token = Token {
                kind: TokenKind::Block,
                key: 0,
                weight: 1,
                block: index as u32,
                span: 0..0,
                field: None,
            };
            match &**block {
                Block::Paragraph(paragraph) => {
                    self.paragraph(document, paragraph, &token, &mut side, &mut open);
                    let end = paragraph.len() as u32;
                    token.kind = TokenKind::Mark;
                    token.span = end..end;
                    token.key = self.of(&[0, 1]);
                }
                Block::Table(found) => {
                    let number = tables.next().unwrap_or_default();
                    token.key = self.of_hash(2, u64::from(number));
                    token.weight = weight_of(blocks_of(found));
                }
                Block::Other(other) => {
                    token.key = self.of_hash(3, hash_of(document, &other.element));
                }
            }
            side.tokens.push(token);
        }
        side
    }

    fn paragraph(
        &mut self,
        document: &Document,
        paragraph: &Paragraph,
        like: &Token,
        side: &mut Side,
        open: &mut Vec<u32>,
    ) {
        let spans: Vec<(usize, &Run)> = paragraph.spans().collect();
        let mut index = 0;
        while let Some(&(start, run)) = spans.get(index) {
            let mut end = start + run.length as usize;
            let mut token = Token {
                kind: TokenKind::Other,
                span: start as u32..end as u32,
                field: open.last().copied(),
                ..like.clone()
            };
            index += 1;
            let Content::Object(object) = &run.content else {
                // Words go on where only the looks change.
                while let Some((_, next)) = spans.get(index) {
                    if next.content.object().is_some()
                        || (self.blind.by_revisions && !is_same_revision(run, next))
                    {
                        break;
                    }
                    end += next.length as usize;
                    index += 1;
                }
                self.words(&paragraph.text[start..end], start, &token, &mut side.tokens);
                continue;
            };
            match &**object {
                // The marks of comments are not compared: they stay with what is before them.
                Object::Comment { .. } | Object::CommentNumber => {
                    match side.tokens.last_mut() {
                        Some(last) if last.block == like.block => {
                            last.span.end = end as u32;
                            continue;
                        }
                        _ => token.key = self.of(&[0, 4]),
                    }
                    token.weight = 0;
                }
                Object::FieldBegin(_) => {
                    if let Some(length) = whole_field(&spans[index - 1..]) {
                        let parts = &spans[index - 1..index - 1 + length];
                        let (last, run) = parts[length - 1];
                        end = last + run.length as usize;
                        index += length - 1;
                        token.span.end = end as u32;
                        (token.key, token.weight) = self.field(document, paragraph, parts);
                    } else {
                        let number = side.fields.len() as u32;
                        side.fields.push((side.tokens.len(), usize::MAX));
                        open.push(number);
                        token.field = Some(number);
                        token.key = self.of(&[0, object.unit()]);
                    }
                }
                Object::FieldEnd => {
                    if let Some(number) = open.pop() {
                        side.fields[number as usize].1 = side.tokens.len();
                    }
                    token.key = self.of(&[0, object.unit()]);
                }
                Object::FieldSeparator => token.key = self.of(&[0, object.unit()]),
                _ => token.key = self.object(document, object),
            }
            side.tokens.push(token);
        }
    }

    fn object(&mut self, document: &Document, object: &Object) -> u32 {
        let mut hasher = FxHasher::default();
        let kind = match object {
            Object::Drawing(drawing) => {
                (drawing.width, drawing.height).hash(&mut hasher);
                hash_element(document, &drawing.element, &mut hasher);
                5
            }
            Object::Equation(equation) => {
                hash_element(document, &equation.element, &mut hasher);
                6
            }
            Object::Note { endnote, .. } => {
                endnote.hash(&mut hasher);
                7
            }
            Object::Symbol { font, unit } => {
                (font, unit).hash(&mut hasher);
                8
            }
            Object::Ruby(ruby) => {
                for (text, _) in ruby.base.iter().chain(&ruby.text) {
                    text.hash(&mut hasher);
                }
                9
            }
            Object::Value(kind) => {
                kind.hash(&mut hasher);
                10
            }
            Object::Other(element) => {
                hash_element(document, element, &mut hasher);
                11
            }
            other => {
                other.unit().hash(&mut hasher);
                std::mem::discriminant(other).hash(&mut hasher);
                12
            }
        };
        self.of_hash(kind, hasher.finish())
    }

    /// A field is the same when its code and its result are.
    fn field(
        &mut self,
        document: &Document,
        paragraph: &Paragraph,
        parts: &[(usize, &Run)],
    ) -> (u32, u32) {
        if self.blind.fields {
            return (self.of(&[0, 13]), 1);
        }
        let mut name = vec![0, 13];
        let mut weight = 0;
        for (start, run) in parts {
            match &run.content {
                Content::Object(object) => name.push(self.object(document, object) as u16),
                content => {
                    name.extend(&paragraph.text[*start..start + run.length as usize]);
                    weight += run.length * u32::from(matches!(content, Content::Text));
                }
            }
        }
        (self.of(&name), weight.max(1))
    }

    fn words(&mut self, text: &[u16], start: usize, like: &Token, tokens: &mut Vec<Token>) {
        let mut at = 0;
        while at < text.len() {
            let (kind, length) = match self.blind.by_characters {
                true => (kind_of(char_at(text, at)), char_at(text, at).len_utf16()),
                false => word_at(text, at),
            };
            let end = at + length;
            tokens.push(Token {
                kind,
                key: self.of_text(kind, &text[at..end]),
                weight: length as u32,
                span: (start + at) as u32..(start + end) as u32,
                ..like.clone()
            });
            at = end;
        }
    }

    /// The words of blocks in an order that makes them easy to compare.
    pub fn bag(&mut self, blocks: &[Arc<Block>]) -> Vec<u32> {
        let mut bag = Vec::new();
        visit_paragraphs(blocks, &mut |paragraph| {
            let mut at = 0;
            while at < paragraph.len() {
                let (kind, length) = word_at(&paragraph.text, at);
                if kind == TokenKind::Word {
                    bag.push(self.of_text(kind, &paragraph.text[at..at + length]));
                }
                at += length;
            }
        });
        bag.sort_unstable();
        bag
    }

    /// A number for each bag.
    pub fn of_bags(&mut self, bags: &[Vec<u32>]) -> Vec<u32> {
        let of_bag = |bag: &Vec<u32>| {
            let parts = bag.iter().flat_map(|key| [*key as u16, (key >> 16) as u16]);
            self.of(&[0, 14].into_iter().chain(parts).collect::<Vec<u16>>())
        };
        bags.iter().map(of_bag).collect()
    }
}

fn is_same_revision(one: &Run, other: &Run) -> bool {
    let kinds = |run: &Run| {
        let revisions = Wrap::revisions(run.wrap.as_ref());
        revisions.map(|revision| revision.kind).collect::<Vec<_>>()
    };
    same_wrap(&one.wrap, &other.wrap) || kinds(one) == kinds(other)
}

/// The number of parts of a field that ends in its paragraph.
fn whole_field(spans: &[(usize, &Run)]) -> Option<usize> {
    let mut depth = 0;
    for (index, (_, run)) in spans.iter().enumerate() {
        match run.content.object().map(|object| &**object) {
            Some(Object::FieldBegin(_)) => depth += 1,
            Some(Object::FieldEnd) => {
                depth -= 1;
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
    }
    None
}

pub(super) fn blocks_of(table: &Table) -> impl Iterator<Item = &Arc<Block>> {
    let cells = table.rows.iter().flat_map(|row| &row.cells);
    cells.flat_map(|cell| &cell.blocks)
}

fn weight_of<'b>(blocks: impl Iterator<Item = &'b Arc<Block>>) -> u32 {
    let mut weight = 1;
    for block in blocks {
        visit_paragraphs(std::slice::from_ref(block), &mut |paragraph| {
            weight += paragraph.len() as u32;
        });
    }
    weight
}

fn char_at(text: &[u16], at: usize) -> char {
    let mut chars = char::decode_utf16(text[at..].iter().take(2).copied());
    chars.next().and_then(Result::ok).unwrap_or('\u{FFFD}')
}

/// Marks that belong to the letter before them.
fn is_combining(char: char) -> bool {
    matches!(char, '\u{300}'..='\u{36F}' | '\u{483}'..='\u{489}' | '\u{591}'..='\u{5C7}'
        | '\u{64B}'..='\u{65F}' | '\u{93C}'..='\u{94D}' | '\u{200C}' | '\u{200D}'
        | '\u{E31}'..='\u{E4E}' | '\u{1AB0}'..='\u{1AFF}' | '\u{20D0}'..='\u{20FF}'
        | '\u{FE00}'..='\u{FE0F}')
}

/// Letters that are words of their own.
fn is_ideograph(char: char) -> bool {
    matches!(char, '\u{2E80}'..='\u{2FDF}' | '\u{3005}'..='\u{3007}' | '\u{3040}'..='\u{30FF}'
        | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}'
        | '\u{FF66}'..='\u{FF9F}' | '\u{20000}'..='\u{3FFFF}')
}

fn kind_of(char: char) -> TokenKind {
    if char.is_alphanumeric() || char == '_' || is_combining(char) {
        TokenKind::Word
    } else if char.is_whitespace() {
        TokenKind::Space
    } else {
        TokenKind::Other
    }
}

/// The kind and the length of what begins at a place of a text.
fn word_at(text: &[u16], at: usize) -> (TokenKind, usize) {
    let first = char_at(text, at);
    let kind = kind_of(first);
    let mut end = at + first.len_utf16();
    if kind == TokenKind::Other || is_ideograph(first) || u32::from(first) < 0x20 {
        return (kind, end - at);
    }
    let mut last = first;
    while end < text.len() {
        let char = char_at(text, end);
        let goes_on = match kind {
            TokenKind::Space => kind_of(char) == kind && u32::from(char) >= 0x20,
            _ if is_ideograph(char) => false,
            _ if kind_of(char) == TokenKind::Word => true,
            // An apostrophe in a word, and the signs in a number.
            _ => {
                let behind = end + char.len_utf16();
                let next = (behind < text.len()).then(|| char_at(text, behind));
                match char {
                    '\'' | '\u{2019}' => next.is_some_and(char::is_alphabetic),
                    '.' | ',' => last.is_numeric() && next.is_some_and(char::is_numeric),
                    _ => false,
                }
            }
        };
        if !goes_on {
            break;
        }
        end += char.len_utf16();
        last = char;
    }
    (kind, end - at)
}

fn hash_of(document: &Document, element: &Element) -> u64 {
    let mut hasher = FxHasher::default();
    hash_element(document, element, &mut hasher);
    hasher.finish()
}

/// The content of an element without what is another number in every file. Text boxes are not in
/// it: their text is compared on its own.
fn hash_element(document: &Document, element: &Element, hasher: &mut FxHasher) {
    if element_story(element).is_some() {
        return;
    }
    (element.ns, &element.local).hash(hasher);
    for attribute in &element.attributes {
        let local: &Str = &attribute.local;
        if attribute.ns == Ns::R {
            let resource = attribute.value.parse().ok();
            match resource.and_then(|resource| document.resource_data(resource)) {
                Some((data, _)) => data.hash(hasher),
                None => local.hash(hasher),
            }
            continue;
        }
        let is_number = matches!(
            &**local,
            "id" | "name"
                | "descr"
                | "relativeHeight"
                | "anchorId"
                | "editId"
                | "shapeid"
                | "spid"
                | "ObjectID"
        );
        if !is_number {
            (local, &attribute.value).hash(hasher);
        }
    }
    for child in &element.children {
        match child {
            Node::Element(child) => hash_element(document, child, hasher),
            Node::Text(text) => text.hash(hasher),
        }
    }
}

/// Whether a token has text that a reader sees.
pub(super) fn is_seen(token: &Token) -> bool {
    !matches!(token.kind, TokenKind::Mark | TokenKind::Space) && token.weight > 0
}
