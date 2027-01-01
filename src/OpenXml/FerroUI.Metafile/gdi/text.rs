//! Text of a device context: its place, its ground and its letters.

use super::Device;
use crate::font::Font;
use crate::operation::{Advance, Drawing, Mix, Paint, Text};
use crate::outline::{place, Outline};
use crate::region::Combine;
use ferroui_geometry::{Matrix, Point};
use std::rc::Rc;

/// The options of the text records.
pub(super) mod option {
    pub const OPAQUE: u32 = 0x2;
    pub const CLIPPED: u32 = 0x4;
    pub const GLYPH_INDEX: u32 = 0x10;
    pub const RIGHT_TO_LEFT: u32 = 0x80;
    pub const NO_RECT: u32 = 0x100;
    pub const SMALL_CHARS: u32 = 0x200;
    /// There is a distance down for each character beside the one to the right.
    pub const WITH_Y: u32 = 0x2000;
}

mod align {
    pub const UPDATE_POSITION: u32 = 1;
    pub const RIGHT: u32 = 2;
    pub const CENTER: u32 = 6;
    pub const BOTTOM: u32 = 8;
    pub const BASELINE: u32 = 24;
    pub const RIGHT_TO_LEFT: u32 = 0x100;
}

/// The height of text whose font says none, in 1/96 inch.
const DEFAULT_HEIGHT: f64 = 16.0;

/// The text of a record.
#[derive(Debug, Default)]
pub(super) struct TextRecord {
    pub at: Point,
    pub units: Vec<u16>,
    pub options: u32,
    /// Left, top, right and bottom.
    pub rect: [f64; 4],
    /// The distances from each character to the next one, in logical units.
    pub advances: Option<Vec<Point>>,
    /// The text goes along the axes of the device, whatever those of the page are.
    pub is_upright: bool,
}

/// The distances of characters as those of the units they were decoded to, by the place that each
/// unit comes from.
pub(super) fn for_units(advances: Vec<Point>, starts: Option<&[usize]>) -> Vec<Point> {
    let Some(starts) = starts else {
        return advances;
    };
    let sum = |index: usize| {
        let end = starts.get(index + 1).copied().unwrap_or(advances.len());
        let parts = advances.get(starts[index]..end).unwrap_or_default();
        parts
            .iter()
            .fold(Point::default(), |sum, advance| sum + *advance)
    };
    (0..starts.len()).map(sum).collect()
}

fn length(x: f64, y: f64) -> f64 {
    f64::hypot(x, y)
}

impl Device<'_> {
    pub(super) fn text(&mut self, record: TextRecord) {
        let has_rect = record.options & (option::OPAQUE | option::CLIPPED) != 0;
        if has_rect && record.options & option::OPAQUE != 0 {
            let [left, top, right, bottom] = record.rect;
            if left != right && top != bottom {
                let outline = Rc::new(
                    Outline::rectangle(left, top, right, bottom).transformed(self.matrix()),
                );
                self.fill_with(&outline, Paint::Solid(self.state.back_color), Mix::Cover);
            }
        }
        if record.units.is_empty() {
            return;
        }
        let clip = Rc::clone(&self.state.clip);
        if has_rect && record.options & option::CLIPPED != 0 {
            let [left, top, right, bottom] = record.rect;
            // Some programs clip by an empty rectangle and mean none.
            if left != right && top != bottom {
                self.clip_to_rect(Combine::Intersect, left, top, right, bottom);
            }
        }
        self.place_text(record);
        self.state.clip = clip;
    }

    fn place_text(&mut self, record: TextRecord) {
        let log_font = Rc::clone(&self.state.font);
        let matrix = self.matrix();
        // The axes of the text in the picture, for one logical unit. The direction of the axes of
        // the page does not matter: letters never stand on their heads for it.
        let page = self.state.page();
        let (page_x, page_y) = (
            (page.m11 * self.to_picture.m11).abs(),
            (page.m22 * self.to_picture.m22).abs(),
        );
        let world = self.state.world;
        let is_turned = world.m12 != 0.0 || world.m21 != 0.0;
        let (right, down) = if record.is_upright && !is_turned {
            (
                Point::new(world.m11.abs() * page_x, 0.0),
                Point::new(0.0, world.m22.abs() * page_y),
            )
        } else {
            (
                Point::new(world.m11 * page_x, world.m12 * page_y),
                Point::new(world.m21 * page_x, world.m22 * page_y),
            )
        };
        let (unit_x, unit_y) = (length(right.x, right.y), length(down.x, down.y));
        if !(unit_x > 0.0 && unit_y > 0.0) {
            return;
        }
        let sizes = self.fonts.size(&log_font.font);
        let line = (sizes.ascent + sizes.descent).max(0.1);
        let size = match log_font.height {
            0.0 => DEFAULT_HEIGHT / line,
            height if height > 0.0 => height * unit_y / line,
            height => -height * unit_y,
        };
        if !(1e-3..1e5).contains(&size) {
            return;
        }
        // Text that goes along the device has letters of their own width, whatever the page does
        // to its x axis.
        let is_free = record.is_upright && !is_turned;
        let mut stretch = if is_free { 1.0 } else { unit_x / unit_y };
        if log_font.width != 0.0 && sizes.average > 0.0 {
            stretch = log_font.width.abs() * unit_x / (sizes.average * size);
        }
        let stretch = stretch.clamp(0.01, 100.0);
        // From the text, in lengths of the picture along its axes, to the picture.
        let angle = -(log_font.escapement / 10.0).to_radians();
        let axes = Matrix::new(
            right.x / unit_x,
            right.y / unit_x,
            down.x / unit_y,
            down.y / unit_y,
            0.0,
            0.0,
        );
        let turn = if angle == 0.0 {
            axes
        } else {
            Matrix::create_rotation(angle) * axes
        };

        let is_glyphs = record.options & option::GLYPH_INDEX != 0;
        let count = record.units.len();
        let mut widths: Vec<f64> = match &record.advances {
            Some(advances) => advances.iter().map(|advance| advance.x * unit_x).collect(),
            None if is_glyphs => vec![size * stretch * 0.5; count],
            None => {
                let widths = self.fonts.widths(&log_font.font, &record.units);
                widths.iter().map(|width| width * size * stretch).collect()
            }
        };
        widths.resize(count, 0.0);
        let mut has_widths = record.advances.is_some();
        if record.advances.is_none()
            && (self.state.char_extra != 0.0 || self.state.space_extra != 0.0)
        {
            for (width, unit) in widths.iter_mut().zip(&record.units) {
                let space = if *unit == 0x20 {
                    self.state.space_extra
                } else {
                    0.0
                };
                *width += (self.state.char_extra + space) * unit_x;
            }
            has_widths = true;
        }
        let width: f64 = widths.iter().sum();
        let align = self.state.text_align;
        let updates = align & align::UPDATE_POSITION != 0;
        let reference = if updates {
            self.state.position
        } else {
            record.at
        };
        let start = match align & align::CENTER {
            align::CENTER => -width / 2.0,
            align::RIGHT => -width,
            _ => 0.0,
        };
        let baseline = match align & align::BASELINE {
            align::BASELINE => 0.0,
            align::BOTTOM => -sizes.descent * size,
            _ => sizes.ascent * size,
        };
        let origin = place(reference, matrix);
        let to_picture = Matrix::create_translation(start, baseline)
            * turn
            * Matrix::create_translation(origin.x, origin.y);
        if updates {
            let step = match align & align::CENTER {
                align::CENTER => 0.0,
                align::RIGHT => -width,
                _ => width,
            };
            self.state.position = self.advanced(reference, step, unit_x, angle);
        }

        let has_rect = record.options & option::OPAQUE != 0 && record.rect[0] != record.rect[2];
        if self.state.is_opaque && !has_rect && !self.is_recording_path {
            let (top, bottom) = (-sizes.ascent * size, sizes.descent * size);
            let ground = Outline::rectangle(0.0, top, width, bottom).transformed(to_picture);
            self.fill_with(
                &Rc::new(ground),
                Paint::Solid(self.state.back_color),
                Mix::Cover,
            );
        }
        let advance = match &record.advances {
            _ if !has_widths => Advance::Natural,
            Some(advances) if advances.iter().any(|advance| advance.y != 0.0) => {
                let mut at = Point::default();
                let mut points = Vec::with_capacity(count);
                for index in 0..count {
                    points.push(at);
                    if let Some(advance) = advances.get(index) {
                        at += Point::new(advance.x * unit_x, advance.y * unit_y);
                    }
                }
                Advance::Points(points)
            }
            _ => Advance::Widths(widths),
        };
        let text = Text {
            units: record.units,
            is_glyphs,
            font: Rc::clone(&log_font.font) as Rc<Font>,
            size,
            stretch,
            advance,
            underline: log_font.underline,
            strike_out: log_font.strike_out,
            right_to_left: record.options & option::RIGHT_TO_LEFT != 0
                || align & align::RIGHT_TO_LEFT != 0,
            matrix: to_picture,
        };
        if self.is_recording_path {
            if let Some(path) = &mut self.path {
                path.texts.push(text);
            }
            return;
        }
        let paint = Paint::Solid(self.state.text_color);
        self.draw_text(text, paint);
    }

    /// The position behind a text of some width in the picture.
    fn advanced(&self, from: Point, width: f64, unit_x: f64, angle: f64) -> Point {
        let width = width / unit_x;
        let (sin, cos) = angle.sin_cos();
        let page = self.state.page();
        Point::new(
            from.x + width * cos * page.m11.signum(),
            from.y + width * sin * page.m22.signum(),
        )
    }

    pub(super) fn draw_text(&mut self, text: Text, paint: Paint) {
        if !self.is_muted {
            self.out
                .push(&self.state.clip, Mix::Cover, Drawing::Text { text, paint });
        }
    }
}
