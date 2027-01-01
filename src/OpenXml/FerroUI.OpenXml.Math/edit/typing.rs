//! Typing with the build-up of the linear format, as Word does it.

use super::{Position, Selection};
use crate::linear::build_up;
use crate::model::*;
use crate::operators::{class_of, Class};
use crate::symbols::{is_upright_greek, linear_character};

/// The character that two typed ones stand for.
fn joined(first: char, second: char) -> Option<char> {
    Some(match (first, second) {
        ('-' | '−', '>') => '→',
        ('<', '=') => '≤',
        ('>', '=') => '≥',
        ('/', '=') => '≠',
        ('~', '=') => '≅',
        (':', '=') => '≔',
        ('<', '<') => '≪',
        ('>', '>') => '≫',
        ('+', '-') => '±',
        ('-' | '−', '+') => '∓',
        _ => return None,
    })
}

impl Math {
    /// Types a character in the place of a selection. A space or an operator builds up what is
    /// before it: `a/b` becomes a fraction, and `\alpha` the letter α. A space that does so is
    /// not inserted. In text that is no mathematics nothing is built up.
    pub fn type_character(&mut self, selection: &Selection, character: char) -> Position {
        let mut at = self.delete(selection);
        if character.is_control() {
            return at;
        }
        let look = self.look_at(&at);
        if look.properties.is_normal {
            return self.insert_text(&at.into(), character.encode_utf8(&mut [0; 4]));
        }
        let before = at
            .offset
            .checked_sub(1)
            .and_then(|offset| self.argument(&at)?.character_at(offset));
        if let Some(sign) = before.and_then(|before| joined(before, character)) {
            let pair = Selection {
                anchor: at.at(at.offset - 1),
                focus: at,
            };
            return self.insert_text(&pair, sign.encode_utf8(&mut [0; 4]));
        }
        if before == Some('\\') && !character.is_ascii_alphabetic() && character != ' ' {
            if let Some(next) = self.type_escaped(&at, character) {
                return next;
            }
        }
        let is_space = character == ' ';
        if !character.is_ascii_alphabetic() {
            if let Some(next) = self.replace_name(&at) {
                at = next;
                // The space ended the name.
                if is_space {
                    return at;
                }
            }
        }
        if is_space
            || matches!(
                class_of(character),
                Class::Binary | Class::Relation | Class::Punctuation
            )
        {
            if let Some(next) = self.build_before(&at, is_space) {
                // An operator that is typed goes behind what was built, never into it.
                at = if is_space {
                    next
                } else {
                    self.behind(&at, next)
                };
                if is_space {
                    return at;
                }
            }
        }
        if is_upright_greek(character) {
            let mut run = Run {
                text: character.into(),
                ..self.look_at(&at)
            };
            run.properties.style = run.properties.style.or(Some(LetterStyle::Plain));
            return self.insert_items(&at.into(), vec![run.into()]);
        }
        self.insert_text(&at.into(), character.encode_utf8(&mut [0; 4]))
    }

    /// Types a character behind a backslash, which makes it stand for itself: `\/` is a slash and
    /// no fraction.
    fn type_escaped(&mut self, at: &Position, character: char) -> Option<Position> {
        let start = at.offset.checked_sub(1)?;
        let argument = self.argument(at)?;
        let Item::Run(run) = &argument.items[argument.item_at(start)?.0] else {
            return None;
        };
        if run.properties.is_literal {
            return None;
        }
        let mut run = Run {
            text: character.into(),
            ..run.clone()
        };
        run.properties.is_literal = true;
        Some(self.insert_items(
            &Selection {
                anchor: at.at(start),
                focus: at.clone(),
            },
            vec![run.into()],
        ))
    }

    /// The place behind the object that a position is in, in the argument of another position.
    fn behind(&self, outer: &Position, inner: Position) -> Position {
        match inner.path.get(outer.path.len()) {
            Some(step) => outer.at(step.offset + 1),
            None => inner,
        }
    }

    /// Builds up everything in an equation that is written in the linear format, in all of its
    /// arguments. Gives whether something changed.
    pub fn build_up(&mut self, equation: usize) -> bool {
        let Some(argument) = self.equations.get_mut(equation) else {
            return false;
        };
        let before = argument.clone();
        argument.visit_mut(&mut |argument| {
            if let Some(items) = build_up(&argument.items, false) {
                argument.items = items;
                argument.join();
            }
        });
        if argument.depth() > MAX_DEPTH {
            *argument = before;
            return false;
        }
        *argument != before
    }

    /// Writes an equation in the linear format, as text with one look.
    pub fn build_down(&mut self, equation: usize) {
        let position = Position::new(equation, 0);
        let look = self.look_at(&position);
        if let Some(argument) = self.equations.get_mut(equation) {
            let text = argument.to_linear();
            argument.items = vec![Run {
                text,
                format: look.format,
                ..Run::default()
            }
            .into()];
            argument.join();
        }
    }

    /// Replaces a name such as `\alpha` before a position by its character.
    fn replace_name(&mut self, at: &Position) -> Option<Position> {
        /// Longer than any name.
        const LONGEST: usize = 24;
        let argument = self.argument(at)?;
        let mut name = Vec::new();
        let mut start = at.offset;
        loop {
            start = start.checked_sub(1)?;
            match argument.character_at(start)? {
                '\\' => break,
                letter if letter.is_ascii_alphabetic() && name.len() < LONGEST => name.push(letter),
                _ => return None,
            }
        }
        let name: String = name.iter().rev().collect();
        let character = linear_character(&name)?;
        let whole = Selection {
            anchor: at.at(start),
            focus: at.clone(),
        };
        let (index, _) = argument.item_at(start)?;
        let Item::Run(run) = &argument.items[index] else {
            return None;
        };
        let mut run = Run {
            text: String::new(),
            ..run.clone()
        };
        let look = &mut run.properties;
        match crate::alphabet::plain(character) {
            Some((letter, alphabet, style)) => {
                run.text.push(letter);
                (look.alphabet, look.style) = (Some(alphabet), Some(style));
            }
            None => {
                run.text.push(character);
                if is_upright_greek(character) {
                    look.style = look.style.or(Some(LetterStyle::Plain));
                }
            }
        }
        Some(self.insert_items(&whole, vec![run.into()]))
    }

    /// Builds up what is before a position in its argument.
    fn build_before(&mut self, at: &Position, is_space: bool) -> Option<Position> {
        let depth = at.path.len();
        let argument = self.argument_mut(at)?;
        let index = argument.split_at(at.offset);
        let built = build_up(&argument.items[..index], is_space);
        let Some(built) =
            built.filter(|items| depth + Argument::from(items.clone()).depth() <= MAX_DEPTH)
        else {
            argument.join();
            return None;
        };
        let offset: usize = built.iter().map(Item::length).sum();
        // What has no operand yet gets the caret in its place.
        let open = match built.last() {
            Some(Item::Object(object)) => match object.kind {
                Kind::Nary(_) => Some(2),
                Kind::Function => Some(1),
                _ => None,
            }
            .filter(|number| {
                object
                    .arguments
                    .get(*number)
                    .is_some_and(Argument::is_empty)
            }),
            _ => None,
        };
        argument.items.splice(..index, built);
        argument.join();
        Some(match open {
            Some(number) => at.at(offset.saturating_sub(1)).inside(number, 0),
            None => at.at(offset),
        })
    }
}
