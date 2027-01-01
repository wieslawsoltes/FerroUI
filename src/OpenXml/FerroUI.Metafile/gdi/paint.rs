//! Brushes and pens as paint, and the raster operations of both.

use super::objects::{Brush, Pen, BLACK, WHITE};
use super::Device;
use crate::bitmap::{pixel, Image, CLEAR};
use crate::operation::{Cap, Join, Mix, Paint, Repeat, Stroke, Tiles};
use crate::outline::Outline;
use crate::pattern::{pattern_image, pattern_kind, pattern_paint};
use ferroui_geometry::{Matrix, Point};
use ferroui_graphics_contracts::Color;
use std::rc::Rc;

pub(crate) fn inverse(color: Color) -> Color {
    Color {
        r: 255 - color.r,
        g: 255 - color.g,
        b: 255 - color.b,
        ..color
    }
}

/// The raster operations of pens and brushes, other than the one that covers what is beneath.
mod rop2 {
    pub const BLACK: u32 = 1;
    pub const MASK_NOT_PEN: u32 = 3;
    pub const NOT_COPY_PEN: u32 = 4;
    pub const NOT: u32 = 6;
    pub const XOR_PEN: u32 = 7;
    pub const MASK_PEN: u32 = 9;
    pub const NOT_XOR_PEN: u32 = 10;
    pub const NOP: u32 = 11;
    pub const MERGE_NOT_PEN: u32 = 12;
    pub const MERGE_PEN: u32 = 15;
    pub const WHITE: u32 = 16;
}

impl Device<'_> {
    /// How the raster operation mixes colors. `None` when nothing is drawn.
    pub(super) fn mix(&self) -> Option<Mix> {
        Some(match self.state.mix {
            rop2::NOP => return None,
            rop2::NOT | rop2::XOR_PEN | rop2::NOT_XOR_PEN => Mix::Difference,
            rop2::MASK_PEN | rop2::MASK_NOT_PEN => Mix::Multiply,
            rop2::MERGE_PEN | rop2::MERGE_NOT_PEN => Mix::Screen,
            _ => Mix::Cover,
        })
    }

    /// The color as the raster operation has it.
    fn mixed(&self, color: Color) -> Color {
        match self.state.mix {
            rop2::BLACK => BLACK,
            rop2::WHITE | rop2::NOT => WHITE,
            rop2::NOT_COPY_PEN | rop2::MASK_NOT_PEN | rop2::MERGE_NOT_PEN | rop2::NOT_XOR_PEN => {
                inverse(color)
            }
            _ => color,
        }
    }

    pub(super) fn fill_paint(&mut self) -> Option<Paint> {
        let brush = self.state.brush.clone();
        self.brush_paint(&brush)
    }

    pub(super) fn brush_paint(&mut self, brush: &Brush) -> Option<Paint> {
        let origin = self.state.brush_origin;
        let origin = Point::new(
            origin.x * self.to_picture.m11 + self.to_picture.m31,
            origin.y * self.to_picture.m22 + self.to_picture.m32,
        );
        Some(match brush {
            Brush::Null => return None,
            Brush::Solid(color) => Paint::Solid(self.mixed(*color)),
            Brush::Hatched(number, color) => {
                let line = self.mixed(*color);
                let ground = if self.state.is_opaque {
                    self.mixed(self.state.back_color)
                } else {
                    Color { a: 0, ..line }
                };
                let key = (*number as usize, pixel(line), pixel(ground));
                let image = match self.patterns.get(&key) {
                    Some(image) => Rc::clone(image),
                    None => {
                        let kind = pattern_kind(*number);
                        let Some(image) = pattern_image(kind, line, ground, &mut self.out.pixels)
                        else {
                            return Some(Paint::Solid(line));
                        };
                        self.patterns.insert(key, Rc::clone(&image));
                        image
                    }
                };
                pattern_paint(&image, self.pixel, origin)
            }
            Brush::Pattern(image) => self.tiles(image, origin),
            Brush::Mono(image) => {
                let image = self.in_text_colors(image);
                self.tiles(&image, origin)
            }
        })
    }

    fn tiles(&self, image: &Rc<Image>, origin: Point) -> Paint {
        let matrix = Matrix::create_scale(self.pixel, self.pixel)
            * Matrix::create_translation(origin.x, origin.y);
        Paint::Tiles(Rc::new(Tiles {
            image: Rc::clone(image),
            matrix,
            repeat: Repeat::Tile,
        }))
    }

    /// A pattern of two colors in those of the text and its ground.
    fn in_text_colors(&mut self, image: &Rc<Image>) -> Rc<Image> {
        let Image::Pixels(pixels) = &**image else {
            return Rc::clone(image);
        };
        let (text, ground) = (pixel(self.state.text_color), pixel(self.state.back_color));
        let key = (Rc::as_ptr(image) as usize, text, ground);
        if let Some(known) = self.patterns.get(&key) {
            return Rc::clone(known);
        }
        let count = pixels.data.len() as u64;
        if self.out.pixels < count {
            return Rc::clone(image);
        }
        self.out.pixels -= count;
        let mut pixels = pixels.clone();
        pixels
            .data
            .iter_mut()
            .for_each(|pixel| *pixel = if *pixel == CLEAR { ground } else { text });
        let result = Rc::new(Image::Pixels(pixels));
        self.patterns.insert(key, Rc::clone(&result));
        // The address is a part of the key, so the image may not go away.
        self.kept.push(Rc::clone(image));
        result
    }

    pub(super) fn fill_with(&mut self, outline: &Rc<Outline>, paint: Paint, mix: Mix) {
        if !self.is_muted {
            self.out.fill(&self.state.clip, mix, outline, paint);
        }
    }

    /// Fills with the brush that is selected.
    pub(super) fn fill_outline(&mut self, outline: &Rc<Outline>) {
        if self.is_muted {
            return;
        }
        if let (Some(paint), Some(mix)) = (self.fill_paint(), self.mix()) {
            self.fill_with(outline, paint, mix);
        }
    }

    pub(super) fn stroke_outline(&mut self, outline: &Rc<Outline>, stroke: &Rc<Stroke>, mix: Mix) {
        if !self.is_muted {
            self.out.stroke(&self.state.clip, mix, outline, stroke);
        }
    }

    /// Draws the lines with the pen that is selected.
    pub(super) fn stroke_with_pen(&mut self, outline: &Rc<Outline>) {
        if self.is_muted {
            return;
        }
        let (Some(mut stroke), Some(mix)) = (self.stroke(), self.mix()) else {
            return;
        };
        self.out.limit_dashes(&mut stroke, outline);
        if !stroke.dashes.is_empty() && self.state.is_opaque && !self.state.pen.is_extended {
            // The gaps have the color of the ground.
            let paint = Paint::Solid(self.mixed(self.state.back_color));
            let ground = Stroke {
                paint,
                dashes: Vec::new(),
                ..stroke.clone()
            };
            self.stroke_outline(outline, &Rc::new(ground), mix);
        }
        self.stroke_outline(outline, &Rc::new(stroke), mix);
    }

    /// The pen that is selected, in the picture. `None` when it draws nothing.
    pub(super) fn stroke(&mut self) -> Option<Stroke> {
        let pen = Rc::clone(&self.state.pen);
        if pen.kind() == Pen::NULL {
            return None;
        }
        let paint = self.brush_paint(&pen.brush)?;
        let matrix = self.matrix();
        let (x, y) = (
            f64::hypot(matrix.m11, matrix.m12),
            f64::hypot(matrix.m21, matrix.m22),
        );
        // The width of a pen without all features is measured along the x axis.
        let is_geometric = !pen.is_extended || pen.style & Pen::GEOMETRIC != 0;
        let natural = if !is_geometric || pen.width == 0.0 {
            0.0
        } else if pen.is_extended {
            pen.width.abs() * (x * y).sqrt()
        } else {
            pen.width.abs() * x
        };
        let least = self.pixel * super::LEAST_WIDTH;
        let width = natural.max(least);
        // A wide pen without all features has no dashes.
        let has_dashes = pen.is_extended || pen.width.abs() <= 1.0;
        let is_wide = is_geometric && pen.is_extended;
        let in_pixels = |lengths: &[f64]| {
            lengths
                .iter()
                .map(|length| length * self.pixel / width)
                .collect()
        };
        let dashes: Vec<f64> = match pen.kind() {
            _ if !has_dashes => Vec::new(),
            Pen::USER_STYLE => {
                let unit = if is_geometric {
                    (x * y).sqrt()
                } else {
                    self.pixel
                };
                pen.dashes
                    .iter()
                    .map(|length| length * unit / width)
                    .collect()
            }
            Pen::ALTERNATE => in_pixels(&[1.0, 1.0]),
            Pen::DASH if is_wide => vec![3.0, 1.0],
            Pen::DOT if is_wide => vec![1.0, 1.0],
            Pen::DASH_DOT if is_wide => vec![3.0, 1.0, 1.0, 1.0],
            Pen::DASH_DOT_DOT if is_wide => vec![3.0, 1.0, 1.0, 1.0, 1.0, 1.0],
            Pen::DASH => in_pixels(&[18.0, 6.0]),
            Pen::DOT => in_pixels(&[3.0, 3.0]),
            Pen::DASH_DOT => in_pixels(&[9.0, 6.0, 3.0, 6.0]),
            Pen::DASH_DOT_DOT => in_pixels(&[9.0, 3.0, 3.0, 3.0, 3.0, 3.0]),
            _ => Vec::new(),
        };
        let dashes = if dashes.iter().all(|dash| dash.is_finite() && *dash >= 0.0)
            && dashes.iter().sum::<f64>() > 0.0
        {
            dashes
        } else {
            Vec::new()
        };
        let cap = match pen.style & 0xF00 {
            // The dashes of a thin line have straight ends.
            _ if !is_wide && !dashes.is_empty() => Cap::Flat,
            0x100 => Cap::Square,
            0x200 => Cap::Flat,
            _ => Cap::Round,
        };
        let join = match pen.style & 0xF000 {
            0x1000 => Join::Bevel,
            0x2000 => Join::Miter,
            _ => Join::Round,
        };
        // A page whose axes have other scales stretches a wide pen.
        let ratio = (x / y).max(y / x);
        let stretch = (pen.is_extended && natural > least && ratio > 1.05 && ratio.is_finite())
            .then(|| {
                let mean = (x * y).sqrt();
                Matrix::new(
                    matrix.m11 / mean,
                    matrix.m12 / mean,
                    matrix.m21 / mean,
                    matrix.m22 / mean,
                    0.0,
                    0.0,
                )
            });
        Some(Stroke {
            paint,
            width,
            dashes,
            dash_offset: 0.0,
            cap,
            join,
            miter_limit: self.state.miter_limit.max(1.0),
            stretch,
        })
    }
}
