//! The spaces and line breaks that someone put into a formula to make it readable.

use super::Expression;
use std::sync::Arc;

/// The white space of a formula. It says before which parts of the text it is, and not where, so
/// that it stays right when references change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spacing {
    /// How many parts the text has. A text with another number is not this formula any more.
    parts: u32,
    gaps: Vec<(u32, Box<str>)>,
}

const fn is_space(character: char) -> bool {
    matches!(character, ' ' | '\n' | '\r' | '\t' | '\u{A0}')
}

/// Calls `visit` with each part of a formula and the white space before it; the last part is empty.
fn for_each_part<'a>(text: &'a str, mut visit: impl FnMut(&'a str, &'a str)) {
    let mut rest = text;
    loop {
        let begin = rest.find(|c| !is_space(c)).unwrap_or(rest.len());
        let (gap, after) = rest.split_at(begin);
        let length = part_length(after);
        visit(gap, &after[..length]);
        if length == 0 {
            return;
        }
        rest = &after[length..];
    }
}

/// A number, a name or a reference with all that belongs to it; a text; or else one character.
fn part_length(text: &str) -> usize {
    let mut characters = text.char_indices().peekable();
    // Files have functions where the formula bar has signs, for one reference.
    for name in ["_xlfn.ANCHORARRAY(", "_xlfn.SINGLE("] {
        if text.starts_with(name) {
            return text.find(')').map_or(text.len(), |end| end + 1);
        }
    }
    if text.starts_with('"') {
        characters.next();
        while let Some((at, character)) = characters.next() {
            if character == '"' && characters.next_if(|(_, next)| *next == '"').is_none() {
                return at + 1;
            }
        }
        return text.len();
    }
    // The errors with characters that are operators elsewhere.
    for error in ["#DIV/0!", "#N/A", "#NULL!"] {
        if text.starts_with(error) {
            return error.len();
        }
    }
    let mut is_word = false;
    while let Some(&(at, character)) = characters.peek() {
        match character {
            '@' if !is_word => {
                characters.next();
                // It belongs to what follows.
                if characters.peek().is_some_and(|(_, next)| !is_word_part(*next)) {
                    return at + 1;
                }
            }
            '\'' | '[' => {
                is_word = true;
                let mut depth = 0;
                for (_, inner) in characters.by_ref() {
                    match (character, inner) {
                        ('\'', '\'') => depth = 1 - depth,
                        ('[', '[') => depth += 1,
                        ('[', ']') => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                }
            }
            _ if is_word_part(character) => {
                is_word = true;
                characters.next();
            }
            _ if at == 0 => return character.len_utf8(),
            _ => return at,
        }
    }
    text.len()
}

fn is_word_part(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '.' | '$' | '\\' | '?' | '!' | ':' | '#' | '\'' | '[')
}

impl Spacing {
    /// The white space of a text that `expression` was read from; `None` where it has no other than
    /// the one it is always written with.
    pub fn of(text: &str, expression: &Expression) -> Option<Arc<Self>> {
        if !text.contains(is_space) {
            return None;
        }
        let written = expression.to_string();
        let mut usual = Vec::new();
        for_each_part(&written, |gap, _| usual.push(gap));
        let mut parts = 0;
        let mut gaps = Vec::new();
        for_each_part(text, |gap, _| {
            if usual.get(parts as usize).is_some_and(|usual| *usual != gap) && !gap.is_empty() {
                gaps.push((parts, gap.into()));
            }
            parts += 1;
        });
        (parts as usize == usual.len() && !gaps.is_empty()).then(|| Arc::new(Self { parts, gaps }))
    }

    /// The text with the white space in it.
    pub fn apply(&self, text: String) -> String {
        let mut count = 0;
        for_each_part(&text, |_, _| count += 1);
        if count != self.parts {
            return text;
        }
        let mut spaced = String::with_capacity(text.len() + self.gaps.iter().map(|(_, gap)| gap.len()).sum::<usize>());
        let mut gaps = self.gaps.iter().peekable();
        let mut index = 0;
        for_each_part(&text, |gap, part| {
            let own = gaps.next_if(|(before, _)| *before == index).map_or(gap, |(_, own)| own);
            spaced.push_str(own);
            spaced.push_str(part);
            index += 1;
        });
        spaced
    }
}

#[cfg(test)]
mod tests {
    use crate::formula::Formula;
    use crate::CellRef;

    #[test]
    fn white_space_stays_where_it_was_put() {
        for text in [
            "SUM( A1:B2, 3 )",
            "LET(\n  x, A1*2,\n  y, \"a  b\",\n  x & y\n)",
            "IF(A1 > 0, 'My Sheet'!B2, #N/A)",
            "1 + 2",
            "A1:B3  B2:C4",
            "SUM(Sales[[#This Row],[Net ]], 1)",
            "@A1:A3 + 1",
        ] {
            let formula = Formula::parse(text, CellRef::new(5, 5)).unwrap();
            let expected = text.replace("[[#This Row],[Net ]]", "[@[Net ]]");
            assert_eq!(formula.text(CellRef::new(5, 5)), expected);
        }
        let formula = Formula::parse("SUM( A1, B1 )", CellRef::new(0, 2)).unwrap();
        assert_eq!(formula.text(CellRef::new(1, 2)), "SUM( A2, B2 )");
        assert!(Formula::parse("SUM(A1,B1)", CellRef::new(0, 2)).unwrap().spacing.is_none());
        assert!(Formula::parse("A1:B3 B2:C4", CellRef::new(5, 2)).unwrap().spacing.is_none());
    }

    #[test]
    fn a_formula_of_other_parts_is_written_as_usual() {
        let mut formula = Formula::parse("A1 + 2", CellRef::new(0, 2)).unwrap();
        formula.expression = crate::formula::parse_formula("A1+2+3").unwrap();
        assert_eq!(formula.text(CellRef::new(0, 2)), "A1+2+3");
    }

    #[test]
    fn unfinished_formulas_do_no_harm() {
        let expression = crate::formula::parse_formula("1").unwrap();
        for text in [" \"", " '", " [[", " @", "@ ", " #", " _xlfn.SINGLE(", "", " ", " é'ß\" "] {
            let _ = super::Spacing::of(text, &expression);
        }
    }
}
