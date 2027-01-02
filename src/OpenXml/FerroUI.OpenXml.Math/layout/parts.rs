//! Boxes: what a part of an equation becomes before its place is known.

use crate::operators::Class;
use ferroui_drawingml::color::Rgba;
use ferroui_rendering_contracts::media::{GlyphRun, GlyphTypeface};
use std::rc::Rc;

/// A single character of the font for mathematics, which scripts and accents are fitted to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Letter {
    pub glyph: u16,
    pub size: f64,
    /// The letter without its dot, for an accent over it.
    pub dotless: Option<u16>,
}

/// A laid out part of an equation. Its origin is at the left end of its baseline, and y goes
/// down.
#[derive(Clone, Default)]
pub(crate) struct Laid {
    pub width: f64,
    pub ascent: f64,
    pub descent: f64,
    /// How far the top right leans out of the width.
    pub italic: f64,
    /// Where the middle of an accent goes.
    pub accent: Option<f64>,
    /// What the part is for its neighbours on both sides.
    pub left: Class,
    pub right: Class,
    pub letter: Option<Letter>,
    /// A large operator of a displayed equation, which has its scripts as limits beside it.
    pub is_large: bool,
    pub parts: Vec<Placed>,
}

#[derive(Clone)]
pub(crate) struct Placed {
    pub x: f64,
    pub y: f64,
    pub part: Part,
}

#[derive(Clone)]
pub(crate) enum Part {
    /// A glyph of a font at a size.
    Glyph {
        typeface: Rc<GlyphTypeface>,
        glyph: u16,
        size: f64,
        color: Rgba,
    },
    /// Shaped text, which is scaled from the size it was shaped at.
    Text {
        run: Rc<GlyphRun>,
        scale: (f64, f64),
        color: Rgba,
    },
    /// A glyph that is drawn wider or taller than it is.
    Scaled {
        typeface: Rc<GlyphTypeface>,
        glyph: u16,
        size: f64,
        scale: (f64, f64),
        color: Rgba,
    },
    /// A filled rectangle with its top left corner at the place.
    Rule {
        width: f64,
        height: f64,
        color: Rgba,
    },
    /// A line from the place.
    Line {
        to: (f64, f64),
        thickness: f64,
        color: Rgba,
    },
    /// The dotted box of an empty argument.
    Placeholder {
        width: f64,
        height: f64,
        color: Rgba,
    },
    Laid(Laid),
    Row(RowMark),
}

/// Where the caret can be in an argument.
#[derive(Clone, Debug)]
pub(crate) struct RowMark {
    /// The number of the argument in the list of the layout.
    pub row: usize,
    /// The offset of the first place. An argument on several lines has several marks.
    pub first: usize,
    pub stops: Vec<f64>,
    pub ascent: f64,
    pub descent: f64,
}

impl Laid {
    /// A part without ink.
    pub fn space(width: f64) -> Self {
        Self {
            width,
            ..Self::default()
        }
    }

    pub fn height(&self) -> f64 {
        self.ascent + self.descent
    }

    /// The width with what leans out of it.
    pub fn full_width(&self) -> f64 {
        self.width + self.italic
    }

    pub fn with_class(mut self, left: Class, right: Class) -> Self {
        (self.left, self.right) = (left, right);
        self
    }

    /// Adds a box at a place, and covers it with the ascent and the descent. The width is for
    /// the caller.
    pub fn add(&mut self, laid: Laid, x: f64, y: f64) {
        self.cover(laid.ascent - y, laid.descent + y);
        self.parts.push(Placed {
            x,
            y,
            part: Part::Laid(laid),
        });
    }

    pub fn cover(&mut self, ascent: f64, descent: f64) {
        self.ascent = self.ascent.max(ascent);
        self.descent = self.descent.max(descent);
    }

    pub fn push(&mut self, x: f64, y: f64, part: Part) {
        self.parts.push(Placed { x, y, part });
    }

    /// Adds a horizontal bar with its top at a height over the baseline.
    pub fn bar(&mut self, x: f64, top: f64, width: f64, height: f64, color: Rgba) {
        self.cover(top, height - top);
        self.push(
            x,
            -top,
            Part::Rule {
                width,
                height,
                color,
            },
        );
    }

    /// The box moved up, as a box of its own on the baseline.
    pub fn raised(self, by: f64) -> Self {
        let (width, italic, accent, left, right) =
            (self.width, self.italic, self.accent, self.left, self.right);
        let (ascent, descent) = (self.ascent + by, self.descent - by);
        let mut outer = Laid {
            width,
            italic,
            accent,
            left,
            right,
            ascent,
            descent,
            is_large: self.is_large,
            ..Laid::default()
        };
        outer.push(0.0, -by, Part::Laid(self));
        outer
    }
}
