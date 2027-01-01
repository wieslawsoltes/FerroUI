//! What a metafile draws, in the order it draws it: the result of the parser, without anything of a
//! render backend.

use crate::bitmap::Image;
use crate::font::Font;
use crate::outline::Outline;
use crate::region::{Effort, Region};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_graphics_contracts::Color;
use std::rc::Rc;

/// A picture: its size and what is drawn. Its coordinates are 1/96 inch from the top left corner,
/// with y downwards.
#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub size: Size,
    pub operations: Vec<Operation>,
    /// The number of operations, those of the pictures in it included.
    pub(crate) weight: u64,
}

/// Something that is drawn.
#[derive(Clone, Debug)]
pub struct Operation {
    /// Where it is drawn.
    pub clip: Rc<Region>,
    pub mix: Mix,
    pub drawing: Drawing,
}

#[derive(Clone, Debug)]
pub enum Drawing {
    Fill {
        outline: Rc<Outline>,
        paint: Paint,
    },
    Stroke {
        outline: Rc<Outline>,
        stroke: Rc<Stroke>,
    },
    Image {
        image: Rc<Image>,
        /// The part of the image that is drawn, in its pixels.
        source: Rect,
        /// From the unit square to the place of that part.
        target: Matrix,
        opacity: f64,
    },
    Text {
        text: Text,
        paint: Paint,
    },
    /// Another metafile.
    Picture {
        picture: Rc<Picture>,
        /// From its coordinates to those of this one.
        matrix: Matrix,
    },
}

/// How the colors of something are mixed with those beneath it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mix {
    /// It covers what is beneath, as far as it is opaque.
    #[default]
    Cover,
    /// The darker parts of both, for the "and" of raster operations.
    Multiply,
    /// The lighter parts of both, for "or".
    Screen,
    /// The difference of both, for "exclusive or".
    Difference,
}

#[derive(Clone, Debug)]
pub enum Paint {
    Solid(Color),
    Gradient(Rc<Gradient>),
    Tiles(Rc<Tiles>),
}

/// How a gradient or a tile goes on behind its end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Tile,
    FlipX,
    FlipY,
    FlipXY,
    /// It does not.
    Once,
}

/// A gradient along a line.
#[derive(Clone, Debug)]
pub struct Gradient {
    pub from: Point,
    pub to: Point,
    /// The colors by their positions, from 0 to 1.
    pub stops: Rc<[(f64, Color)]>,
    pub repeat: Repeat,
    /// From the coordinates of the line to the picture.
    pub matrix: Matrix,
}

/// An image that is repeated.
#[derive(Clone, Debug)]
pub struct Tiles {
    pub image: Rc<Image>,
    /// From the pixels of the image to the picture.
    pub matrix: Matrix,
    pub repeat: Repeat,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cap {
    Flat,
    Square,
    #[default]
    Round,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Join {
    Miter,
    Bevel,
    #[default]
    Round,
}

/// How a line is drawn.
#[derive(Clone, Debug)]
pub struct Stroke {
    pub paint: Paint,
    pub width: f64,
    /// Lengths of dashes and gaps in turn, in widths of the line. Empty for a solid line.
    pub dashes: Vec<f64>,
    pub dash_offset: f64,
    pub cap: Cap,
    pub join: Join,
    pub miter_limit: f64,
    /// The pen is stretched by this matrix, which has no offset.
    pub stretch: Option<Matrix>,
}

/// Where the characters of a text go.
#[derive(Clone, Debug, PartialEq)]
pub enum Advance {
    /// As the font has it.
    Natural,
    /// The width of each character.
    Widths(Vec<f64>),
    /// The start of each character on its baseline.
    Points(Vec<Point>),
}

/// A line of text. Its own coordinates begin at the start of the baseline, with y downwards.
#[derive(Clone, Debug)]
pub struct Text {
    /// The characters, or the numbers of the glyphs of the font.
    pub units: Vec<u16>,
    pub is_glyphs: bool,
    pub font: Rc<Font>,
    /// The height of the em square.
    pub size: f64,
    /// The widths of the glyphs, 1 for their own.
    pub stretch: f64,
    pub advance: Advance,
    pub underline: bool,
    pub strike_out: bool,
    pub right_to_left: bool,
    /// From the coordinates of the text to the picture.
    pub matrix: Matrix,
}

/// Collects the operations of a picture, and knows what a file may still take. That is the same for a
/// file and for the metafiles in it.
#[derive(Debug)]
pub(crate) struct Output {
    pub operations: Vec<Operation>,
    pub effort: Effort,
    /// What may still be drawn.
    weight: u64,
    used: u64,
    /// The pixels that images may still have.
    pub pixels: u64,
    /// The points that outlines may still have.
    points: u64,
    /// The dashes that lines may still have.
    dashes: f64,
    /// How deep this picture is in others.
    pub depth: u32,
    /// The box around what is drawn.
    bounds: Option<Rect>,
}

/// The most operations of a picture, with those of the pictures in it. Long ones count as several.
const MOST_OPERATIONS: u64 = 2_000_000;
/// The most dashes of a picture. Lines with more of them are drawn solid.
const MOST_DASHES: f64 = 1e6;
/// The most dashes of a line.
const MOST_DASHES_OF_LINE: f64 = 50_000.0;
/// The most metafiles in one another.
pub(crate) const DEEPEST: u32 = 4;

impl Output {
    /// For a file of `length` bytes. The picture of it is in this one.
    pub fn new(length: usize) -> Self {
        Self {
            operations: Vec::new(),
            effort: Effort::default(),
            weight: MOST_OPERATIONS,
            used: 0,
            // A byte of run-length encoding makes up to 127 pixels.
            pixels: (length as u64 * 128).clamp(1 << 16, 1 << 26),
            // A point takes two bytes at least. Outlines that a file keeps are drawn several times.
            points: length as u64 * 16 + (1 << 20),
            dashes: MOST_DASHES,
            depth: 0,
            bounds: None,
        }
    }

    /// The output of a picture in this one. It takes what is left, until it is finished.
    pub fn inner(&mut self) -> Self {
        let Self {
            weight,
            pixels,
            points,
            dashes,
            depth,
            ..
        } = *self;
        let effort = Effort(self.effort.0);
        (
            self.weight,
            self.pixels,
            self.points,
            self.dashes,
            self.effort,
        ) = (0, 0, 0, 0.0, Effort(0));
        Self {
            operations: Vec::new(),
            effort,
            weight,
            used: 0,
            pixels,
            points,
            dashes,
            depth: depth + 1,
            bounds: None,
        }
    }

    /// Takes back what a picture in this one has left.
    pub fn finish(&mut self, inner: Self, size: Size) -> Picture {
        (self.weight, self.pixels, self.points) = (inner.weight, inner.pixels, inner.points);
        (self.dashes, self.effort) = (inner.dashes, inner.effort);
        Picture {
            size,
            operations: inner.operations,
            weight: inner.used,
        }
    }

    /// Whether an outline of `count` points can be made once more.
    pub fn has_points(&mut self, count: usize) -> bool {
        let count = count as u64;
        let has = count <= self.points;
        self.points = self.points.saturating_sub(count);
        has
    }

    /// Leaves the dashes of a line out when there are too many of them.
    pub fn limit_dashes(&mut self, stroke: &mut Stroke, outline: &Outline) {
        if stroke.dashes.is_empty() {
            return;
        }
        let pattern = stroke.dashes.iter().sum::<f64>() * stroke.width;
        let count = outline.length() / pattern * stroke.dashes.len() as f64;
        // The count may be no number.
        if count <= MOST_DASHES_OF_LINE.min(self.dashes) {
            self.dashes -= count;
        } else {
            stroke.dashes.clear();
        }
    }

    pub fn push(&mut self, clip: &Rc<Region>, mix: Mix, drawing: Drawing) {
        let (weight, area) = match &drawing {
            Drawing::Fill { outline, .. } | Drawing::Stroke { outline, .. } => {
                (1 + outline.commands.len() as u64 / 64, outline.bounds())
            }
            Drawing::Image { target, .. } => (
                1,
                Some(Rect::new(0.0, 0.0, 1.0, 1.0).transform_to_aabb(*target)),
            ),
            Drawing::Text { text, .. } => {
                let width = text.size * text.units.len() as f64 / 2.0;
                let area = Rect::new(0.0, -text.size, width, text.size);
                (
                    1 + text.units.len() as u64 / 16,
                    Some(area.transform_to_aabb(text.matrix)),
                )
            }
            Drawing::Picture { picture, matrix } => {
                let area = Rect::new(0.0, 0.0, picture.size.width, picture.size.height);
                (1 + picture.weight, Some(area.transform_to_aabb(*matrix)))
            }
        };
        let matrix = match &drawing {
            Drawing::Image { target: matrix, .. }
            | Drawing::Text {
                text: Text { matrix, .. },
                ..
            } => *matrix,
            Drawing::Picture { matrix, .. } => *matrix,
            Drawing::Fill { .. } | Drawing::Stroke { .. } => Matrix::IDENTITY,
        };
        let is_sane = [
            matrix.m11, matrix.m12, matrix.m21, matrix.m22, matrix.m31, matrix.m32,
        ]
        .iter()
        .all(|value| value.abs() < 1e7);
        if clip.is_empty() || self.weight < weight || !is_sane {
            return;
        }
        self.weight -= weight;
        self.used += weight;
        if let Some(area) = area {
            self.bounds = Some(self.bounds.map_or(area, |bounds| bounds.union(area)));
        }
        self.operations.push(Operation {
            clip: Rc::clone(clip),
            mix,
            drawing,
        });
    }

    pub fn fill(&mut self, clip: &Rc<Region>, mix: Mix, outline: &Rc<Outline>, paint: Paint) {
        if !outline.is_empty() {
            self.push(
                clip,
                mix,
                Drawing::Fill {
                    outline: Rc::clone(outline),
                    paint,
                },
            );
        }
    }

    pub fn stroke(
        &mut self,
        clip: &Rc<Region>,
        mix: Mix,
        outline: &Rc<Outline>,
        stroke: &Rc<Stroke>,
    ) {
        if !outline.is_empty() {
            self.push(
                clip,
                mix,
                Drawing::Stroke {
                    outline: Rc::clone(outline),
                    stroke: Rc::clone(stroke),
                },
            );
        }
    }

    pub fn bounds(&self) -> Option<Rect> {
        self.bounds
    }
}
