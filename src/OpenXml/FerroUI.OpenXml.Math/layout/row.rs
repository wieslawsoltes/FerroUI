//! The content of an argument as a row of atoms with the room between them.

use super::engine::{Engine, Style};
use super::format::RunFormat;
use super::parts::{Laid, Part, Placed, RowMark};
use crate::alphabet::{is_slanted, styled};
use crate::font::TextKey;
use crate::model::{Alphabet, Argument, Break, Item, Kind, LetterStyle, Run};
use crate::operators::{class_of, is_sign_behind, space_width, spacing, Class};
use ferroui_drawingml::color::Rgba;
use ferroui_openxml::{Element, Ns};
use std::rc::Rc;

/// What an atom is for the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AtomKind {
    Normal,
    /// Room without a class, which its neighbours look through.
    Space,
    /// The sign for an alignment in an array.
    Align,
    /// The sign in front of the number of an equation.
    Number,
}

/// One part of a row that is not broken.
#[derive(Clone)]
pub(crate) struct Atom {
    pub laid: Laid,
    pub kind: AtomKind,
    /// The count of places it takes.
    pub length: usize,
    /// The places of the caret inside.
    pub inner: Vec<f64>,
    /// The em size.
    pub size: f64,
    pub is_slanted: bool,
    /// A line begins here.
    pub line_break: Option<Break>,
    /// The atom is set under those of other lines.
    pub is_aligned: bool,
    /// A line may be broken behind the atom, since it ends with a space.
    pub ends_word: bool,
    /// The line ends behind the atom.
    pub ends_line: bool,
    pub decoration: Option<Rc<Decoration>>,
}

/// What is drawn behind or through a run.
#[derive(Debug)]
pub(crate) struct Decoration {
    highlight: Option<Rgba>,
    underline: bool,
    strike: bool,
    color: Rgba,
    size: f64,
}

/// A decoration at its place in a row.
struct Decorated {
    decoration: Rc<Decoration>,
    start: f64,
    end: f64,
    ascent: f64,
    descent: f64,
}

impl Atom {
    fn new(laid: Laid, size: f64) -> Self {
        Self {
            laid,
            kind: AtomKind::Normal,
            length: 1,
            inner: Vec::new(),
            size,
            is_slanted: false,
            line_break: None,
            is_aligned: false,
            ends_word: false,
            ends_line: false,
            decoration: None,
        }
    }

    fn space(width: f64, size: f64) -> Self {
        Self {
            kind: AtomKind::Space,
            ..Self::new(Laid::space(width), size)
        }
    }
}

/// The character that stands for one of a run on the screen.
fn shown(character: char) -> char {
    match character {
        '-' => '−',
        '*' => '∗',
        '\'' => '′',
        '`' => '‵',
        'ⅅ' => '𝐷',
        'ⅆ' => '𝑑',
        'ⅇ' => '𝑒',
        'ⅈ' => '𝑖',
        'ⅉ' => '𝑗',
        _ => character,
    }
}

impl Engine<'_> {
    /// Lays out the content of an argument on one line.
    pub fn row(&mut self, argument: &Argument, style: Style) -> Laid {
        let style = style.resized(argument.size);
        let row = self.enter();
        if argument.is_empty() {
            return self.empty_row(argument, row, style);
        }
        let atoms = self.atoms(argument, style);
        self.assemble(atoms, row, 0, style)
    }

    fn empty_row(&mut self, argument: &Argument, row: usize, style: Style) -> Laid {
        let properties = argument
            .control
            .as_deref()
            .and_then(|control| control.child_local("rPr"));
        let format = self.format(properties);
        let size = self.scaled(format.size, style);
        let mut laid = self.placeholder(size, format.color);
        let (ascent, descent) = (laid.ascent.max(0.7 * size), laid.descent.max(0.2 * size));
        laid.push(
            0.0,
            0.0,
            Part::Row(RowMark {
                row,
                first: 0,
                stops: vec![laid.width / 2.0],
                ascent,
                descent,
            }),
        );
        laid
    }

    /// The atoms of an argument, with their classes as they are between each other.
    pub fn atoms(&mut self, argument: &Argument, style: Style) -> Vec<Atom> {
        let mut atoms = Vec::new();
        let mut offset = 0;
        for item in &argument.items {
            match item {
                Item::Run(run) => self.run(run, style, &mut atoms),
                Item::Object(object) => {
                    let node = self.node(object, offset, style);
                    let laid = self.object(&node);
                    let mut atom = Atom::new(laid, node.size);
                    atom.decoration = node.highlight.map(|color| {
                        let (highlight, size) = (Some(color), node.size);
                        Rc::new(Decoration {
                            highlight,
                            underline: false,
                            strike: false,
                            color: node.color,
                            size,
                        })
                    });
                    if let Kind::Box(properties) = &object.kind {
                        atom.line_break = properties.line_break;
                        atom.is_aligned = properties.align == Some(true);
                    }
                    atoms.push(atom);
                }
                Item::Other(element) if item.length() > 0 => {
                    self.other(element, style, &mut atoms);
                    if let Some(last) = atoms.last_mut() {
                        last.ends_line = item.is_line_break();
                    }
                }
                Item::Other(_) => {}
            }
            offset += item.length();
        }
        resolve_classes(&mut atoms);
        atoms
    }

    fn run(&mut self, run: &Run, style: Style, atoms: &mut Vec<Atom>) {
        let format = self.format(run.format.as_deref());
        let size = self.scaled(format.size, style);
        let first = atoms.len();
        if format.is_hidden {
            atoms.extend(run.text.chars().map(|_| Atom::space(0.0, size)));
        } else if run.properties.is_normal {
            self.normal_text(&run.text, &format, size, atoms);
        } else {
            self.mathematics(run, &format, style, size, atoms);
        }
        let Some(atom) = atoms.get_mut(first) else {
            return;
        };
        atom.line_break = run.properties.line_break;
        if run.properties.align {
            // The sign belongs to the first operator of the run.
            let operator = atoms[first..]
                .iter()
                .position(|atom| matches!(atom.laid.left, Class::Relation | Class::Binary));
            atoms[first + operator.unwrap_or(0)].is_aligned = true;
        }
        if format.highlight.is_some() || format.underline || format.strike {
            let decoration = Rc::new(Decoration {
                highlight: format.highlight,
                underline: format.underline,
                strike: format.strike,
                color: format.color,
                size,
            });
            for atom in &mut atoms[first..] {
                atom.decoration = Some(Rc::clone(&decoration));
            }
        }
    }

    fn mathematics(
        &self,
        run: &Run,
        format: &RunFormat,
        style: Style,
        size: f64,
        atoms: &mut Vec<Atom>,
    ) {
        let properties = &run.properties;
        let is_plain = |own: Option<LetterStyle>| matches!(own, Some(LetterStyle::Plain));
        let is_bold = matches!(
            properties.style,
            Some(LetterStyle::Bold | LetterStyle::BoldItalic)
        );
        let is_italic = matches!(
            properties.style,
            None | Some(LetterStyle::Italic | LetterStyle::BoldItalic)
        ) && matches!(
            properties.alphabet,
            None | Some(Alphabet::Roman | Alphabet::SansSerif)
        );
        let characters: Vec<char> = run.text.chars().collect();
        for (index, character) in characters.iter().copied().enumerate() {
            let is_sign = !properties.is_literal;
            if is_sign && matches!(character, '&' | '#') {
                let kind = if character == '&' {
                    AtomKind::Align
                } else {
                    AtomKind::Number
                };
                atoms.push(Atom {
                    kind,
                    ..Atom::space(0.0, size)
                });
                continue;
            }
            if let Some(width) = space_width(character) {
                atoms.push(Atom::space(width * size, size));
                continue;
            }
            if character.is_whitespace() || character.is_control() {
                let width = self
                    .font
                    .glyph(' ')
                    .map_or(0.25, |glyph| self.font.advance(glyph));
                atoms.push(Atom {
                    ends_word: true,
                    ..Atom::space(width * size, size)
                });
                continue;
            }
            let drawn = if is_plain(properties.style) && matches!(character, 'ⅅ'..='ⅉ') {
                character
            } else {
                shown(character)
            };
            let letter = styled(drawn, properties.alphabet, properties.style);
            let mut laid = self.character(
                letter,
                (drawn, is_bold, is_italic),
                style,
                size,
                format.color,
            );
            if matches!(character, 'ⅆ' | 'ⅅ') {
                // A differential has the room of an operator before it.
                laid.left = Class::Operator;
            }
            let is_digit = |at: Option<usize>| {
                at.and_then(|at| characters.get(at))
                    .is_some_and(char::is_ascii_digit)
            };
            if character == ',' && is_digit(index.checked_sub(1)) && is_digit(Some(index + 1)) {
                laid = laid.with_class(Class::Ordinary, Class::Ordinary);
            }
            let is_slanted = laid.italic > 0.0 || is_slanted(letter);
            atoms.push(Atom {
                is_slanted,
                ..Atom::new(laid, size)
            });
        }
    }

    /// Text that is no mathematics, by words.
    fn normal_text(&self, text: &str, format: &RunFormat, size: f64, atoms: &mut Vec<Atom>) {
        for word in text.split_inclusive(' ') {
            let key = TextKey {
                text: word.into(),
                family: format.family.clone(),
                is_bold: format.is_bold,
                is_italic: format.is_italic,
            };
            let (laid, glyphs) = self.text(key, size, format.color);
            let scale = size / crate::font::TextGlyphs::SIZE;
            let inner = glyphs
                .stops
                .iter()
                .skip(1)
                .rev()
                .skip(1)
                .rev()
                .map(|stop| stop * scale)
                .collect();
            atoms.push(Atom {
                length: word.chars().count(),
                inner,
                ends_word: word.ends_with(' '),
                ..Atom::new(laid, size)
            });
        }
    }

    /// A run of the document in the equation: its text is shown.
    fn other(&self, element: &Element, style: Style, atoms: &mut Vec<Atom>) {
        let format = self.format(element.child_local("rPr"));
        let size = self.scaled(format.size, style);
        let text: String = element
            .elements()
            .filter(|child| child.local == "t" && matches!(child.ns, Ns::W | Ns::M | Ns::A))
            .map(Element::text)
            .collect();
        if text.is_empty() {
            atoms.push(Atom::space(0.0, size));
            return;
        }
        let first = atoms.len();
        self.normal_text(&text, &format, size, atoms);
        // The run is one place for the caret, which no word of it is alone.
        for (index, atom) in atoms[first..].iter_mut().enumerate() {
            atom.inner.clear();
            atom.length = usize::from(index == 0);
        }
    }

    /// Puts atoms beside each other. `first` is the offset of the first one in its argument.
    pub fn assemble(&self, atoms: Vec<Atom>, row: usize, first: usize, style: Style) -> Laid {
        let mut laid = Laid::default();
        let mut stops = vec![0.0];
        let mut x = 0.0;
        let mut before = None;
        let mut decorations: Vec<Decorated> = Vec::new();
        let mut parts: Vec<Placed> = Vec::with_capacity(atoms.len() + 1);
        let count = atoms
            .iter()
            .filter(|atom| atom.kind == AtomKind::Normal)
            .count();
        let (mut left, mut right) = (None, Class::Ordinary);
        let strut = atoms.iter().map(|atom| atom.size).fold(0.0, f64::max);
        for atom in atoms {
            let end = x;
            if atom.kind == AtomKind::Normal {
                x += room_between(before, &atom, style);
                before = Some(Neighbour::of(&atom));
                left = left.or(Some(atom.laid.left));
                right = atom.laid.right;
                if count == 1 && laid.parts.is_empty() {
                    laid.letter = atom.laid.letter;
                    laid.accent = atom.laid.accent.map(|place| place + x);
                    laid.is_large = atom.laid.is_large;
                }
            }
            if let Some(stop) = stops.last_mut().filter(|_| atom.length > 0) {
                *stop = if stop == &0.0 && end == 0.0 {
                    0.0
                } else {
                    (end + x) / 2.0
                };
            }
            stops.extend(atom.inner.iter().map(|stop| x + stop));
            let width = atom.laid.width;
            if atom.length > 0 {
                stops.push(x + width);
            } else if let Some(stop) = stops.last_mut() {
                // The further words of a run that is one place.
                *stop = x + width;
            }
            if let Some(decoration) = atom.decoration {
                let known = decorations
                    .last()
                    .is_some_and(|last| Rc::ptr_eq(&last.decoration, &decoration));
                if !known {
                    let (ascent, descent) = (0.75 * decoration.size, 0.22 * decoration.size);
                    decorations.push(Decorated {
                        decoration,
                        start: x,
                        end: x,
                        ascent,
                        descent,
                    });
                }
                if let Some(last) = decorations.last_mut() {
                    last.end = x + width;
                    last.ascent = last.ascent.max(atom.laid.ascent);
                    last.descent = last.descent.max(atom.laid.descent);
                }
            }
            laid.cover(atom.laid.ascent, atom.laid.descent);
            if !atom.laid.parts.is_empty() {
                parts.push(Placed {
                    x,
                    y: 0.0,
                    part: Part::Laid(atom.laid),
                });
            }
            x += width;
        }
        if count != 1 {
            laid.letter = None;
        }
        laid.width = x;
        laid.italic = before.map_or(0.0, |before: Neighbour| before.italic);
        (laid.left, laid.right) = (left.unwrap_or_default(), right);
        let (ascent, descent) = (laid.ascent.max(0.7 * strut), laid.descent.max(0.2 * strut));
        for Decorated {
            decoration,
            start,
            end,
            ascent,
            descent,
        } in decorations
        {
            let mut rule = |top: f64, height: f64, color| {
                laid.parts.push(Placed {
                    x: start,
                    y: -top,
                    part: Part::Rule {
                        width: end - start,
                        height,
                        color,
                    },
                });
            };
            if let Some(color) = decoration.highlight {
                rule(ascent, ascent + descent, color);
            }
            let thickness = 0.05 * decoration.size;
            if decoration.underline {
                rule(-0.1 * decoration.size, thickness, decoration.color);
            }
            if decoration.strike {
                rule(0.26 * decoration.size, thickness, decoration.color);
            }
        }
        laid.parts.append(&mut parts);
        laid.push(
            0.0,
            0.0,
            Part::Row(RowMark {
                row,
                first,
                stops,
                ascent,
                descent,
            }),
        );
        laid
    }
}

/// What an atom is for the next one.
#[derive(Clone, Copy)]
pub(crate) struct Neighbour {
    class: Class,
    italic: f64,
    is_slanted: bool,
}

impl Neighbour {
    pub fn of(atom: &Atom) -> Self {
        Self {
            class: atom.laid.right,
            italic: atom.laid.italic,
            is_slanted: atom.is_slanted,
        }
    }
}

/// The room in front of an atom. A slanted letter leans into an upright one behind it, which
/// has to give way.
pub(crate) fn room_between(before: Option<Neighbour>, atom: &Atom, style: Style) -> f64 {
    let Some(before) = before else { return 0.0 };
    let lean = if before.is_slanted && !atom.is_slanted {
        before.italic
    } else {
        0.0
    };
    lean + spacing(before.class, atom.laid.left, style.is_script()) / 18.0 * atom.size
}

/// Makes operators that have nothing to work on signs: the minus of a negative number, the plus
/// at the end of a row.
pub(crate) fn resolve_classes(atoms: &mut [Atom]) {
    let normal: Vec<usize> = (0..atoms.len())
        .filter(|index| atoms[*index].kind == AtomKind::Normal)
        .collect();
    let mut before = None;
    for (at, index) in normal.iter().enumerate() {
        let next = normal.get(at + 1).map(|next| atoms[*next].laid.left);
        let laid = &mut atoms[*index].laid;
        let ends = matches!(
            next,
            None | Some(Class::Relation | Class::Close | Class::Punctuation)
        );
        if laid.left == Class::Binary
            && laid.right == Class::Binary
            && (is_sign_behind(before) || ends)
        {
            (laid.left, laid.right) = (Class::Ordinary, Class::Ordinary);
        }
        before = Some(atoms[*index].laid.right);
    }
}

/// The class of a row with a single operator in it, and of any other content.
pub(crate) fn class_of_argument(argument: &Argument) -> Option<Class> {
    match argument.items.as_slice() {
        [Item::Run(run)] => {
            let mut characters = run.text.chars();
            match (characters.next(), characters.next()) {
                (Some(character), None) => Some(class_of(shown(character))),
                _ => None,
            }
        }
        _ => None,
    }
}
