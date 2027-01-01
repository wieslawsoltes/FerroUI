//! Conditions on values, as `COUNTIF` has them, and texts with wildcards.

use super::value::{compare, compare_numbers, round_to_15_digits, texts_are_equal};
use crate::date::DateSystem;
use crate::input::parse_number;
use crate::value::{CellValue, ErrorKind};
use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Character(char),
    /// `?`
    One,
    /// `*`
    Any,
}

/// A text in which `?` stands for one character and `*` for any number of them; `~` before one of
/// these means the sign itself. The case of letters does not count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pattern {
    tokens: Vec<Token>,
    /// The case of letters counts after all.
    is_exact: bool,
}

impl Pattern {
    pub fn new(text: &str) -> Self {
        Self { tokens: Self::tokens(text.chars().flat_map(char::to_lowercase)), is_exact: false }
    }

    /// A pattern for which the case of letters counts.
    pub fn exact(text: &str) -> Self {
        Self { tokens: Self::tokens(text.chars()), is_exact: true }
    }

    fn tokens(characters: impl Iterator<Item = char>) -> Vec<Token> {
        let mut tokens = Vec::new();
        let mut characters = characters.peekable();
        while let Some(character) = characters.next() {
            tokens.push(match character {
                '?' => Token::One,
                '*' => Token::Any,
                '~' => match characters.next_if(|next| matches!(next, '?' | '*' | '~')) {
                    Some(next) => Token::Character(next),
                    None => Token::Character('~'),
                },
                other => Token::Character(other),
            });
        }
        tokens
    }

    pub fn has_wildcards(text: &str) -> bool {
        text.contains(['?', '*', '~'])
    }

    /// Whether all of the text fits.
    pub fn matches(&self, text: &str) -> bool {
        let text: Vec<char> =
            if self.is_exact { text.chars().collect() } else { text.chars().flat_map(char::to_lowercase).collect() };
        self.end_in(&text, true).is_some()
    }

    /// The length of the shortest beginning of `text` (in lower case) that fits, or of all of it.
    fn end_in(&self, text: &[char], is_whole: bool) -> Option<usize> {
        let (mut token, mut at) = (0, 0);
        let mut retry = None;
        loop {
            let fits = match self.tokens.get(token) {
                None if !is_whole || at == text.len() => return Some(at),
                None => false,
                Some(Token::Any) => {
                    retry = Some((token, at));
                    token += 1;
                    continue;
                }
                Some(Token::One) => at < text.len(),
                Some(Token::Character(character)) => text.get(at) == Some(character),
            };
            if fits {
                token += 1;
                at += 1;
                continue;
            }
            // The last `*` takes one character more.
            let (star, begin) = retry?;
            if begin >= text.len() {
                return None;
            }
            retry = Some((star, begin + 1));
            token = star + 1;
            at = begin + 1;
        }
    }

    /// Where the pattern is first found from `begin` on, in characters.
    pub fn find(&self, text: &str, begin: usize) -> Option<usize> {
        self.find_span(text, begin).map(|(start, _)| start)
    }

    /// The characters of the first place that fits. A `*` at the end takes all that follows.
    pub fn find_span(&self, text: &str, begin: usize) -> Option<(usize, usize)> {
        // Each character is one place, whatever its lower case is.
        let one = |c: char| if self.is_exact { c } else { c.to_lowercase().next().unwrap_or(c) };
        let text: Vec<char> = text.chars().map(one).collect();
        (begin..=text.len()).find_map(|at| {
            let length = self.end_in(&text[at..], false)?;
            let is_open = self.tokens.last() == Some(&Token::Any);
            Some((at, if is_open { text.len() } else { at + length }))
        })
    }
}

/// A condition such as `">5"`, `"a*"` or `3`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Criteria {
    Number(f64),
    Text(String),
    Pattern(Pattern),
    Boolean(bool),
    Error(ErrorKind),
    /// An empty cell, or also the empty text.
    Empty { or_empty_text: bool },
    Not(Box<Criteria>),
    /// Values of the same kind that are in one of these orders to the operand.
    Ordered { operand: CellValue, orders: [bool; 3] },
}

impl Criteria {
    pub fn new(value: &CellValue, dates: DateSystem) -> Self {
        let text = match value {
            CellValue::Number(number) => return Self::Number(*number),
            CellValue::Empty => return Self::Number(0.0),
            CellValue::Boolean(value) => return Self::Boolean(*value),
            CellValue::Error(error) => return Self::Error(*error),
            CellValue::Text(text) => &**text,
        };
        let ordered = |rest: &str, orders| {
            let operand = match Self::equal(rest, dates) {
                Self::Number(number) => CellValue::Number(number),
                Self::Boolean(value) => CellValue::Boolean(value),
                _ => CellValue::text(rest),
            };
            Self::Ordered { operand, orders }
        };
        if let Some(rest) = text.strip_prefix("<>") {
            let inner = if rest.is_empty() { Self::Empty { or_empty_text: false } } else { Self::equal(rest, dates) };
            Self::Not(Box::new(inner))
        } else if let Some(rest) = text.strip_prefix("<=") {
            ordered(rest, [true, true, false])
        } else if let Some(rest) = text.strip_prefix(">=") {
            ordered(rest, [false, true, true])
        } else if let Some(rest) = text.strip_prefix('<') {
            ordered(rest, [true, false, false])
        } else if let Some(rest) = text.strip_prefix('>') {
            ordered(rest, [false, false, true])
        } else if let Some(rest) = text.strip_prefix('=') {
            if rest.is_empty() { Self::Empty { or_empty_text: false } } else { Self::equal(rest, dates) }
        } else if text.is_empty() {
            Self::Empty { or_empty_text: true }
        } else {
            Self::equal(text, dates)
        }
    }

    fn equal(text: &str, dates: DateSystem) -> Self {
        if let Some((number, _)) = parse_number(text, dates, 2026) {
            return Self::Number(number);
        }
        if text.eq_ignore_ascii_case("TRUE") || text.eq_ignore_ascii_case("FALSE") {
            return Self::Boolean(text.eq_ignore_ascii_case("TRUE"));
        }
        if let Ok(error) = text.parse() {
            return Self::Error(error);
        }
        if Pattern::has_wildcards(text) { Self::Pattern(Pattern::new(text)) } else { Self::Text(text.to_owned()) }
    }

    /// The value all matching cells are equal to, where the condition is that they are.
    pub fn sought(&self) -> Option<CellValue> {
        match self {
            Self::Number(number) => Some(CellValue::Number(*number)),
            Self::Text(text) => Some(CellValue::text(&**text)),
            Self::Boolean(value) => Some(CellValue::Boolean(*value)),
            _ => None,
        }
    }

    pub fn matches(&self, value: &CellValue) -> bool {
        match (self, value) {
            (Self::Number(a), CellValue::Number(b)) => compare_numbers(*a, *b) == Ordering::Equal,
            (Self::Number(number), CellValue::Text(text)) => text_as_number(text).is_some_and(|b| b == round_to_15_digits(*number)),
            (Self::Text(a), CellValue::Text(b)) => texts_are_equal(a, b),
            (Self::Pattern(pattern), CellValue::Text(text)) => pattern.matches(text),
            (Self::Boolean(a), CellValue::Boolean(b)) => a == b,
            (Self::Error(a), CellValue::Error(b)) => a == b,
            (Self::Empty { .. }, CellValue::Empty) => true,
            (Self::Empty { or_empty_text }, CellValue::Text(text)) => *or_empty_text && text.is_empty(),
            (Self::Not(inner), value) => !inner.matches(value),
            (Self::Ordered { operand, orders }, value) => {
                std::mem::discriminant(operand) == std::mem::discriminant(value)
                    && orders[(compare(value, operand) as i8 + 1) as usize]
            }
            _ => false,
        }
    }
}

/// The number a text in a cell counts as in a condition.
fn text_as_number(text: &str) -> Option<f64> {
    let begins_as_number = text.trim_start().starts_with(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | '('));
    if !begins_as_number {
        return None;
    }
    parse_number(text, DateSystem::Date1900, 2026).map(|(number, _)| round_to_15_digits(number))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcards_match_whole_texts() {
        for (pattern, text, is_match) in [
            ("a*c", "ABBC", true),
            ("a*c", "abcd", false),
            ("a?c", "abc", true),
            ("a?c", "ac", false),
            ("*", "", true),
            ("*an*an*", "banana", true),
            ("*b*b", "abab", true),
            ("~*", "*", true),
            ("~*", "x", false),
            ("a~b", "a~b", true),
            ("???", "żół", true),
        ] {
            assert_eq!(Pattern::new(pattern).matches(text), is_match, "{pattern} {text}");
        }
        assert_eq!(Pattern::new("n?n").find("Banana", 0), Some(2));
        assert_eq!(Pattern::new("a").find("banana", 2), Some(3));
        assert_eq!(Pattern::new("").find("ab", 2), Some(2));
        assert_eq!(Pattern::new("z*").find("ab", 0), None);
    }

    #[test]
    fn conditions_match_as_in_countif() {
        let matches = |criteria: &str, value: CellValue| Criteria::new(&criteria.into(), DateSystem::Date1900).matches(&value);
        assert!(matches("5", 5.0.into()) && matches("5", "5".into()) && matches("=5", 5.0.into()));
        assert!(matches(">5", 6.0.into()) && !matches(">5", "6".into()) && !matches(">5", CellValue::Empty));
        assert!(matches("<>5", CellValue::Empty) && matches("<>5", "x".into()) && !matches("<>5", 5.0.into()));
        assert!(matches("app*", "Apple".into()) && !matches("app", "Apple".into()));
        assert!(matches("", CellValue::Empty) && matches("", "".into()));
        assert!(matches("=", CellValue::Empty) && !matches("=", "".into()));
        assert!(!matches("<>", CellValue::Empty) && matches("<>", "".into()));
        assert!(matches(">=b", "B".into()) && !matches(">=b", "a".into()) && !matches(">=b", 9.0.into()));
        assert!(matches("TRUE", true.into()) && !matches("TRUE", 1.0.into()));
        assert!(matches("#N/A", ErrorKind::NotAvailable.into()));
        assert!(matches(">=1/1/2026", 46_023.0.into()));
        assert!(Criteria::new(&CellValue::Empty, DateSystem::Date1900).matches(&0.0.into()));
    }
}
