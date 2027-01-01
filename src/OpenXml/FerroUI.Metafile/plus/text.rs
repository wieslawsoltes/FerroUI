//! Text of EMF+ records.

use super::objects::{matrix, point, rect, Format, Object, PlusFont};
use super::{is_clear, unit, Player};
use crate::bytes::Bytes;
use crate::font::FontMetrics;
use crate::operation::{Advance, Drawing, Mix, Output, Paint, Text};
use crate::outline::place;
use ferroui_geometry::{Matrix, Point};
use std::rc::Rc;

/// The most lines of a text.
const MOST_LINES: usize = 1000;

/// The axes of text in the picture: the size of a unit along each, and the matrix without them.
struct Axes {
    across: f64,
    down: f64,
    matrix: Matrix,
}

impl Axes {
    fn of(matrix: Matrix) -> Option<Self> {
        let (across, down) = (
            f64::hypot(matrix.m11, matrix.m12),
            f64::hypot(matrix.m21, matrix.m22),
        );
        if !(across > 0.0 && down > 0.0 && across.is_finite() && down.is_finite()) {
            return None;
        }
        let axes = Matrix::new(
            matrix.m11 / across,
            matrix.m12 / across,
            matrix.m21 / down,
            matrix.m22 / down,
            0.0,
            0.0,
        );
        Some(Self {
            across,
            down,
            matrix: axes,
        })
    }

    /// The matrix of text that begins at a point of the picture.
    fn at(&self, origin: Point) -> Matrix {
        self.matrix * Matrix::create_translation(origin.x, origin.y)
    }
}

impl Player {
    /// The height of the em square in the coordinates of the records.
    fn font_size(&self, font: &PlusFont) -> f64 {
        match font.unit {
            unit::WORLD => font.size.abs(),
            other => font.size.abs() * self.unit_size(other) / self.state.page.abs(),
        }
    }

    pub(super) fn draw_string(
        &self,
        flags: u32,
        mut bytes: Bytes<'_>,
        out: &mut Output,
        fonts: &dyn FontMetrics,
    ) -> Option<()> {
        const RIGHT_TO_LEFT: u32 = 1;
        const VERTICAL: u32 = 2;
        const NO_WRAP: u32 = 0x1000;
        let (brush, format, count) = (bytes.u32()?, bytes.u32()?, bytes.u32()?);
        let area = rect(&mut bytes)?;
        let units = bytes.utf16(count as usize)?;
        let object = self.object(flags & 0xFF)?;
        let Object::Font(font) = &*object else {
            return None;
        };
        let format = match self.object(format).as_deref() {
            Some(Object::Format(format)) => *format,
            _ => Format::default(),
        };
        let paint = self.paint(brush, flags, out)?;
        let mut matrix = self.matrix();
        let (mut width, mut height) = (area.width, area.height);
        if format.flags & VERTICAL != 0 {
            // The lines go down, from the right to the left.
            let turn = Matrix::new(0.0, 1.0, -1.0, 0.0, area.x + area.width, area.y);
            matrix = turn * matrix;
            (width, height) = (height, width);
        } else {
            matrix = Matrix::create_translation(area.x, area.y) * matrix;
        }
        let axes = Axes::of(matrix)?;
        let em = self.font_size(font);
        let sizes = fonts.size(&font.font);
        let units = shown(units, format.has_hotkeys);
        let room = width - (format.leading + format.trailing) * em;
        let wraps = format.flags & NO_WRAP == 0 && width > 0.0;
        let lines = lines(
            &units,
            |text| fonts.widths(&font.font, text),
            if wraps { Some(room / em) } else { None },
        );
        let line_height = (sizes.ascent + sizes.descent) * em;
        let all = line_height * lines.len() as f64;
        let share = |align: u32| [0.0, 0.5, 1.0].get(align as usize).copied().unwrap_or(0.0);
        let is_right_to_left = format.flags & RIGHT_TO_LEFT != 0;
        let across = if is_right_to_left {
            1.0 - share(format.align)
        } else {
            share(format.align)
        };
        let top = (height - all) * share(format.line_align);
        for (index, (line, line_width)) in lines.into_iter().enumerate() {
            let x = format.leading * em * (1.0 - across) - format.trailing * em * across
                + (width - line_width * em) * across;
            let baseline = top + line_height * index as f64 + sizes.ascent * em;
            self.push_text(
                font,
                line.to_vec(),
                &axes,
                place(Point::new(x, baseline), matrix),
                paint.clone(),
                out,
                |text| {
                    text.size = em * axes.down;
                    text.right_to_left = is_right_to_left;
                },
            );
        }
        Some(())
    }

    pub(super) fn draw_driver_string(
        &self,
        flags: u32,
        mut bytes: Bytes<'_>,
        out: &mut Output,
        fonts: &dyn FontMetrics,
    ) -> Option<()> {
        const IS_TEXT: u32 = 1;
        let (brush, options) = (bytes.u32()?, bytes.u32()?);
        let has_matrix = bytes.u32()? != 0;
        let count = bytes.u32()?;
        let units = bytes.utf16(bytes.count(count, 2)?)?;
        let object = self.object(flags & 0xFF)?;
        let Object::Font(font) = &*object else {
            return None;
        };
        let paint = self.paint(brush, flags, out)?;
        // The glyphs may have fewer places when they follow one another.
        let places = bytes.count(count, 8).unwrap_or(1);
        let mut points: Vec<_> = (0..places)
            .map(|_| point(&mut bytes))
            .collect::<Option<_>>()?;
        let own = if has_matrix { matrix(&mut bytes) } else { None }.unwrap_or(Matrix::IDENTITY);
        let mut matrix = self.matrix();
        if own != Matrix::IDENTITY {
            // The matrix is for the glyphs, and not for their places.
            if let Some(back) = own.try_invert() {
                points
                    .iter_mut()
                    .for_each(|point| *point = place(*point, back));
                matrix = own * matrix;
            }
        }
        let first = *points.first()?;
        let axes = Axes::of(matrix)?;
        let advance = if points.len() == units.len() && points.len() > 1 {
            let along = |point: &Point| {
                Point::new(
                    (point.x - first.x) * axes.across,
                    (point.y - first.y) * axes.down,
                )
            };
            let points: Vec<_> = points.iter().map(along).collect();
            if points.iter().all(|point| point.y.abs() < 1e-3)
                && points.is_sorted_by(|a, b| a.x <= b.x)
            {
                // The last one has the width of its glyph.
                let last = fonts
                    .widths(&font.font, &units[units.len() - 1..])
                    .first()
                    .copied()
                    .unwrap_or(0.5);
                let last = last * self.font_size(font) * axes.across;
                let ends = points
                    .iter()
                    .skip(1)
                    .map(|point| point.x)
                    .chain([points[points.len() - 1].x + last]);
                Advance::Widths(
                    points
                        .iter()
                        .zip(ends)
                        .map(|(from, end)| end - from.x)
                        .collect(),
                )
            } else {
                Advance::Points(points)
            }
        } else {
            Advance::Natural
        };
        self.push_text(
            font,
            units,
            &axes,
            place(first, matrix),
            paint,
            out,
            |text| {
                text.is_glyphs = options & IS_TEXT == 0;
                text.advance = advance;
            },
        );
        Some(())
    }

    #[allow(clippy::too_many_arguments)] // The parts of one text.
    fn push_text(
        &self,
        font: &PlusFont,
        units: Vec<u16>,
        axes: &Axes,
        origin: Point,
        paint: Paint,
        out: &mut Output,
        change: impl FnOnce(&mut Text),
    ) {
        if units.is_empty() || matches!(paint, Paint::Solid(color) if is_clear(color)) {
            return;
        }
        let mut text = Text {
            units,
            is_glyphs: false,
            font: Rc::clone(&font.font),
            size: self.font_size(font) * axes.down,
            stretch: (axes.across / axes.down).clamp(0.01, 100.0),
            advance: Advance::Natural,
            underline: font.underline,
            strike_out: font.strike_out,
            right_to_left: false,
            matrix: axes.at(origin),
        };
        change(&mut text);
        if (1e-3..1e5).contains(&text.size) {
            out.push(&self.state.clip, Mix::Cover, Drawing::Text { text, paint });
        }
    }
}

/// The characters that are shown, without those that only mark the next one.
fn shown(units: Vec<u16>, has_hotkeys: bool) -> Vec<u16> {
    const MARK: u16 = b'&' as u16;
    if !has_hotkeys {
        return units;
    }
    let mut shown = Vec::with_capacity(units.len());
    let mut is_marked = false;
    for unit in units {
        if unit == MARK && !is_marked {
            is_marked = true;
        } else {
            shown.push(unit);
            is_marked = false;
        }
    }
    shown
}

/// The lines of a text with their widths in em. Lines break at spaces when there is no more room.
fn lines(
    units: &[u16],
    widths: impl Fn(&[u16]) -> Vec<f64>,
    room: Option<f64>,
) -> Vec<(&[u16], f64)> {
    const SPACE: u16 = b' ' as u16;
    const RETURN: u16 = b'\r' as u16;
    let mut lines = Vec::new();
    for paragraph in units.split(|unit| *unit == u16::from(b'\n')) {
        let paragraph = paragraph.strip_suffix(&[RETURN]).unwrap_or(paragraph);
        let widths = widths(paragraph);
        let mut start = 0;
        while lines.len() < MOST_LINES {
            let (mut width, mut end, mut word) = (0.0, start, None);
            while end < paragraph.len() {
                let next = width + widths.get(end).copied().unwrap_or(0.0);
                let is_space = paragraph[end] == SPACE;
                if room.is_some_and(|room| next > room + 1e-6) && !is_space && end > start {
                    break;
                }
                if is_space {
                    word = Some((end, width));
                }
                width = next;
                end += 1;
            }
            if end == paragraph.len() {
                lines.push((&paragraph[start..], width));
                break;
            }
            // Back to the last space, or through the middle of a long word.
            let (last, width, next) = match word {
                Some((space, width)) if space > start => (space, width, space + 1),
                _ => (end, width, end),
            };
            lines.push((&paragraph[start..last], width));
            start = next;
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_break_at_spaces() {
        let text: Vec<u16> = "one two three\nfour".encode_utf16().collect();
        let widths = |text: &[u16]| vec![1.0; text.len()];
        let all = lines(&text, widths, Some(8.0));
        let texts: Vec<_> = all
            .iter()
            .map(|(line, _)| String::from_utf16_lossy(line))
            .collect();
        assert_eq!(texts, ["one two", "three", "four"]);
        assert_eq!(all[0].1, 7.0);
        assert_eq!(lines(&text, widths, None).len(), 2);
        assert_eq!(lines(&text, widths, Some(2.0)).len(), 9);
    }
}
