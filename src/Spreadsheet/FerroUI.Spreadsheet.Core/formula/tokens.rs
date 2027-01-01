//! The parts of a formula as it is typed, also while it is not finished: for the colors of the
//! references, the function around the caret, and the key that makes references absolute.

use super::parser::{is_word, parse_cell, parse_column_part, parse_row_part};
use super::{Area, Expression, Reference};
use crate::parse_formula;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// The name of a function, without its parenthesis.
    Function,
    /// Cells, with the name of their worksheet.
    Reference,
    /// A defined name, a table or a parameter.
    Name,
    Number,
    /// In quotes, which may not be closed yet.
    Text,
    Error,
    Operator,
    Open,
    Close,
    /// Between arguments, or between the columns or rows of an array.
    Separator,
}

/// A part of a formula and where it is in the text, in bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub range: Range<usize>,
}

fn quoted(text: &str, quote: char) -> usize {
    let mut characters = text.char_indices().skip(1).peekable();
    while let Some((at, character)) = characters.next() {
        if character == quote && characters.next_if(|(_, next)| *next == quote).is_none() {
            return at + 1;
        }
    }
    text.len()
}

fn bracketed(text: &str) -> usize {
    let mut depth = 0;
    for (at, character) in text.char_indices() {
        match character {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return at + 1;
        }
    }
    text.len()
}

fn word(text: &str) -> usize {
    text.find(|character| !is_word(character)).unwrap_or(text.len())
}

/// The length of a word, and of the rest of a range behind it: `A1:B2`, `A:C`, `2:5`.
fn area(text: &str) -> Option<usize> {
    let first = word(text);
    let is_free = |end: usize| !text[end..].starts_with(['(', '!', '[']);
    if let Some(rest) = text[first..].strip_prefix(':') {
        let end = first + 1 + word(rest);
        let last = &text[first + 1..end];
        let is_range = parse_cell(&text[..first]).is_some() && parse_cell(last).is_some()
            || parse_row_part(&text[..first]).is_some() && parse_row_part(last).is_some()
            || parse_column_part(&text[..first]).is_some() && parse_column_part(last).is_some();
        if is_range && is_free(end) {
            return Some(end);
        }
    }
    (parse_cell(&text[..first]).is_some() && is_free(first)).then_some(first)
}

/// The parts of a text that begins with `=`; nothing for another text.
pub fn tokens(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let Some(begin) =
        text.find(|character: char| !character.is_whitespace()).filter(|&at| text[at..].starts_with(['=', '+', '-']))
    else {
        return tokens;
    };
    let mut at = begin + usize::from(text[begin..].starts_with('='));
    while let Some(first) = text[at..].chars().next() {
        let rest = &text[at..];
        let (kind, length) = match first {
            _ if first.is_whitespace() => {
                at += first.len_utf8();
                continue;
            }
            '"' => (TokenKind::Text, quoted(rest, '"')),
            '(' | '{' => (TokenKind::Open, 1),
            ')' | '}' => (TokenKind::Close, 1),
            ',' | ';' => (TokenKind::Separator, 1),
            '#' if tokens.last().is_some_and(|last: &Token| last.range.end == at && last.kind == TokenKind::Reference) => {
                (TokenKind::Operator, 1)
            }
            '#' => {
                let length = rest[1..]
                    .find(|c: char| !(c.is_alphanumeric() || matches!(c, '/' | '!' | '?')))
                    .map_or(rest.len(), |end| end + 1);
                (TokenKind::Error, length)
            }
            _ if first == '\'' || first == '[' || is_word(first) => {
                // A worksheet, or two of them, before the cells.
                let name = match first {
                    '\'' => quoted(rest, '\''),
                    '[' => bracketed(rest),
                    _ => word(rest),
                };
                let name = if first == '[' && !rest[name..].starts_with('!') { name + word(&rest[name..]) } else { name };
                let several = rest[name..]
                    .strip_prefix(':')
                    .map(|after| name + 1 + word(after))
                    .filter(|&end| rest[end..].starts_with('!'));
                let sheet = several.unwrap_or(name);
                if rest[sheet..].starts_with('!') {
                    let cells = &rest[sheet + 1..];
                    match area(cells) {
                        Some(length) => (TokenKind::Reference, sheet + 1 + length),
                        None => (TokenKind::Name, sheet + 1 + word(cells)),
                    }
                } else if let Some(length) = area(rest) {
                    (TokenKind::Reference, length)
                } else if first.is_ascii_digit() || first == '.' {
                    let digits = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
                    let exponent = rest[digits..].strip_prefix(['e', 'E']).map_or(0, |after| {
                        let unsigned = after.strip_prefix(['+', '-']).unwrap_or(after);
                        let count = unsigned.bytes().take_while(u8::is_ascii_digit).count();
                        if count == 0 {
                            0
                        } else {
                            1 + after.len() - unsigned.len() + count
                        }
                    });
                    (TokenKind::Number, digits + exponent)
                } else if rest[name..].starts_with('(') {
                    (TokenKind::Function, name)
                } else {
                    // The columns of a table belong to its name.
                    let columns = if rest[name..].starts_with('[') { bracketed(&rest[name..]) } else { 0 };
                    (TokenKind::Name, (name + columns).max(first.len_utf8()))
                }
            }
            _ => {
                let length = if ["<>", "<=", ">="].iter().any(|sign| rest.starts_with(sign)) { 2 } else { first.len_utf8() };
                (TokenKind::Operator, length)
            }
        };
        tokens.push(Token { kind, range: at..at + length });
        at += length;
    }
    tokens
}

/// The cells that a part of a formula means.
pub fn reference_of(text: &str) -> Option<Reference> {
    match parse_formula(text).ok()? {
        Expression::Reference(reference) => Some(reference),
        _ => None,
    }
}

/// Whether a reference makes sense at the caret: after the `=`, an operator, a separator or an open
/// parenthesis. There, a click on a cell writes the cell into the formula.
pub fn takes_reference(text: &str, caret: usize) -> bool {
    let Some(begin) =
        text.find(|character: char| !character.is_whitespace()).filter(|&at| text[at..].starts_with(['=', '+', '-']))
    else {
        return false;
    };
    let tokens = tokens(text);
    let is_word = |kind| !matches!(kind, TokenKind::Operator | TokenKind::Open | TokenKind::Close | TokenKind::Separator);
    // Not inside of a word, and not right before one.
    if tokens.iter().any(|token| is_word(token.kind) && token.range.start <= caret && caret < token.range.end) {
        return false;
    }
    match tokens.iter().rev().find(|token| token.range.end <= caret) {
        None => caret > begin,
        Some(token) => match token.kind {
            TokenKind::Open | TokenKind::Separator => true,
            TokenKind::Operator => !matches!(&text[token.range.clone()], "%" | "#"),
            _ => false,
        },
    }
}

/// The function whose arguments the caret is in, from the inside: where its name is in the text, and
/// the number of the argument.
pub fn call_at(text: &str, caret: usize) -> Option<(Range<usize>, usize)> {
    let mut open: Vec<(Option<Range<usize>>, usize)> = Vec::new();
    let mut last: Option<Token> = None;
    for token in tokens(text) {
        if token.range.end > caret || token.range.start >= caret {
            break;
        }
        match token.kind {
            TokenKind::Open => {
                let name = last.filter(|last| last.kind == TokenKind::Function && last.range.end == token.range.start);
                open.push((name.map(|name| name.range), 0));
            }
            TokenKind::Close => drop(open.pop()),
            TokenKind::Separator => {
                if let Some((_, argument)) = open.last_mut() {
                    *argument += 1;
                }
            }
            _ => {}
        }
        last = Some(token);
    }
    open.into_iter().rev().find_map(|(name, argument)| Some((name?, argument)))
}

/// Makes the reference at the caret absolute, then absolute in its row, then in its column, then
/// relative again: F4. Gives the place of the reference and its new text.
pub fn cycle_absolute(text: &str, caret: usize) -> Option<(Range<usize>, String)> {
    let is_at = |token: &Token| token.kind == TokenKind::Reference && token.range.start <= caret && caret <= token.range.end;
    let token = tokens(text).into_iter().rev().find(is_at)?;
    let mut reference = reference_of(&text[token.range.clone()])?;
    match &mut reference.area {
        Area::Cell { row, column } => {
            (row.is_absolute, column.is_absolute) = next(row.is_absolute, column.is_absolute);
        }
        Area::Range { first, last } => {
            let (row, column) = next(first.0.is_absolute, first.1.is_absolute);
            for part in [first, last] {
                (part.0.is_absolute, part.1.is_absolute) = (row, column);
            }
        }
        Area::Rows(first, last) | Area::Columns(first, last) => {
            first.is_absolute = !first.is_absolute;
            last.is_absolute = first.is_absolute;
        }
    }
    Some((token.range, Expression::Reference(reference).to_string()))
}

const fn next(row: bool, column: bool) -> (bool, bool) {
    match (row, column) {
        (false, false) => (true, true),
        (true, true) => (true, false),
        (true, false) => (false, true),
        (false, true) => (false, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(text: &str) -> Vec<(TokenKind, &str)> {
        tokens(text).into_iter().map(|token| (token.kind, &text[token.range])).collect()
    }

    #[test]
    fn knows_where_a_click_writes_a_reference() {
        let at = |text: &str| {
            let caret = text.find('|').unwrap();
            takes_reference(&text.replace('|', ""), caret)
        };
        for text in ["=|", "=A1+|", "=SUM(|", "=SUM(|)", "=SUM(A1,|)", "= |", "=A1:B2*|", "+|"] {
            assert!(at(text), "{text}");
        }
        for text in ["|=", "A1|", "=A1|", "=SUM|(", "=5%|", "=\"a+|\"", "=|A1", "=(A1)|", "=A|1", "1+|", "=TRUE|"] {
            assert!(!at(text), "{text}");
        }
    }

    #[test]
    fn finds_the_parts_of_formulas() {
        use TokenKind::*;
        assert_eq!(
            parts("=SUM($A$1:B2, 'My ''own'''!C3)*1.5E-3"),
            [
                (Function, "SUM"),
                (Open, "("),
                (Reference, "$A$1:B2"),
                (Separator, ","),
                (Reference, "'My ''own'''!C3"),
                (Close, ")"),
                (Operator, "*"),
                (Number, "1.5E-3"),
            ]
        );
        assert_eq!(
            parts("=IF(A1#>=3;\"a \"\"b"),
            [
                (Function, "IF"),
                (Open, "("),
                (Reference, "A1"),
                (Operator, "#"),
                (Operator, ">="),
                (Number, "3"),
                (Separator, ";"),
                (Text, "\"a \"\"b"),
            ]
        );
        assert_eq!(
            parts("=Sales[[#All],[x]]+Jan:Mar!A:B+[1]Data!2:3+Rate"),
            [
                (Name, "Sales[[#All],[x]]"),
                (Operator, "+"),
                (Reference, "Jan:Mar!A:B"),
                (Operator, "+"),
                (Reference, "[1]Data!2:3"),
                (Operator, "+"),
                (Name, "Rate"),
            ]
        );
        assert_eq!(
            parts("=LOG10(1)+#N/A"),
            [(Function, "LOG10"), (Open, "("), (Number, "1"), (Close, ")"), (Operator, "+"), (Error, "#N/A"),]
        );
        assert!(parts("text").is_empty());
        // Nothing that someone types makes it stop or miss a part.
        for text in ["='", "=[", "=A1:", "=\"", "=#", "=!", "=ż(", "=1e", "=1e+", "=.", "=$", "=Ä1:B2"] {
            let all = tokens(text);
            assert!(all.windows(2).all(|pair| pair[0].range.end <= pair[1].range.start), "{text}");
            assert!(all.iter().all(|token| !token.range.is_empty()), "{text}");
        }
    }

    #[test]
    fn knows_the_function_at_the_caret() {
        let text = "=SUM(1,IF(A1,2,3),4)";
        let at = |caret: usize| call_at(text, caret).map(|(name, argument)| (&text[name], argument));
        assert_eq!(at(3), None);
        assert_eq!(at(5), Some(("SUM", 0)));
        assert_eq!(at(7), Some(("SUM", 1)));
        assert_eq!(at(15), Some(("IF", 2)));
        assert_eq!(at(17), Some(("SUM", 1)));
        assert_eq!(at(19), Some(("SUM", 2)));
        assert_eq!(at(20), None);
    }

    #[test]
    fn makes_references_absolute() {
        let mut text = "=A1+Sheet2!B2:C3".to_owned();
        for expected in ["=A1+Sheet2!$B$2:$C$3", "=A1+Sheet2!B$2:C$3", "=A1+Sheet2!$B2:$C3", "=A1+Sheet2!B2:C3"] {
            let (range, new) = cycle_absolute(&text, 8).unwrap();
            text.replace_range(range, &new);
            assert_eq!(text, expected);
        }
        assert_eq!(cycle_absolute("=2:3", 2).unwrap().1, "$2:$3");
        assert_eq!(cycle_absolute("=5", 2), None);
    }
}
