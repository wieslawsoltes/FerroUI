//! The characters of the linear format, with the look they had where they come from.

use crate::alphabet::plain;
use crate::model::{Alphabet, Item, LetterStyle, Run, RunProperties};
use crate::operators::{class_of, Class};
use crate::symbols::{is_upright_greek, linear_character};

/// A sign of the linear format.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Sign {
    Char(char),
    /// A character that stands for itself.
    Literal(char),
    Open(Bracket),
    Close(Bracket),
    /// Something that is built up already, or text.
    Item(Box<Item>),
}

/// A bracket as it was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bracket {
    Plain(char),
    /// Any character or none as a bracket, behind `├` or `┤`.
    Any(Option<char>),
    /// A bracket that is not shown.
    Group,
}

impl Bracket {
    pub fn sign(self) -> Option<char> {
        match self {
            Bracket::Plain(sign) => Some(sign),
            Bracket::Any(sign) => sign,
            Bracket::Group => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Token {
    pub sign: Sign,
    /// The number of its look.
    pub look: usize,
}

/// The signs of a text, and the looks they have: runs without text.
#[derive(Default)]
pub(super) struct Tokens {
    pub all: Vec<Token>,
    pub looks: Vec<Run>,
}

/// What the sign of a character is when it is not escaped.
fn sign_of(character: char) -> Sign {
    match character {
        '〖' => Sign::Open(Bracket::Group),
        '〗' => Sign::Close(Bracket::Group),
        '├' => Sign::Open(Bracket::Any(None)),
        '┤' => Sign::Close(Bracket::Any(None)),
        '!' | '?' => Sign::Char(character),
        _ => match class_of(character) {
            Class::Open => Sign::Open(Bracket::Plain(character)),
            Class::Close => Sign::Close(Bracket::Plain(character)),
            _ => Sign::Char(character),
        },
    }
}

/// Whether the character can be a bracket behind `├` or `┤`.
fn is_bracket(character: char) -> bool {
    matches!(class_of(character), Class::Open | Class::Close) && !matches!(character, '!' | '?')
        || matches!(
            character,
            '|' | '‖' | '∣' | '∥' | '/' | '↑' | '↓' | '↕' | '⇑' | '⇓' | '⇕'
        )
}

impl Tokens {
    /// The number of a look.
    fn look(&mut self, look: Run) -> usize {
        // There are as many looks as runs at most, and the last ones are looked for first.
        let known = self.looks.iter().rposition(|known| *known == look);
        known.unwrap_or_else(|| {
            self.looks.push(look);
            self.looks.len() - 1
        })
    }

    fn push(&mut self, sign: Sign, look: usize) {
        // A bracket of any kind takes the next character.
        if let (
            Sign::Char(character)
            | Sign::Open(Bracket::Plain(character))
            | Sign::Close(Bracket::Plain(character)),
            Some(last),
        ) = (&sign, self.all.last_mut())
        {
            if let Sign::Open(Bracket::Any(own @ None)) | Sign::Close(Bracket::Any(own @ None)) =
                &mut last.sign
            {
                if is_bracket(*character) {
                    *own = Some(*character);
                    return;
                }
            }
        }
        self.all.push(Token { sign, look });
    }

    /// Reads a text. Names of characters are replaced.
    pub fn read(text: &str) -> Self {
        let mut tokens = Self::default();
        let usual = tokens.look(Run::default());
        let mut characters = text.char_indices().peekable();
        while let Some((at, character)) = characters.next() {
            match character {
                '"' => {
                    let rest = &text[at + 1..];
                    let Some((content, length)) = quoted(rest) else {
                        tokens.push(Sign::Literal('"'), usual);
                        continue;
                    };
                    if !content.is_empty() {
                        tokens.push(Sign::Item(Box::new(Item::Run(Run::normal(content)))), usual);
                    }
                    while characters
                        .next_if(|(next, _)| *next < at + 1 + length)
                        .is_some()
                    {}
                }
                '\\' => {
                    let rest = &text[at + 1..];
                    let name = &rest[..rest
                        .find(|letter: char| !letter.is_ascii_alphabetic())
                        .unwrap_or(rest.len())];
                    if name.is_empty() {
                        // A character that stands for itself.
                        let literal = characters.next().map_or('\\', |(_, next)| next);
                        tokens.push(Sign::Literal(literal), usual);
                        continue;
                    }
                    let Some(named) = linear_character(name) else {
                        tokens.push(Sign::Literal('\\'), usual);
                        continue;
                    };
                    while characters
                        .next_if(|(next, _)| *next < at + 1 + name.len())
                        .is_some()
                    {}
                    // The space that ends the name belongs to it.
                    characters.next_if(|(_, next)| *next == ' ');
                    tokens.push_letter(named);
                }
                _ => tokens.push_letter(character),
            }
        }
        tokens
    }

    /// Adds a character of a text with the look that its kind has.
    fn push_letter(&mut self, character: char) {
        let (letter, alphabet, style) = match plain(character) {
            Some((letter, Alphabet::Roman, LetterStyle::Italic)) if !is_upright_greek(letter) => {
                (letter, None, None)
            }
            Some((letter, Alphabet::Roman, style)) => (letter, None, Some(style)),
            Some((letter, alphabet, style)) => (letter, Some(alphabet), Some(style)),
            None if is_upright_greek(character) => (character, None, Some(LetterStyle::Plain)),
            None => (character, None, None),
        };
        let properties = RunProperties {
            alphabet,
            style,
            ..RunProperties::default()
        };
        let look = self.look(Run {
            properties,
            ..Run::default()
        });
        self.push(sign_of(letter), look);
    }

    /// The signs of what is in an argument already.
    pub fn of_items(items: &[Item]) -> Self {
        let mut tokens = Self::default();
        for item in items {
            let run = match item {
                Item::Run(run) if !run.properties.is_normal => run,
                _ => {
                    let look = match item {
                        Item::Run(run) => Run {
                            text: String::new(),
                            ..run.clone()
                        },
                        _ => tokens
                            .all
                            .last()
                            .map_or_else(Run::default, |last| tokens.looks[last.look].clone()),
                    };
                    let look = tokens.look(look);
                    tokens.push(Sign::Item(Box::new(item.clone())), look);
                    continue;
                }
            };
            // A break is at the start of the run only.
            let mut own = Run {
                text: String::new(),
                ..run.clone()
            };
            let first = tokens.look(own.clone());
            (own.properties.line_break, own.properties.align) = (None, false);
            let look = tokens.look(own);
            let mut characters = run.text.chars().enumerate().peekable();
            while let Some((index, character)) = characters.next() {
                // A character behind a backslash stands for itself.
                let escaped = match character {
                    '\\' if !run.properties.is_literal => {
                        characters.next_if(|(_, next)| !next.is_ascii_alphabetic() && *next != ' ')
                    }
                    _ => None,
                };
                let sign = match escaped {
                    Some((_, next)) => Sign::Literal(next),
                    None if run.properties.is_literal => Sign::Literal(character),
                    None => sign_of(character),
                };
                tokens.push(sign, if index == 0 { first } else { look });
            }
        }
        tokens
    }
}

/// The text up to the next quotation mark, and how long it is with that.
fn quoted(text: &str) -> Option<(String, usize)> {
    let mut content = String::new();
    let mut characters = text.char_indices();
    while let Some((at, character)) = characters.next() {
        match character {
            '"' => return Some((content, at + 1)),
            '\\' => match characters.next()?.1 {
                next @ ('"' | '\\') => content.push(next),
                next => content.extend(['\\', next]),
            },
            _ => content.push(character),
        }
    }
    None
}
