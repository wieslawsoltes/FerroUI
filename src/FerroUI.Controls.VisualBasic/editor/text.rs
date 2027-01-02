//! The source of a module, with places in bytes as the compiler has them and in UTF-16 units as the
//! text editor has them.

use ferroui_visualbasic_syntax::Span;
use std::ops::Range;

/// A state of a text.
#[derive(Debug, Default)]
pub(super) struct SourceText {
    pub text: String,
    is_ascii: bool,
}

impl SourceText {
    pub fn new(text: String) -> Self {
        let is_ascii = text.is_ascii();
        Self { text, is_ascii }
    }

    /// The place in bytes of a place of the editor.
    pub fn byte_of(&self, offset: usize) -> usize {
        if self.is_ascii {
            return offset.min(self.text.len());
        }
        let mut left = offset;
        for (at, character) in self.text.char_indices() {
            if left == 0 {
                return at;
            }
            left = left.saturating_sub(character.len_utf16());
        }
        self.text.len()
    }

    /// The place of the editor for a place in bytes.
    pub fn offset_of(&self, byte: usize) -> usize {
        if self.is_ascii {
            return byte.min(self.text.len());
        }
        self.text.char_indices().take_while(|(at, _)| *at < byte).map(|(_, character)| character.len_utf16()).sum()
    }

    /// The place of the editor for a piece of the source.
    pub fn range_of(&self, span: Span) -> Range<usize> {
        let start = self.offset_of(span.start as usize);
        start..self.offset_of(span.end as usize).max(start)
    }

    /// The bytes of a line, from 1, without its end.
    pub fn line(&self, number: usize) -> Range<usize> {
        let mut start = 0;
        for _ in 1..number {
            match self.text[start..].find('\n') {
                Some(at) => start += at + 1,
                None => return self.text.len()..self.text.len(),
            }
        }
        let length = self.text[start..].find('\n').unwrap_or(self.text.len() - start);
        start..start + self.text[start..start + length].trim_end_matches('\r').len()
    }

    /// The same as a piece of the source.
    pub fn line_span(&self, number: usize) -> Span {
        let line = self.line(number);
        Span::new(line.start as u32, line.end as u32)
    }

    /// The number of the line with a place in bytes, from 1.
    pub fn line_at(&self, byte: usize) -> usize {
        self.text.as_bytes()[..byte.min(self.text.len())].iter().filter(|own| **own == b'\n').count() + 1
    }

    /// The name or the member, such as `Range.Value`, around a place in bytes.
    pub fn expression_at(&self, byte: usize) -> Range<usize> {
        let is_part = |character: char| character.is_alphanumeric() || character == '_';
        let byte = byte.min(self.text.len());
        if !self.text.is_char_boundary(byte) {
            return byte..byte;
        }
        let end = byte + self.text[byte..].find(|character| !is_part(character)).unwrap_or(self.text.len() - byte);
        let before = &self.text[..byte];
        let mut start = before
            .rfind(|character| !is_part(character))
            .map_or(0, |at| at + before[at..].chars().next().map_or(1, char::len_utf8));
        if start == end {
            return byte..byte;
        }
        // What is before a point belongs to it, with the brackets of its calls.
        while let Some(before) = self.text[..start].strip_suffix('.') {
            let mut rest = before;
            if rest.ends_with(')') {
                let mut depth = 0;
                let open = rest.char_indices().rev().take_while(|(_, sign)| *sign != '\n').find(|(_, sign)| {
                    depth += match sign {
                        ')' => 1,
                        '(' => -1,
                        _ => 0,
                    };
                    depth == 0
                });
                let Some((open, _)) = open else { break };
                rest = &rest[..open];
            }
            let name = rest.trim_end_matches(is_part).len();
            if name == rest.len() {
                break;
            }
            start = name;
        }
        start..end
    }
}

/// The smallest change that makes one text of another: what is replaced, and by what.
pub(super) fn difference<'a>(old: &str, new: &'a str) -> Option<(Range<usize>, &'a str)> {
    if old == new {
        return None;
    }
    let mut start = old.bytes().zip(new.bytes()).take_while(|(one, other)| one == other).count();
    while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
        start -= 1;
    }
    let most = (old.len() - start).min(new.len() - start);
    let mut end = old.bytes().rev().zip(new.bytes().rev()).take(most).take_while(|(one, other)| one == other).count();
    while !old.is_char_boundary(old.len() - end) || !new.is_char_boundary(new.len() - end) {
        end -= 1;
    }
    Some((start..old.len() - end, &new[start..new.len() - end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_converted() {
        let text = SourceText::new("a\u{e4}\u{1F600}b\nc".to_owned());
        assert_eq!(text.byte_of(4), 7);
        assert_eq!(text.offset_of(7), 4);
        assert_eq!(text.line(1), 0..8);
        assert_eq!(text.line(2), 9..10);
        assert_eq!(text.line_at(9), 2);
        assert_eq!(text.line(3), 10..10);
    }

    #[test]
    fn expressions_are_found() {
        let source = "x = Sheets(\"A.b\").Range(\"A1\").Value + y";
        let text = SourceText::new(source.to_owned());
        let at = |part: &str| &source[text.expression_at(source.find(part).unwrap() + 1)];
        assert_eq!(at("Value"), "Sheets(\"A.b\").Range(\"A1\").Value");
        assert_eq!(at("Range"), "Sheets(\"A.b\").Range");
        assert_eq!(at(" y"), "y");
        assert_eq!(at(" +"), "");
    }

    #[test]
    fn differences_are_small() {
        assert_eq!(difference("one two", "one 2 two"), Some((4..4, "2 ")));
        assert_eq!(difference("aaa", "aa"), Some((2..3, "")));
        assert_eq!(difference("\u{e4}", "\u{e5}"), Some((0..2, "\u{e5}")));
        assert_eq!(difference("x", "x"), None);
    }
}
