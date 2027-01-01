//! The objects of a device context: pens, brushes, fonts, palettes and regions.

use crate::bitmap::Image;
use crate::font::Font;
use ferroui_geometry::Rect;
use ferroui_graphics_contracts::Color;
use std::collections::BTreeSet;
use std::rc::Rc;

pub(crate) const BLACK: Color = Color {
    a: 255,
    r: 0,
    g: 0,
    b: 0,
};
pub(crate) const WHITE: Color = Color {
    a: 255,
    r: 255,
    g: 255,
    b: 255,
};

/// A pen, in the values of its record.
#[derive(Clone, Debug)]
pub(crate) struct Pen {
    /// Kind, caps and joins.
    pub style: u32,
    pub width: f64,
    pub brush: Brush,
    /// The dashes of a pen that brings its own.
    pub dashes: Vec<f64>,
    /// The pen was made with all its features, and does not become solid when it is wide.
    pub is_extended: bool,
}

impl Pen {
    pub const SOLID: u32 = 0;
    pub const DASH: u32 = 1;
    pub const DOT: u32 = 2;
    pub const DASH_DOT: u32 = 3;
    pub const DASH_DOT_DOT: u32 = 4;
    pub const NULL: u32 = 5;
    pub const INSIDE_FRAME: u32 = 6;
    pub const USER_STYLE: u32 = 7;
    pub const ALTERNATE: u32 = 8;
    pub const GEOMETRIC: u32 = 0x10000;

    pub fn simple(style: u32, width: f64, color: Color) -> Self {
        Self {
            style,
            width,
            brush: Brush::Solid(color),
            dashes: Vec::new(),
            is_extended: false,
        }
    }

    pub fn kind(&self) -> u32 {
        self.style & 0xF
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Brush {
    Null,
    Solid(Color),
    /// A pattern of lines, by its number.
    Hatched(u32, Color),
    Pattern(Rc<Image>),
    /// A pattern in the colors of the text and its ground: what is clear shows the ground.
    Mono(Rc<Image>),
}

/// A font with its size and its direction.
#[derive(Clone, Debug)]
pub(crate) struct LogFont {
    pub font: Rc<Font>,
    /// The height of a line, or the negative height of the em square.
    pub height: f64,
    /// The mean width of the characters; 0 for that of the font.
    pub width: f64,
    /// The angle of the text, in tenths of a degree against the clock.
    pub escapement: f64,
    pub underline: bool,
    pub strike_out: bool,
    pub charset: u8,
}

/// The parts of the records of a font that are the same in all formats.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FontRecord {
    pub height: f64,
    pub width: f64,
    pub escapement: f64,
    pub weight: i32,
    /// Italic, underline, strike-out and the character set.
    pub flags: [u8; 4],
}

impl LogFont {
    pub fn new(record: FontRecord, name: &str) -> Self {
        let [italic, underline, strike_out, charset] = record.flags;
        // Fonts with an "@" in front are for vertical writing.
        let (family, charset) =
            crate::codepage::split_family(name.trim().trim_start_matches('@'), charset);
        let weight = if record.weight <= 0 {
            400
        } else {
            record.weight.min(1000) as u16
        };
        Self {
            font: Rc::new(Font {
                family: if family.is_empty() {
                    "Arial".into()
                } else {
                    family.into()
                },
                weight,
                italic: italic != 0,
                is_symbol: charset == crate::codepage::SYMBOL_CHARSET,
            }),
            height: record.height,
            width: record.width,
            escapement: record.escapement,
            underline: underline != 0,
            strike_out: strike_out != 0,
            charset,
        }
    }
}

impl Default for LogFont {
    fn default() -> Self {
        let record = FontRecord {
            height: 0.0,
            width: 0.0,
            escapement: 0.0,
            weight: 400,
            flags: [0; 4],
        };
        Self::new(record, "Arial")
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Object {
    Pen(Rc<Pen>),
    Brush(Brush),
    Font(Rc<LogFont>),
    Palette(Rc<Vec<Color>>),
    Region(Rc<Vec<Rect>>),
    /// Something without a use here. It has a number all the same.
    Other,
}

/// The objects by their numbers.
#[derive(Debug, Default)]
pub(crate) struct Objects {
    slots: Vec<Option<Object>>,
    free: BTreeSet<usize>,
}

impl Objects {
    /// Puts an object into the first place that is free.
    pub fn add(&mut self, object: Object) {
        match self.free.pop_first() {
            Some(index) => self.slots[index] = Some(object),
            None => self.slots.push(Some(object)),
        }
    }

    /// Puts an object into a place. A file has no more than 65,536 of them.
    pub fn set(&mut self, index: u32, object: Object) -> Option<()> {
        let index = usize::from(u16::try_from(index).ok()?);
        if index >= self.slots.len() {
            self.slots.resize(index + 1, None);
        }
        self.slots[index] = Some(object);
        Some(())
    }

    pub fn get(&self, index: u32) -> Option<&Object> {
        self.slots.get(usize::try_from(index).ok()?)?.as_ref()
    }

    pub fn remove(&mut self, index: u32) {
        let index = index as usize;
        if let Some(slot @ Some(_)) = self.slots.get_mut(index) {
            *slot = None;
            self.free.insert(index);
        }
    }
}

/// An object that every device has.
pub(crate) fn stock(index: u32) -> Option<Object> {
    let gray = |value: u8| {
        Brush::Solid(Color {
            a: 255,
            r: value,
            g: value,
            b: value,
        })
    };
    let pen = |style: u32, color: Color| Object::Pen(Rc::new(Pen::simple(style, 0.0, color)));
    let font = |name: &str| {
        let record = FontRecord {
            height: 0.0,
            width: 0.0,
            escapement: 0.0,
            weight: 400,
            flags: [0; 4],
        };
        Object::Font(Rc::new(LogFont::new(record, name)))
    };
    Some(match index {
        0 => Object::Brush(gray(255)),
        1 => Object::Brush(gray(192)),
        2 => Object::Brush(gray(128)),
        3 => Object::Brush(gray(64)),
        4 => Object::Brush(gray(0)),
        5 => Object::Brush(Brush::Null),
        6 => pen(Pen::SOLID, WHITE),
        7 => pen(Pen::SOLID, BLACK),
        8 => pen(Pen::NULL, BLACK),
        10 | 11 | 16 => font("Courier New"),
        12 | 13 | 14 | 17 => font("Arial"),
        15 => Object::Palette(Rc::new(Vec::new())),
        // The brush and the pen whose color a program sets.
        18 => Object::Brush(gray(255)),
        19 => pen(Pen::SOLID, BLACK),
        _ => return None,
    })
}
