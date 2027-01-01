//! Equations on lines: where they are broken, and how the lines are aligned.

use super::engine::{Engine, Style};
use super::parts::Laid;
use super::row::{room_between, Atom, AtomKind, Neighbour};
use crate::model::{Argument, Justification, Math, OperatorBreak, SubtractionBreak};
use crate::operators::Class;
use crate::position::Position;
use ferroui_openxml::units::twips_to_pixels;
use std::collections::VecDeque;

/// How far the lines of an equation after the first one are moved in when the document does not
/// say it: an inch.
const WRAP_INDENT: i32 = 1440;

/// A line of an equation at its place. The baseline of the first line is at 0.
pub(crate) struct PlacedLine {
    pub laid: Laid,
    pub x: f64,
    pub y: f64,
    pub equation: usize,
}

/// A line of an equation before its place is known.
struct Line {
    laid: Laid,
    /// Where its operators begin.
    operators: Vec<f64>,
    /// Where the operator begins that is set under those of the other lines.
    aligned: Option<f64>,
    /// The operator of the first line that the first one of this line is set under.
    align_at: Option<u8>,
    /// The line was not begun by hand.
    is_wrapped: bool,
}

/// Where each atom of a row begins and ends.
fn measure<'a>(
    atoms: impl Iterator<Item = &'a Atom> + 'a,
    style: Style,
) -> impl Iterator<Item = (f64, f64)> + 'a {
    let mut x = 0.0;
    let mut before = None;
    atoms.map(move |atom| {
        if atom.kind == AtomKind::Normal {
            x += room_between(before, atom, style);
            before = Some(Neighbour::of(atom));
        }
        let start = x;
        x += atom.laid.width;
        (start, x)
    })
}

fn is_operator(atom: &Atom) -> bool {
    atom.kind == AtomKind::Normal
        && matches!(
            (atom.laid.left, atom.laid.right),
            (Class::Relation, Class::Relation) | (Class::Binary, Class::Binary)
        )
}

/// Finds the places where a row may be broken, with how bad each one is: in brackets that are
/// only characters, and at operators that bind more than a relation does.
struct Breaks {
    rule: OperatorBreak,
    depth: u32,
}

impl Breaks {
    /// Whether the row may be broken at the next atom: before it, or behind it.
    fn at(&mut self, atom: &Atom) -> Option<(bool, f64)> {
        match (atom.laid.left, atom.laid.right) {
            (Class::Open, Class::Open) => self.depth += 1,
            (Class::Close, Class::Close) => self.depth = self.depth.saturating_sub(1),
            _ => {}
        }
        let nested = f64::from(self.depth.min(8)) * 0.5;
        if is_operator(atom) {
            let cost = nested
                + if atom.laid.left == Class::Binary {
                    0.12
                } else {
                    0.0
                };
            Some((self.rule == OperatorBreak::After, cost))
        } else if atom.ends_word {
            Some((true, nested + 0.05))
        } else {
            None
        }
    }
}

impl Engine<'_> {
    fn style_of(&self, math: &Math) -> Style {
        if math.is_display && self.options.defaults.display != Some(false) {
            Style::DISPLAY
        } else {
            Style::TEXT
        }
    }

    /// All equations on their lines, and the width they take.
    pub fn paragraph(&mut self, math: &Math) -> (Vec<PlacedLine>, f64) {
        let style = self.style_of(math);
        let defaults = self.options.defaults;
        let margin = |twips: Option<i32>| twips_to_pixels(twips.unwrap_or(0).clamp(0, 31_680));
        let (left, right) = if math.is_display {
            (margin(defaults.left_margin), margin(defaults.right_margin))
        } else {
            (0.0, 0.0)
        };
        let is_bounded = self.options.width.is_finite();
        let size = self.options.format.size;
        let room = (self.options.width - left - right).max(size);
        let indent = match (math.is_display, defaults.wrap_right) {
            (false, _) | (_, Some(true)) => 0.0,
            _ => twips_to_pixels(defaults.wrap_indent.unwrap_or(WRAP_INDENT).clamp(0, 31_680))
                .min(room * 0.25),
        };
        let mut placed: Vec<PlacedLine> = Vec::new();
        // The place of each line in the block, where the lines of an equation belong together.
        let mut aligned: Vec<Option<f64>> = Vec::new();
        for (number, equation) in math.equations.iter().enumerate() {
            self.at = Position::new(number, 0);
            let lines = self.lines(equation, style, room, indent);
            let first_operators = lines
                .first()
                .map(|line| line.operators.clone())
                .unwrap_or_default();
            for (index, line) in lines.into_iter().enumerate() {
                let width = line.laid.full_width();
                let under = line
                    .align_at
                    .and_then(|number| first_operators.get(usize::from(number).checked_sub(1)?));
                let x = match (index, under, line.operators.first()) {
                    (0, ..) => 0.0,
                    (_, Some(under), Some(own)) => under - own,
                    _ if line.is_wrapped
                        && defaults.wrap_right == Some(true)
                        && is_bounded
                        && math.is_display =>
                    {
                        room - width
                    }
                    // A line that is too long for its indent begins further to the left.
                    _ if line.is_wrapped => indent.min((room - width).max(0.0)),
                    _ => 0.0,
                };
                aligned.push(line.aligned.map(|own| x + own));
                placed.push(PlacedLine {
                    laid: line.laid,
                    x,
                    y: 0.0,
                    equation: number,
                });
            }
        }
        // Lines with a sign for alignment are moved until the signs are under each other.
        if let Some(most) = aligned
            .iter()
            .flatten()
            .copied()
            .reduce(f64::max)
            .filter(|_| aligned.iter().flatten().count() > 1)
        {
            for (line, own) in placed.iter_mut().zip(&aligned) {
                line.x += own.map_or(0.0, |own| most - own);
            }
        }
        let start = placed
            .iter()
            .map(|line| line.x)
            .reduce(f64::min)
            .unwrap_or(0.0);
        let end = placed
            .iter()
            .map(|line| line.x + line.laid.full_width())
            .reduce(f64::max)
            .unwrap_or(0.0);
        let block = end - start;
        let room = if is_bounded { room } else { block };
        let justification = math
            .justification
            .or(defaults.justification)
            .filter(|_| math.is_display)
            .unwrap_or(if math.is_display {
                Justification::CenterGroup
            } else {
                Justification::Left
            });
        for line in &mut placed {
            line.x = left
                + match justification {
                    Justification::Left => line.x - start,
                    Justification::Right => line.x - start + room - block,
                    // What does not fit begins at the left edge.
                    Justification::CenterGroup => line.x - start + ((room - block) / 2.0).max(0.0),
                    Justification::Center if aligned.iter().any(Option::is_some) => {
                        line.x - start + ((room - block) / 2.0).max(0.0)
                    }
                    Justification::Center => ((room - line.laid.full_width()) / 2.0).max(0.0),
                };
        }
        self.stack(&mut placed, size);
        (
            placed,
            if is_bounded && math.is_display {
                left + room + right
            } else {
                left + block + right
            },
        )
    }

    /// Gives the lines their heights under each other.
    fn stack(&self, lines: &mut [PlacedLine], size: f64) {
        let defaults = self.options.defaults;
        let gap = |twips: Option<i32>| {
            twips.map_or(0.25 * size, |twips| twips_to_pixels(twips.clamp(0, 31_680)))
        };
        let (within, between) = (gap(defaults.space_within), gap(defaults.space_between));
        let mut y = 0.0;
        for index in 1..lines.len() {
            let (before, line) = (&lines[index - 1], &lines[index]);
            let gap = if before.equation == line.equation {
                within
            } else {
                between
            };
            y += (before.laid.descent.max(0.2 * size) + gap + line.laid.ascent.max(0.7 * size))
                .max(1.2 * size);
            lines[index].y = y;
        }
    }

    /// Breaks an equation into lines.
    fn lines(&mut self, argument: &Argument, style: Style, room: f64, indent: f64) -> Vec<Line> {
        if argument.is_empty() {
            let laid = self.row(argument, style);
            return vec![Line {
                laid,
                operators: Vec::new(),
                aligned: None,
                align_at: None,
                is_wrapped: false,
            }];
        }
        let style = style.resized(argument.size);
        let row = self.enter();
        let mut atoms: VecDeque<Atom> = self.atoms(argument, style).into();
        let wrapping = Wrapping {
            row,
            style,
            room,
            indent,
            rule: self
                .options
                .defaults
                .operator_break
                .unwrap_or(OperatorBreak::Before),
        };
        let mut lines = Vec::new();
        let mut first = 0;
        while !atoms.is_empty() {
            let mut ends_line = false;
            let by_hand = atoms.iter().enumerate().position(|(index, atom)| {
                let is_end = index > 0 && (ends_line || atom.line_break.is_some());
                ends_line = atom.ends_line;
                is_end
            });
            let count = by_hand.unwrap_or(atoms.len());
            self.wrap(
                atoms.drain(..count).collect(),
                &wrapping,
                &mut first,
                &mut lines,
            );
        }
        lines
    }

    /// Breaks a part of an equation that has no breaks made by hand.
    fn wrap(
        &self,
        mut atoms: VecDeque<Atom>,
        wrapping: &Wrapping,
        first: &mut usize,
        lines: &mut Vec<Line>,
    ) {
        let Wrapping { style, rule, .. } = *wrapping;
        let mut align_at = atoms
            .front()
            .and_then(|atom| atom.line_break)
            .and_then(|own| own.align_at);
        let mut is_wrapped = false;
        while !atoms.is_empty() {
            let available = if is_wrapped {
                wrapping.room - wrapping.indent
            } else {
                wrapping.room
            };
            let count = best_break(&atoms, available, rule, style).unwrap_or(atoms.len());
            let mut line: Vec<Atom> = atoms.drain(..count).collect();
            let places: Vec<(f64, f64)> = measure(line.iter(), style).collect();
            if let Some(operator) = atoms
                .front()
                .filter(|atom| rule == OperatorBreak::Repeat && is_operator(atom))
            {
                let sign = self.ending(operator, style);
                line.push(Atom {
                    length: 0,
                    line_break: None,
                    is_aligned: false,
                    ..sign
                });
                self.begin(&mut atoms, style);
            }
            let starts = |is_wanted: fn(&Atom) -> bool| {
                line.iter()
                    .zip(&places)
                    .filter(move |(atom, _)| is_wanted(atom))
                    .map(|(_, (start, _))| *start)
            };
            let operators = starts(is_operator).collect();
            let aligned = starts(|atom| atom.is_aligned).next();
            let length: usize = line.iter().map(|atom| atom.length).sum();
            let laid = self.assemble(line, wrapping.row, *first, style);
            *first += length;
            lines.push(Line {
                laid,
                operators,
                aligned,
                align_at: align_at.take(),
                is_wrapped,
            });
            is_wrapped = true;
        }
    }

    fn is_minus(&self, atom: &Atom) -> bool {
        atom.laid
            .letter
            .is_some_and(|letter| Some(letter.glyph) == self.font.glyph('−'))
    }

    fn with_sign(&self, atom: &Atom, sign: char, style: Style) -> Atom {
        let color = self.options.format.color;
        let (left, right) = (atom.laid.left, atom.laid.right);
        let laid = self
            .character(sign, (sign, false, false), style, atom.size, color)
            .with_class(left, right);
        Atom {
            laid,
            ..atom.clone()
        }
    }

    /// The operator as it ends a line that the next one repeats it on.
    fn ending(&self, operator: &Atom, style: Style) -> Atom {
        match self.options.defaults.subtraction_break {
            Some(SubtractionBreak::PlusMinus) if self.is_minus(operator) => {
                self.with_sign(operator, '+', style)
            }
            _ => operator.clone(),
        }
    }

    /// Changes the operator at the start of a line where a minus is repeated as a plus.
    fn begin(&self, atoms: &mut VecDeque<Atom>, style: Style) {
        let is_changed =
            self.options.defaults.subtraction_break == Some(SubtractionBreak::MinusPlus);
        if let Some(first) = atoms
            .front_mut()
            .filter(|first| is_changed && self.is_minus(first))
        {
            *first = self.with_sign(first, '+', style);
        }
    }

    /// The pieces of an equation between the places where a line of text may be broken.
    pub fn pieces(&mut self, math: &Math) -> Vec<Laid> {
        let style = self.style_of(math);
        let Some(equation) = math.equations.first() else {
            return Vec::new();
        };
        self.at = Position::default();
        if equation.is_empty() {
            return vec![self.row(equation, style)];
        }
        let style = style.resized(equation.size);
        let row = self.enter();
        let mut atoms: VecDeque<Atom> = self.atoms(equation, style).into();
        let rule = match self.options.defaults.operator_break {
            Some(OperatorBreak::After) => OperatorBreak::After,
            _ => OperatorBreak::Before,
        };
        let places: Vec<(f64, f64)> = measure(atoms.iter(), style).collect();
        let mut breaks = Breaks { rule, depth: 0 };
        let mut ends = Vec::new();
        for (index, atom) in atoms.iter().enumerate() {
            if let Some((is_behind, _)) = breaks.at(atom).filter(|(_, cost)| *cost < 0.5) {
                ends.push(index + usize::from(is_behind));
            }
        }
        ends.push(atoms.len());
        let mut pieces = Vec::with_capacity(ends.len());
        let (mut first, mut start) = (0, 0);
        for end in ends {
            if end <= start {
                continue;
            }
            let piece: Vec<Atom> = atoms.drain(..end - start).collect();
            let length: usize = piece.iter().map(|atom| atom.length).sum();
            let mut laid = self.assemble(piece, row, first, style);
            // The room in front of the next piece belongs to this one: it is lost at the end of
            // a line.
            let next = places
                .get(end)
                .map_or(places[end - 1].1 + laid.italic, |(start, _)| *start);
            laid.width = next - places[start].0;
            laid.italic = 0.0;
            pieces.push(laid);
            first += length;
            start = end;
        }
        pieces
    }
}

/// How the lines of an equation are broken.
struct Wrapping {
    row: usize,
    style: Style,
    /// The width of the first line, and what the next ones have less.
    room: f64,
    indent: f64,
    rule: OperatorBreak,
}

/// The best place to break a row so that the part before it fits. Where none does, it is the
/// first one. Nothing is broken when everything fits.
fn best_break(
    atoms: &VecDeque<Atom>,
    room: f64,
    rule: OperatorBreak,
    style: Style,
) -> Option<usize> {
    let mut breaks = Breaks { rule, depth: 0 };
    let mut best: Option<(usize, f64)> = None;
    let mut before = 0.0;
    let mut is_full = false;
    for (index, (atom, (_, end))) in atoms.iter().zip(measure(atoms.iter(), style)).enumerate() {
        if let Some((is_behind, cost)) = breaks.at(atom) {
            let at = index + usize::from(is_behind);
            // The sign that is repeated needs room as well.
            let length = if is_behind || rule == OperatorBreak::Repeat {
                end
            } else {
                before
            };
            if (1..atoms.len()).contains(&at) {
                let badness = cost + 1.0 - length / room;
                if length <= room && best.is_none_or(|(_, other)| badness <= other) {
                    best = Some((at, badness));
                } else if length > room && best.is_none() {
                    return Some(at);
                }
            }
        }
        is_full |= end > room;
        if is_full && best.is_some() {
            break;
        }
        before = end;
    }
    best.filter(|_| is_full).map(|(at, _)| at)
}
