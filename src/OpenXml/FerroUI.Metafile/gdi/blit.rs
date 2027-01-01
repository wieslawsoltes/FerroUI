//! Bitmaps of a device context and their raster operations.

use super::objects::{Brush, Object};
use super::paint::inverse;
use super::{Device, BLACK, WHITE};
use crate::bitmap::{color_ref, Dib, Image, Pixel, Pixels, OPAQUE};
use crate::operation::{Drawing, Mix, Operation, Paint};
use crate::outline::{place, Outline};
use crate::region::Region;
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_graphics_contracts::Color;
use std::rc::Rc;

/// The operations of pattern, source and destination by the results for their eight cases.
pub(super) mod rop3 {
    pub const SOURCE_COPY: u8 = 0xCC;
    pub const NO_OPERATION: u8 = 0xAA;
}

/// A part of an image in its pixels. A negative size mirrors it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Part {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// What some operations on the same place come to: for each channel of each pixel the result over
/// black and the one over white. Whatever is beneath, each bit of the result is that of one of them.
#[derive(Debug)]
struct Outcome {
    width: u32,
    height: u32,
    over_black: Vec<[u8; 3]>,
    over_white: Vec<[u8; 3]>,
}

/// The bitmap that was drawn last, for operations that only make a picture together.
#[derive(Debug)]
pub(super) struct LastBlit {
    /// The place of its operation among all.
    index: usize,
    clip: Rc<Region>,
    target: Matrix,
    outcome: Outcome,
}

/// The bits of an operation for a pattern, a source and a destination.
fn operate(code: u8, pattern: u8, source: u8, below: u8) -> u8 {
    let mut result = 0;
    for case in 0..8u8 {
        if code & (1 << case) != 0 {
            let with = |bits: u8, flag: u8| if case & flag != 0 { bits } else { !bits };
            result |= with(pattern, 4) & with(source, 2) & with(below, 1);
        }
    }
    result
}

fn uses_source(code: u8) -> bool {
    (code >> 2) & 0x33 != code & 0x33
}

fn uses_pattern(code: u8) -> bool {
    code >> 4 != code & 0xF
}

fn is_near(a: Matrix, b: Matrix) -> bool {
    [
        (a.m11, b.m11),
        (a.m12, b.m12),
        (a.m21, b.m21),
        (a.m22, b.m22),
        (a.m31, b.m31),
        (a.m32, b.m32),
    ]
    .iter()
    .all(|(a, b)| (a - b).abs() < 1e-3)
}

impl Outcome {
    /// What is beneath, unchanged.
    fn nothing(width: u32, height: u32) -> Self {
        let count = width as usize * height as usize;
        Self {
            width,
            height,
            over_black: vec![[0; 3]; count],
            over_white: vec![[OPAQUE; 3]; count],
        }
    }

    /// The outcome with another operation after it. `mask` chooses the pixels the operation is for.
    fn then(&mut self, code: u8, pattern: Color, source: &Pixels, mask: Option<(&Pixels, u8)>) {
        let table = |code: u8, pattern: u8| -> Vec<(u8, u8)> {
            // Every bit of the result over a byte is that over black or white.
            (0..=255)
                .map(|source| {
                    (
                        operate(code, pattern, source, 0),
                        operate(code, pattern, source, 255),
                    )
                })
                .collect()
        };
        let tables = |code: u8| {
            [
                table(code, pattern.r),
                table(code, pattern.g),
                table(code, pattern.b),
            ]
        };
        let (first, other) = (tables(code), mask.map(|(mask, code)| (mask, tables(code))));
        for (index, source) in source.data.iter().enumerate() {
            let tables = match &other {
                // The first operation is for the white pixels of the mask.
                Some((mask, other)) if mask.data.get(index).is_none_or(|pixel| pixel[0] < 128) => {
                    other
                }
                _ => &first,
            };
            for channel in 0..3 {
                let (zeros, ones) = tables[channel][usize::from(source[channel])];
                for below in [
                    &mut self.over_black[index][channel],
                    &mut self.over_white[index][channel],
                ] {
                    *below = (zeros & !*below) | (ones & *below);
                }
            }
        }
    }

    /// The outcome as an image, and how it is mixed with what is beneath.
    fn image(&self) -> (Vec<Pixel>, Mix) {
        let pixels = || self.over_black.iter().zip(&self.over_white);
        let opaque = |[red, green, blue]: [u8; 3]| [red, green, blue, OPAQUE];
        // How much of what is beneath shows through each channel.
        let through = |(black, white): (&[u8; 3], &[u8; 3])| -> [i32; 3] {
            std::array::from_fn(|channel| i32::from(white[channel]) - i32::from(black[channel]))
        };
        let is_plain = pixels().all(|pair| {
            let [red, green, blue] = through(pair);
            red >= 0 && (red - green).abs() <= 2 && (red - blue).abs() <= 2
        });
        if !is_plain {
            if self.over_black.iter().all(|black| *black == [0; 3]) {
                return (
                    self.over_white.iter().map(|white| opaque(*white)).collect(),
                    Mix::Multiply,
                );
            }
            if self.over_white.iter().all(|white| *white == [OPAQUE; 3]) {
                return (
                    self.over_black.iter().map(|black| opaque(*black)).collect(),
                    Mix::Screen,
                );
            }
            if pixels()
                .all(|(black, white)| (0..3).all(|channel| black[channel] == !white[channel]))
            {
                return (
                    self.over_black.iter().map(|black| opaque(*black)).collect(),
                    Mix::Difference,
                );
            }
        }
        let data = pixels().map(|pair| {
            let shown = through(pair).iter().sum::<i32>().clamp(0, 765);
            let alpha = 255 - (shown + 1) / 3;
            if alpha == 0 {
                return [0; 4];
            }
            let straight =
                |value: u8| ((i32::from(value) * 255 + alpha / 2) / alpha).min(255) as u8;
            let [red, green, blue] = pair.0.map(straight);
            [red, green, blue, alpha as u8]
        });
        (data.collect(), Mix::Cover)
    }
}

/// The part of an image as an image of its own, in `size` pixels, the nearest ones.
fn cut(pixels: &Pixels, part: Rect, width: u32, height: u32) -> Pixels {
    let index = |at: u32, count: u32, start: f64, length: f64, limit: u32| {
        let place = start + (f64::from(at) + 0.5) / f64::from(count) * length;
        (place.max(0.0) as usize).min(limit as usize - 1)
    };
    let columns: Vec<_> = (0..width)
        .map(|x| index(x, width, part.x, part.width, pixels.width))
        .collect();
    let mut data = Vec::with_capacity(width as usize * height as usize);
    for y in 0..height {
        let row = index(y, height, part.y, part.height, pixels.height) * pixels.width as usize;
        data.extend(columns.iter().map(|column| pixels.data[row + column]));
    }
    Pixels {
        width,
        height,
        data,
    }
}

/// The part that is in the image, and the place of it when the whole part goes to `target`.
fn within(image: &Image, part: Part, target: Matrix) -> Option<(Rect, Matrix)> {
    let clip = |start: f64, length: f64, limit: u32| -> Option<(f64, f64, f64, f64)> {
        let (low, high) = (start.min(start + length), start.max(start + length));
        let (from, to) = (low.max(0.0), high.min(f64::from(limit)));
        if from >= to || length == 0.0 || !length.is_finite() {
            return None;
        }
        // The ends of what is left, in parts of the whole.
        let (a, b) = ((from - start) / length, (to - start) / length);
        Some((from, to - from, a, b - a))
    };
    let (x, width, left, across) = clip(part.x, part.width, image.width())?;
    let (y, height, top, down) = clip(part.y, part.height, image.height())?;
    let inner = Matrix::create_scale(across, down) * Matrix::create_translation(left, top);
    Some((Rect::new(x, y, width, height), inner * target))
}

impl Device<'_> {
    /// A color of a record: a number of the palette, or the color itself.
    pub(super) fn color(&self, value: u32) -> Color {
        const OF_PALETTE: u32 = 1;
        if value >> 24 == OF_PALETTE {
            return self
                .state
                .palette
                .get((value & 0xFFFF) as usize)
                .copied()
                .unwrap_or(BLACK);
        }
        color_ref(value)
    }

    /// The brush with a number.
    pub(super) fn brush(&self, number: u32) -> Option<Brush> {
        match self.object(number)? {
            Object::Brush(brush) => Some(brush),
            _ => None,
        }
    }

    /// A brush with a bitmap. One of two colors may take those of the text and its ground.
    pub(super) fn pattern_brush(&mut self, mut dib: Dib<'_>, is_mono: bool) -> Option<Brush> {
        if is_mono {
            dib.recolor(
                BLACK,
                Color {
                    a: 0,
                    r: 0,
                    g: 0,
                    b: 0,
                },
            );
        }
        let image = Rc::new(dib.decode(&mut self.out.pixels)?);
        Some(if is_mono {
            Brush::Mono(image)
        } else {
            Brush::Pattern(image)
        })
    }

    /// Gives a bitmap of a device with two colors those of the text and its ground.
    pub(super) fn color_mono(&self, dib: &mut Dib<'_>) {
        if dib.is_mono() {
            dib.recolor(self.state.text_color, self.state.back_color);
        }
    }

    /// Draws a part of a bitmap into a rectangle. The part is counted from the corner where the
    /// rows begin.
    pub(super) fn stretch_bits(
        &mut self,
        dib: &Dib<'_>,
        rop: u32,
        part: [f64; 4],
        at: Point,
        size: Point,
    ) -> Option<()> {
        let code = (rop >> 16) as u8;
        let target = self.target(at.x, at.y, size.x, size.y);
        let [x, y, width, height] = part;
        let y = if dib.is_top_down() {
            y
        } else {
            f64::from(dib.height()) - y - height
        };
        let image = Rc::new(dib.decode(&mut self.out.pixels)?);
        self.blit(
            &image,
            Part {
                x,
                y,
                width,
                height,
            },
            target,
            code,
            None,
        );
        Some(())
    }

    /// Draws a part of a bitmap in its size. Only `count` rows of it are there, from `first` on.
    pub(super) fn bits_to_device(
        &mut self,
        dib: Dib<'_>,
        at: Point,
        part: [f64; 4],
        first: u32,
        count: u32,
    ) -> Option<()> {
        let [x, y, width, height] = part;
        let dib = dib.with_rows(count);
        let first = f64::from(first);
        let y = if dib.is_top_down() {
            y - first
        } else {
            first + f64::from(dib.height()) - y - height
        };
        let image = Rc::new(dib.decode(&mut self.out.pixels)?);
        let matrix = self.matrix();
        let at = place(at, matrix);
        // The bitmap stays upright, whatever the direction of the axes.
        let target = Matrix::create_scale(
            width * f64::hypot(matrix.m11, matrix.m12),
            height * f64::hypot(matrix.m21, matrix.m22),
        ) * Matrix::create_translation(at.x, at.y);
        self.draw_image(
            &image,
            Part {
                x,
                y,
                width,
                height,
            },
            target,
            1.0,
        );
        Some(())
    }

    /// From the unit square to a rectangle in logical coordinates.
    pub(super) fn target(&self, x: f64, y: f64, width: f64, height: f64) -> Matrix {
        Matrix::create_scale(width, height) * Matrix::create_translation(x, y) * self.matrix()
    }

    /// Fills a rectangle by an operation without a source.
    pub(super) fn pattern_blit(&mut self, target: Matrix, code: u8) {
        let outline = Rc::new(Outline::rectangle(0.0, 0.0, 1.0, 1.0).transformed(target));
        let brush = self.state.brush.clone();
        let mut fill = |paint: Option<Paint>, mix: Mix| {
            if let Some(paint) = paint {
                self.fill_with(&outline, paint, mix);
            }
        };
        match code {
            rop3::NO_OPERATION => {}
            0x00 => fill(Some(Paint::Solid(BLACK)), Mix::Cover),
            0xFF => fill(Some(Paint::Solid(WHITE)), Mix::Cover),
            0x55 => fill(Some(Paint::Solid(WHITE)), Mix::Difference),
            _ => {
                let mix = match code {
                    0x5A | 0xA5 => Mix::Difference,
                    0xA0 | 0x0A => Mix::Multiply,
                    0xFA | 0xAF => Mix::Screen,
                    _ => Mix::Cover,
                };
                let is_inverse = matches!(code, 0x0F | 0xA5 | 0x0A | 0xAF);
                let brush = match brush {
                    Brush::Solid(color) if is_inverse => Brush::Solid(inverse(color)),
                    brush => brush,
                };
                // The raster operation of the lines and shapes is not for this.
                let before = std::mem::replace(&mut self.state.mix, super::COPY_PEN);
                let paint = self.brush_paint(&brush);
                self.state.mix = before;
                if let Some(paint) = paint {
                    self.fill_with(&outline, paint, mix);
                }
            }
        }
    }

    /// Draws a part of an image.
    pub(super) fn draw_image(
        &mut self,
        image: &Rc<Image>,
        part: Part,
        target: Matrix,
        opacity: f64,
    ) {
        if self.is_muted {
            return;
        }
        if let Some((source, target)) = within(image, part, target) {
            if opacity == 1.0 && self.join_band(image, source, target) {
                return;
            }
            let drawing = Drawing::Image {
                image: Rc::clone(image),
                source,
                target,
                opacity,
            };
            self.out.push(&self.state.clip, Mix::Cover, drawing);
        }
    }

    /// Adds a bitmap to the one above it. Large images are often cut into bands, and the edges between
    /// them would be seen.
    fn join_band(&mut self, image: &Image, source: Rect, target: Matrix) -> bool {
        let Some(Operation {
            clip,
            mix: Mix::Cover,
            drawing,
        }) = self.out.operations.last_mut()
        else {
            return false;
        };
        let Drawing::Image {
            image: above,
            source: part,
            target: place,
            opacity,
        } = drawing
        else {
            return false;
        };
        let (Some(Image::Pixels(above)), Image::Pixels(below)) = (Rc::get_mut(above), image) else {
            return false;
        };
        let is_level = |matrix: Matrix| matrix.m12 == 0.0 && matrix.m21 == 0.0 && matrix.m22 > 0.0;
        let is_near = |a: f64, b: f64| (a - b).abs() < 1e-3;
        let fits = Rc::ptr_eq(clip, &self.state.clip)
            && *opacity == 1.0
            && above.width == below.width
            && is_near(part.bottom(), f64::from(above.height))
            && source.y == 0.0
            && is_near(part.x, source.x)
            && is_near(part.width, source.width)
            && is_level(*place)
            && is_level(target)
            && is_near(place.m11, target.m11)
            && is_near(place.m31, target.m31)
            && is_near(place.m32 + place.m22, target.m32)
            // The bands may have been rounded to pixels of the device.
            && (target.m22 - source.height / part.height * place.m22).abs() < self.pixel;
        // The bitmap could go on below the part that is shown.
        if !fits || !is_near(source.height, f64::from(below.height)) {
            return false;
        }
        above.height += below.height;
        above.data.extend_from_slice(&below.data);
        part.height += source.height;
        place.m22 += target.m22;
        true
    }

    /// The color that stands for the brush in an operation with a source.
    fn brush_color(&self) -> Color {
        match &self.state.brush {
            Brush::Solid(color) | Brush::Hatched(_, color) => *color,
            Brush::Pattern(image) | Brush::Mono(image) => match &**image {
                Image::Pixels(pixels) => pixels.data.first().map_or(BLACK, |[r, g, b, _]| Color {
                    a: OPAQUE,
                    r: *r,
                    g: *g,
                    b: *b,
                }),
                Image::Encoded { .. } => BLACK,
            },
            Brush::Null => WHITE,
        }
    }

    /// Draws a part of an image by a raster operation. With a mask the operation is for the pixels
    /// where it is white, and another one for the others.
    pub(super) fn blit(
        &mut self,
        image: &Rc<Image>,
        part: Part,
        target: Matrix,
        code: u8,
        mask: Option<(&Pixels, Part, u8)>,
    ) {
        if self.is_muted {
            return;
        }
        let Image::Pixels(pixels) = &**image else {
            return self.draw_image(image, part, target, 1.0);
        };
        if mask.is_none() {
            match code {
                rop3::SOURCE_COPY => return self.draw_image(image, part, target, 1.0),
                rop3::NO_OPERATION => return,
                _ if !uses_source(code) => return self.pattern_blit(target, code),
                _ => {}
            }
        }
        let Some((source, target)) = within(image, part, target) else {
            return;
        };
        let last = self.last_blit.take().filter(|last| {
            last.index + 1 == self.out.operations.len()
                && Rc::ptr_eq(&last.clip, &self.state.clip)
                && is_near(last.target, target)
        });
        let (mut outcome, goes_on) = match last {
            Some(last) => (last.outcome, true),
            None => {
                let size = |length: f64| (length.round() as u32).max(1);
                let (width, height) = (size(source.width), size(source.height));
                // Three images of this size are made: two of the outcome, and the result.
                let count = u64::from(width) * u64::from(height) * 3;
                if count > self.out.pixels {
                    return;
                }
                self.out.pixels -= count;
                (Outcome::nothing(width, height), false)
            }
        };
        let count = u64::from(outcome.width) * u64::from(outcome.height);
        if count > self.out.pixels {
            return;
        }
        self.out.pixels -= count;
        let pattern = if uses_pattern(code) {
            self.brush_color()
        } else {
            BLACK
        };
        let source = cut(pixels, source, outcome.width, outcome.height);
        let mask = mask.map(|(mask, part, other)| {
            let part = Rect::new(part.x, part.y, part.width, part.height);
            (cut(mask, part, outcome.width, outcome.height), other)
        });
        outcome.then(
            code,
            pattern,
            &source,
            mask.as_ref().map(|(mask, other)| (mask, *other)),
        );
        let (data, mix) = outcome.image();
        let (width, height) = (outcome.width, outcome.height);
        let source = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
        let image = Rc::new(Image::Pixels(Pixels {
            width,
            height,
            data,
        }));
        if goes_on {
            self.out.operations.pop();
        }
        self.out.push(
            &self.state.clip,
            mix,
            Drawing::Image {
                image,
                source,
                target,
                opacity: 1.0,
            },
        );
        if let Some(index) = self.out.operations.len().checked_sub(1) {
            self.last_blit = Some(LastBlit {
                index,
                clip: Rc::clone(&self.state.clip),
                target,
                outcome,
            });
        }
    }
}
