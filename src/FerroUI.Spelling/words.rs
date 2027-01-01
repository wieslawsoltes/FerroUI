//! Finds the words of running text.

use icu_segmenter::iterators::WordBreakIteratorWithWordType;
use icu_segmenter::scaffold::Utf16;
use icu_segmenter::WordSegmenter;
use std::ops::Range;

/// Which words of a text are left out besides those that are never checked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct WordOptions {
    /// Leaves out words of more than one letter that are all in capitals.
    pub skip_capitals: bool,
}

impl WordOptions {
    /// These options with [`skip_capitals`](Self::skip_capitals) set.
    pub fn with_skip_capitals(mut self, skip_capitals: bool) -> Self {
        self.skip_capitals = skip_capitals;
        self
    }
}

/// The words of a text to check, as ranges of its UTF-16 code units.
///
/// An apostrophe inside a word is a part of it, a hyphen is not. E-mail and web addresses, paths
/// and names of files, words with digits or underscores, and words in scripts that are written
/// without spaces are left out.
///
/// ```
/// let text: Vec<u16> = "Don't write to me@example.com.".encode_utf16().collect();
/// let words: Vec<String> = ferroui_spelling::words(&text)
///     .map(|word| String::from_utf16_lossy(&text[word]))
///     .collect();
/// assert_eq!(words, ["Don't", "write", "to"]);
/// ```
pub fn words(text: &[u16]) -> Words<'_> {
    words_with(text, WordOptions::default())
}

/// As [`words`], with options.
pub fn words_with(text: &[u16], options: WordOptions) -> Words<'_> {
    Words {
        text,
        options,
        next: 0,
        token: None,
    }
}

/// The iterator of [`words`].
pub struct Words<'t> {
    text: &'t [u16],
    options: WordOptions,
    /// Where the rest of the text starts.
    next: usize,
    /// The token that is being split, if it is no address.
    token: Option<Token<'t>>,
}

struct Token<'t> {
    start: usize,
    /// Where the next segment starts in the token.
    segment: usize,
    segments: WordBreakIteratorWithWordType<'static, 't, Utf16>,
}

impl std::fmt::Debug for Words<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Words")
            .field("next", &self.next)
            .finish_non_exhaustive()
    }
}

impl<'t> Words<'t> {
    /// The next word of the current token.
    fn next_in_token(&mut self) -> Option<Range<usize>> {
        let token = self.token.as_mut()?;
        for (end, kind) in token.segments.by_ref() {
            let word = token.start + token.segment..token.start + end;
            token.segment = end;
            if kind.is_word_like() {
                if let Some(word) = word_in(self.text, word, self.options) {
                    return Some(word);
                }
            }
        }
        self.token = None;
        None
    }

    /// Goes to the next text without a space in it. `false` at the end.
    fn next_token(&mut self) -> bool {
        let rest = &self.text[self.next..];
        let Some(before) = rest.iter().position(|unit| !is_space(*unit)) else {
            self.next = self.text.len();
            return false;
        };
        let start = self.next + before;
        let length = self.text[start..]
            .iter()
            .position(|unit| is_space(*unit))
            .unwrap_or(self.text.len() - start);
        self.next = start + length;
        let token: &'t [u16] = &self.text[start..self.next];
        if !is_address(token) {
            let segmenter = WordSegmenter::new_for_non_complex_scripts(Default::default());
            self.token = Some(Token {
                start,
                segment: 0,
                segments: segmenter.segment_utf16(token).iter_with_word_type(),
            });
        }
        true
    }
}

impl Iterator for Words<'_> {
    type Item = Range<usize>;

    fn next(&mut self) -> Option<Range<usize>> {
        loop {
            if let Some(word) = self.next_in_token() {
                return Some(word);
            }
            if !self.next_token() {
                return None;
            }
        }
    }
}

impl std::iter::FusedIterator for Words<'_> {}

/// The part of a segment that is a word to check.
fn word_in(text: &[u16], segment: Range<usize>, options: WordOptions) -> Option<Range<usize>> {
    let underscore = |unit: &u16| *unit == u16::from(b'_');
    let units = &text[segment.clone()];
    let before = units.iter().take_while(|unit| underscore(unit)).count();
    let after = units[before..]
        .iter()
        .rev()
        .take_while(|unit| underscore(unit))
        .count();
    let word = segment.start + before..segment.end - after;
    let (mut letters, mut capitals) = (0_usize, 0_usize);
    for ch in char::decode_utf16(text[word.clone()].iter().copied()) {
        let ch = ch.ok()?;
        if ch == '_' || ch.is_numeric() || is_without_spaces(ch) {
            return None;
        }
        letters += usize::from(ch.is_alphabetic());
        capitals += usize::from(ch.is_uppercase());
    }
    let left_out = options.skip_capitals && letters > 1 && capitals == letters;
    (letters > 0 && !left_out).then_some(word)
}

/// Whether a code unit ends a token. The object replacement character stands for a picture in the
/// text.
fn is_space(unit: u16) -> bool {
    matches!(unit, 0x200B | 0xFFFC)
        || char::from_u32(unit.into()).is_some_and(|ch| ch.is_whitespace() || ch.is_control())
}

/// Whether a letter is of a script that has no spaces between words.
fn is_without_spaces(ch: char) -> bool {
    matches!(
        u32::from(ch),
        0x0E00..=0x0FFF // Thai, Lao and Tibetan
            | 0x1000..=0x109F
            | 0x1780..=0x17FF
            | 0x1950..=0x19DF
            | 0x1A20..=0x1AAF
            | 0x3040..=0x30FF
            | 0x31F0..=0x31FF
            | 0x3400..=0x9FFF
            | 0xA9E0..=0xA9FF
            | 0xAA60..=0xAADF
            | 0xF900..=0xFAFF
            | 0xFF66..=0xFF9F
            | 0x1B000..=0x1B16F
            | 0x20000..=0x3FFFF
    )
}

/// The character of a code unit, if it is one of ASCII.
pub(crate) fn ascii(unit: u16) -> Option<u8> {
    u8::try_from(unit).ok().filter(u8::is_ascii)
}

fn is_one_of(unit: u16, characters: &str) -> bool {
    char::from_u32(unit.into()).is_some_and(|ch| characters.contains(ch))
}

fn is_letter_or_digit(unit: u16) -> bool {
    // A half of a surrogate pair counts as a letter.
    char::from_u32(unit.into()).is_none_or(char::is_alphanumeric)
}

fn starts_with(text: &[u16], start: &str) -> bool {
    text.len() >= start.len()
        && text
            .iter()
            .zip(start.bytes())
            .all(|(unit, byte)| ascii(*unit).is_some_and(|unit| unit.eq_ignore_ascii_case(&byte)))
}

/// Whether a text without spaces is an address, or the path or name of a file.
fn is_address(token: &[u16]) -> bool {
    let opening = |unit: &&u16| is_one_of(**unit, "([{<\"'“”‘’„‚«»‹›¿¡*_");
    let closing = |unit: &&u16| is_one_of(**unit, ")]}>\"'“”‘’«»‹›.,;:!?…*_");
    let token = &token[token.iter().take_while(opening).count()..];
    let token = &token[..token.len() - token.iter().rev().take_while(closing).count()];

    let (mut slash, mut dot) = (None, None);
    for (index, unit) in token.iter().enumerate() {
        let next = token.get(index + 1).copied();
        match ascii(*unit) {
            Some(b'\\') => return true,
            Some(b'@') if next.is_some_and(is_letter_or_digit) => {
                if index == 0 || is_letter_or_digit(token[index - 1]) {
                    return true;
                }
            }
            Some(b'/') => {
                if next == Some(b'/'.into()) {
                    return true;
                }
                slash.get_or_insert(index);
            }
            Some(b'.') => dot = Some(index),
            _ => {}
        }
    }
    if ["www.", "mailto:", "~/", "./", "../"]
        .iter()
        .any(|start| starts_with(token, start))
    {
        return true;
    }
    match (slash, dot) {
        (Some(0), _) => token.len() > 1,
        // and/or is no path, src/lib.rs and example.com/page are.
        (Some(_), Some(dot)) => {
            let label = |unit: &u16| is_letter_or_digit(*unit);
            dot > 0 && label(&token[dot - 1]) && token.get(dot + 1).is_some_and(label)
        }
        (None, Some(dot)) => is_dotted_name(token, dot),
        _ => false,
    }
}

/// Whether a text with its last dot at `dot` is a name such as example.com or read-me.txt.
fn is_dotted_name(token: &[u16], dot: usize) -> bool {
    let (name, end) = (&token[..dot], &token[dot + 1..]);
    let is_end = |is: fn(&u8) -> bool| {
        end.iter()
            .all(|unit| ascii(*unit).is_some_and(|unit| is(&unit)))
    };
    (2..=4).contains(&end.len())
        && (is_end(u8::is_ascii_lowercase) || is_end(u8::is_ascii_uppercase))
        && name.last().is_some_and(|unit| is_letter_or_digit(*unit))
        && name
            .iter()
            .all(|unit| is_letter_or_digit(*unit) || is_one_of(*unit, ".-_"))
}
