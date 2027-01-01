//! Places in equations, for a caret and a selection.

use crate::model::{Argument, Kind, Math, MathObject};
use std::cmp::Ordering;

/// One step into an argument: the object at an offset, and which of its arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Step {
    pub offset: usize,
    pub argument: usize,
}

/// A place in the equations of a [`Math`]: an argument, and an offset in it. An offset counts
/// the characters of the runs, and each object as one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Position {
    pub equation: usize,
    /// The way to the argument from the equation down.
    pub path: Vec<Step>,
    pub offset: usize,
}

/// Positions have the order of the document. An object is between the place before it and the
/// one behind it.
impl Ord for Position {
    fn cmp(&self, other: &Self) -> Ordering {
        let levels = |position: &Self| {
            let steps = position
                .path
                .iter()
                .map(|step| (step.offset, 1 + step.argument))
                .collect::<Vec<_>>();
            steps.into_iter().chain([(position.offset, 0)])
        };
        self.equation
            .cmp(&other.equation)
            .then_with(|| levels(self).cmp(levels(other)))
    }
}

impl PartialOrd for Position {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Position {
    pub fn new(equation: usize, offset: usize) -> Self {
        Self {
            equation,
            path: Vec::new(),
            offset,
        }
    }

    /// The place at an offset of the same argument.
    pub fn at(&self, offset: usize) -> Self {
        Self {
            offset,
            ..self.clone()
        }
    }

    /// The place in an argument of the object at this place.
    pub fn inside(&self, argument: usize, offset: usize) -> Self {
        let mut path = self.path.clone();
        path.push(Step {
            offset: self.offset,
            argument,
        });
        Self {
            equation: self.equation,
            path,
            offset,
        }
    }

    /// The place in front of the object that this one is in, with the number of the argument.
    pub fn outside(&self) -> Option<(Self, usize)> {
        let (last, path) = self.path.split_last()?;
        Some((
            Self {
                equation: self.equation,
                path: path.to_vec(),
                offset: last.offset,
            },
            last.argument,
        ))
    }
}

/// A selection from where it began to where the caret is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Position,
    pub focus: Position,
}

/// What a selection covers: a part of one argument. An object is covered as a whole when the
/// selection begins or ends in it and not in the other end's argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Range {
    pub start: Position,
    /// An offset of the argument of `start`.
    pub end: usize,
}

impl From<Position> for Selection {
    fn from(position: Position) -> Self {
        Self {
            anchor: position.clone(),
            focus: position,
        }
    }
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.anchor == self.focus
    }

    /// The part of one argument that is covered. Ends in different equations of a paragraph
    /// cover the one of the anchor from there on.
    pub fn range(&self) -> Range {
        let (first, last) = (
            self.anchor.clone().min(self.focus.clone()),
            self.anchor.clone().max(self.focus.clone()),
        );
        if first.equation != last.equation {
            let to_start = self.focus < self.anchor;
            let outer = self
                .anchor
                .path
                .first()
                .map_or(self.anchor.offset, |step| step.offset);
            let (start, end) = match (to_start, self.anchor.path.is_empty()) {
                (true, true) => (0, outer),
                (true, false) => (0, outer + 1),
                (false, _) => (outer, usize::MAX),
            };
            return Range {
                start: Position::new(self.anchor.equation, start),
                end,
            };
        }
        let common = first
            .path
            .iter()
            .zip(&last.path)
            .take_while(|(one, other)| one == other)
            .count();
        let offset = |position: &Position, is_end: bool| match position.path.get(common) {
            Some(step) => step.offset + usize::from(is_end),
            None => position.offset,
        };
        let (start, end) = (offset(&first, false), offset(&last, true));
        Range {
            start: Position {
                path: first.path[..common].to_vec(),
                equation: first.equation,
                offset: start,
            },
            end: end.max(start),
        }
    }
}

impl Range {
    pub fn is_empty(&self) -> bool {
        self.start.offset >= self.end
    }
}

impl MathObject {
    /// The next argument that is shown, from a number on.
    fn shown(&self, from: usize) -> Option<usize> {
        (from..self.arguments.len()).find(|argument| !self.kind.is_hidden(*argument))
    }

    fn shown_before(&self, before: usize) -> Option<usize> {
        (0..before)
            .rev()
            .find(|argument| !self.kind.is_hidden(*argument))
    }

    fn is_container(&self) -> bool {
        matches!(self.kind, Kind::Container(_))
    }
}

/// Whether a character belongs to the one before it.
pub(crate) fn is_mark(character: char) -> bool {
    matches!(character, '\u{300}'..='\u{36F}' | '\u{20D0}'..='\u{20FF}' | '\u{FE00}'..='\u{FE0F}' | '\u{200D}' | '\u{2061}'..='\u{2064}')
}

impl Math {
    /// The argument a position is in.
    pub fn argument(&self, position: &Position) -> Option<&Argument> {
        let mut argument = self.equations.get(position.equation)?;
        for step in &position.path {
            argument = argument
                .object_at(step.offset)?
                .arguments
                .get(step.argument)?;
        }
        Some(argument)
    }

    pub fn argument_mut(&mut self, position: &Position) -> Option<&mut Argument> {
        let mut argument = self.equations.get_mut(position.equation)?;
        for step in &position.path {
            argument = argument
                .object_at_mut(step.offset)?
                .arguments
                .get_mut(step.argument)?;
        }
        Some(argument)
    }

    /// The object behind a position.
    pub fn object(&self, position: &Position) -> Option<&MathObject> {
        self.argument(position)?.object_at(position.offset)
    }

    pub fn object_mut(&mut self, position: &Position) -> Option<&mut MathObject> {
        self.argument_mut(position)?.object_at_mut(position.offset)
    }

    pub fn start(&self) -> Position {
        Position::default()
    }

    pub fn end(&self) -> Position {
        let equation = self.equations.len().saturating_sub(1);
        Position::new(
            equation,
            self.equations.get(equation).map_or(0, Argument::length),
        )
    }

    /// The nearest position that exists, for one that was kept over a change.
    pub fn nearest(&self, position: &Position) -> Position {
        let equation = position
            .equation
            .min(self.equations.len().saturating_sub(1));
        let Some(mut argument) = self.equations.get(equation) else {
            return Position::default();
        };
        let mut known = Position::new(equation, 0);
        for step in &position.path {
            let next = argument
                .object_at(step.offset)
                .and_then(|object| object.arguments.get(step.argument));
            let Some(next) = next else {
                known.offset = step.offset.min(argument.length());
                return known;
            };
            argument = next;
            known.path.push(*step);
        }
        known.offset = position.offset.min(argument.length());
        known
    }

    /// The place behind the next character, in the next argument, or behind the object whose
    /// last argument ends here. `None` at the end of the equations.
    pub fn next(&self, position: &Position) -> Option<Position> {
        let mut at = position.clone();
        loop {
            let argument = self.argument(&at)?;
            if let Some(object) = argument.object_at(at.offset) {
                let Some(first) = object.shown(0) else {
                    return Some(at.at(at.offset + 1));
                };
                let is_container = object.is_container();
                at = at.inside(first, 0);
                // The place in front of the content of a container is the same one on the screen.
                if is_container {
                    continue;
                }
                return Some(at);
            }
            if at.offset < argument.length() {
                let mut offset = at.offset + 1;
                while argument.character_at(offset).is_some_and(is_mark) {
                    offset += 1;
                }
                return Some(at.at(offset));
            }
            let Some((outer, number)) = at.outside() else {
                let next = at.equation + 1;
                return (next < self.equations.len()).then(|| Position::new(next, 0));
            };
            let object = self.object(&outer)?;
            if object.is_container() {
                at = outer.at(outer.offset + 1);
                continue;
            }
            return Some(match object.shown(number + 1) {
                Some(next) => outer.inside(next, 0),
                None => outer.at(outer.offset + 1),
            });
        }
    }

    /// The opposite of [`next`](Self::next).
    pub fn previous(&self, position: &Position) -> Option<Position> {
        let mut at = position.clone();
        loop {
            let argument = self.argument(&at)?;
            if at.offset > 0 {
                let before = at.at(at.offset - 1);
                let Some(object) = argument.object_at(before.offset) else {
                    let mut offset = before.offset;
                    while offset > 0 && argument.character_at(offset).is_some_and(is_mark) {
                        offset -= 1;
                    }
                    return Some(at.at(offset));
                };
                let Some(last) = object.shown_before(object.arguments.len()) else {
                    return Some(before);
                };
                let is_container = object.is_container();
                at = before.inside(last, object.arguments[last].length());
                if is_container {
                    continue;
                }
                return Some(at);
            }
            let Some((outer, number)) = at.outside() else {
                let last = at.equation.checked_sub(1)?;
                return Some(Position::new(last, self.equations.get(last)?.length()));
            };
            let object = self.object(&outer)?;
            if object.is_container() {
                at = outer;
                continue;
            }
            return Some(match object.shown_before(number) {
                Some(last) => outer.inside(last, object.arguments[last].length()),
                None => outer,
            });
        }
    }
}
