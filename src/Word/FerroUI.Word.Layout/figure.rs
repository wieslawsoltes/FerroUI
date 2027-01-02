//! What `EQ` fields draw: text over, under and around other text.

use crate::context::{Context, Look};
use crate::objects::{piece, Piece, SmallText, MIDDLE};
use crate::units::points;
use ferroui_document_text::InlineObject;
use ferroui_geometry::Matrix;
use ferroui_word_model::edit::Enclosure;
use ferroui_word_model::eq::{Figure, FigureAlign, FigureText, Operator};
use ferroui_word_model::resolve::ParagraphFormat;
use ferroui_word_model::{FormCheck, RunProps};
use std::rc::Rc;
use std::sync::Arc;

/// A line that is drawn. Curved ones are pairs of a control point and an end.
pub(crate) struct Stroke {
    pub points: Vec<(f64, f64)>,
    pub width: f64,
    pub is_curved: bool,
}

/// What a part draws around its place on the baseline.
#[derive(Default)]
struct Laid {
    width: f64,
    ascent: f64,
    descent: f64,
    pieces: Vec<(Piece, Matrix)>,
    strokes: Vec<Stroke>,
}

impl Laid {
    /// Puts something at a place, without room for it.
    fn draw(&mut self, other: Laid, (x, y): (f64, f64)) {
        let by = Matrix::create_translation(x, y);
        let pieces = other.pieces.into_iter();
        self.pieces
            .extend(pieces.map(|(piece, place)| (piece, place * by)));
        for mut stroke in other.strokes {
            stroke
                .points
                .iter_mut()
                .for_each(|at| *at = (at.0 + x, at.1 + y));
            self.strokes.push(stroke);
        }
    }

    /// Puts something at a place, and makes the line high enough for it.
    fn put(&mut self, other: Laid, (x, y): (f64, f64)) {
        self.ascent = self.ascent.max(other.ascent - y);
        self.descent = self.descent.max(other.descent + y);
        self.draw(other, (x, y));
    }

    /// Puts something behind what is there.
    fn add(&mut self, other: Laid) {
        let (at, width) = (self.width, other.width);
        self.put(other, (at, 0.0));
        self.width += width;
    }

    fn line(&mut self, points: &[(f64, f64)], width: f64) {
        self.strokes.push(Stroke {
            points: points.to_vec(),
            width,
            is_curved: false,
        });
    }

    fn height(&self) -> f64 {
        self.ascent + self.descent
    }
}

struct Drawer<'a> {
    context: &'a Context,
    format: &'a Arc<ParagraphFormat>,
    /// The look of parts that have no text of their own.
    props: Arc<RunProps>,
    /// The size of letters.
    size: f64,
    /// The height of a line of text, and how far its middle is above the baseline.
    line: f64,
    middle: f64,
}

/// How far the bar of a fraction is above the baseline, for a font size of 1.
const AXIS: f64 = 0.27;

/// Lays the parts of a field out as one character of the line.
pub(crate) fn lay_out(
    context: &Context,
    parts: &[Figure],
    look: &Rc<Look>,
    format: &Arc<ParagraphFormat>,
) -> Option<(SmallText, InlineObject)> {
    let props = look.props.clone();
    let text = piece(context, &[("x".into(), props.clone())], format)?;
    let (above, below) = (f64::from(text.line.ascent), f64::from(text.line.descent));
    let drawer = Drawer {
        context,
        format,
        props,
        size: look.size,
        line: above + below,
        middle: (above - below) / 2.0,
    };
    let laid = drawer.parts(parts);
    let size = InlineObject {
        width: laid.width.max(0.0),
        ascent: laid.ascent,
        descent: laid.descent,
    };
    let small = SmallText {
        pieces: laid.pieces,
        strokes: laid.strokes,
        is_level: false,
    };
    Some((small, size))
}

/// The check box of a form, with a cross when it is ticked.
pub(crate) fn check_box(check: &FormCheck, look: &Look) -> (SmallText, InlineObject) {
    let size = check.size.map_or(look.size, |half_points| {
        points(f64::from(half_points) / 2.0)
    });
    let (side, line, room) = (size * 0.8, (size / 18.0).max(0.7), size * 0.06);
    let (left, right) = (room + line / 2.0, room + side - line / 2.0);
    let (top, bottom) = (-side * 0.9 + line / 2.0, side * 0.1 - line / 2.0);
    let corners = [(left, top), (right, top), (right, bottom), (left, bottom)];
    let mut laid = Laid::default();
    laid.line(
        &[corners[0], corners[1], corners[2], corners[3], corners[0]],
        line,
    );
    if check.is_checked() {
        laid.line(&[corners[0], corners[2]], line);
        laid.line(&[corners[1], corners[3]], line);
    }
    let size = InlineObject {
        width: side + 2.0 * room,
        ascent: side * 0.9,
        descent: side * 0.1,
    };
    let small = SmallText {
        pieces: laid.pieces,
        strokes: laid.strokes,
        is_level: false,
    };
    (small, size)
}

impl Drawer<'_> {
    /// The width of thin lines.
    fn thin(&self) -> f64 {
        (self.size / 20.0).max(0.7)
    }

    fn text(&self, text: &FigureText) -> Laid {
        let Some(piece) = piece(self.context, text, self.format) else {
            return Laid::default();
        };
        let length = text.iter().map(|(text, _)| text.encode_utf16().count());
        Laid {
            // With the spaces at the end.
            width: piece.shape.advance(0, length.sum()),
            ascent: f64::from(piece.line.ascent),
            descent: f64::from(piece.line.descent),
            pieces: vec![(piece, Matrix::IDENTITY)],
            strokes: Vec::new(),
        }
    }

    fn sign(&self, sign: char, scale: f64) -> Laid {
        let mut props = RunProps::clone(&self.props);
        let sized = |size: Option<i32>| (f64::from(size.unwrap_or(20)) * scale).round() as i32;
        props.size = Some(sized(props.size));
        props.italic = Some(false);
        self.text(&vec![(sign.to_string().into(), Arc::new(props))])
    }

    fn parts(&self, parts: &[Figure]) -> Laid {
        let mut line = Laid::default();
        for part in parts {
            match part {
                Figure::Move { by, is_underlined } => {
                    let (from, to) = (line.width, line.width + points(f64::from(*by)));
                    if *is_underlined {
                        let y = self.size * 0.12;
                        line.line(&[(from, y), (to, y)], self.thin());
                    }
                    line.width = to;
                }
                part => line.add(self.part(part)),
            }
        }
        line
    }

    fn part(&self, part: &Figure) -> Laid {
        match part {
            Figure::Text(text) => self.text(text),
            Figure::Move { .. } => Laid::default(),
            Figure::Array {
                align,
                columns,
                row_gap,
                column_gap,
                cells,
            } => self.array(
                *align,
                *columns,
                (points(f64::from(*column_gap)), points(f64::from(*row_gap))),
                cells,
            ),
            Figure::Bracket {
                left,
                right,
                content,
            } => self.bracket(*left, *right, self.parts(content)),
            Figure::Fraction(above, below) => self.fraction(above, below),
            Figure::Sum {
                operator,
                lower,
                upper,
                content,
            } => self.sum(operator, lower, upper, content),
            Figure::Over(align, parts) => self.over(*align, parts),
            Figure::Root(degree, content) => self.root(degree, content),
            Figure::Shifted(parts) => {
                let mut all = Laid::default();
                for (shift, part) in parts {
                    let part = self.parts(part);
                    all.width = all.width.max(part.width);
                    all.put(part, (0.0, -points(f64::from(shift.up))));
                    all.ascent += points(f64::from(shift.above));
                    all.descent += points(f64::from(shift.below));
                }
                all
            }
            Figure::Box(sides, content) => self.boxed(*sides, self.parts(content)),
        }
    }

    fn array(
        &self,
        align: FigureAlign,
        columns: usize,
        (gap, row_gap): (f64, f64),
        cells: &[Vec<Figure>],
    ) -> Laid {
        let mut rows: Vec<Vec<Laid>> = Vec::new();
        for row in cells.chunks(columns) {
            rows.push(row.iter().map(|cell| self.parts(cell)).collect());
        }
        let width_of = |column: usize| {
            let cells = rows.iter().filter_map(|row| row.get(column));
            cells.fold(0.0_f64, |width, cell| width.max(cell.width))
        };
        let widths: Vec<f64> = (0..columns.min(cells.len())).map(width_of).collect();
        let heights: Vec<(f64, f64)> = rows
            .iter()
            .map(|row| {
                let highest = |part: fn(&Laid) -> f64| row.iter().map(part).fold(0.0, f64::max);
                (highest(|cell| cell.ascent), highest(|cell| cell.descent))
            })
            .collect();
        let gaps = row_gap * rows.len().saturating_sub(1) as f64;
        let height: f64 = heights.iter().map(|(up, down)| up + down).sum::<f64>() + gaps;
        let mut all = Laid {
            width: widths.iter().sum::<f64>() + gap * widths.len().saturating_sub(1) as f64,
            ..Laid::default()
        };
        let mut top = -self.middle - height / 2.0;
        for ((index, row), (up, down)) in rows.into_iter().enumerate().zip(heights) {
            let mut x = 0.0;
            for (column, mut cell) in row.into_iter().enumerate() {
                let free = widths[column] - cell.width;
                if align == FigureAlign::Spread && free > 0.1 {
                    cell = self.spread(&cells[index * columns + column], free);
                }
                let left = match align {
                    FigureAlign::Left | FigureAlign::Spread => 0.0,
                    FigureAlign::Center => free / 2.0,
                    FigureAlign::Right => free,
                };
                all.put(cell, (x + left, top + up));
                x += widths[column] + gap;
            }
            top += up + down + row_gap;
        }
        all
    }

    /// Parts with more room between their letters. A letter alone is in the middle.
    fn spread(&self, parts: &[Figure], free: f64) -> Laid {
        let count = letters(parts);
        if count < 2 {
            let mut all = Laid::default();
            let content = self.parts(parts);
            all.width = content.width + free;
            all.put(content, (free / 2.0, 0.0));
            return all;
        }
        let twips = (free / (count - 1) as f64 * 15.0).round() as i32;
        self.parts(&spaced(parts, twips))
    }

    fn over(&self, align: FigureAlign, parts: &[Vec<Figure>]) -> Laid {
        let can_enclose = parts.len() > 1;
        let part = |part: &Vec<Figure>| match can_enclose {
            true => self.enclosure(part).unwrap_or_else(|| self.parts(part)),
            false => self.parts(part),
        };
        let laid: Vec<Laid> = parts.iter().map(part).collect();
        let width = laid
            .iter()
            .fold(0.0_f64, |width, part| width.max(part.width));
        let mut all = Laid {
            width,
            ..Laid::default()
        };
        for (mut part, figures) in laid.into_iter().zip(parts) {
            let free = width - part.width;
            let left = match align {
                FigureAlign::Left => 0.0,
                FigureAlign::Center => free / 2.0,
                FigureAlign::Right => free,
                FigureAlign::Spread => {
                    if free > 0.1 {
                        part = self.spread(figures, free);
                    }
                    0.0
                }
            };
            all.put(part, (left, 0.0));
        }
        all
    }

    /// A sign that is drawn around others. It is as large as its font says: in many fonts the
    /// character itself is too small to go around something.
    fn enclosure(&self, parts: &[Figure]) -> Option<Laid> {
        let [Figure::Text(text)] = parts else {
            return None;
        };
        let (sign, props) = text.first().filter(|_| text.len() == 1)?;
        let mut letters = sign.chars();
        let sign = Enclosure::of(letters.next().filter(|_| letters.next().is_none())?)?;
        let look = self.context.look(props, self.format);
        let size = look.size;
        let y = -f64::from(look.style.style().rise) - size * MIDDLE;
        let (pen, x, half) = ((size / 24.0).max(0.7), size / 2.0, size * 0.45);
        let mut all = Laid {
            width: size,
            ascent: half + pen - y,
            descent: half + pen + y,
            ..Laid::default()
        };
        let at = |right: f64, down: f64| (x + right * half, y + down * half);
        let corners: &[(f64, f64)] = match sign {
            Enclosure::Circle => {
                // Eight pieces, each with its control point where its tangents meet.
                let corner = |index: u32, radius: f64| {
                    let (sin, cos) = (f64::from(index) * std::f64::consts::PI / 8.0).sin_cos();
                    at(cos * radius, sin * radius)
                };
                let outer = 1.0 / (std::f64::consts::PI / 8.0).cos();
                let mut points = vec![corner(0, 1.0)];
                for index in (1..=16).step_by(2) {
                    points.extend([corner(index, outer), corner(index + 1, 1.0)]);
                }
                all.strokes.push(Stroke {
                    points,
                    width: pen,
                    is_curved: true,
                });
                return Some(all);
            }
            Enclosure::Square => &[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)],
            Enclosure::Diamond => &[(0.0, -1.15), (1.1, 0.0), (0.0, 1.15), (-1.1, 0.0)],
            Enclosure::Triangle => &[(0.0, -1.2), (1.1, 0.85), (-1.1, 0.85)],
        };
        // The line goes on over the first corner, so that this one is as sharp as the others.
        let around = corners.iter().chain(&corners[..2]);
        let points: Vec<(f64, f64)> = around.map(|corner| at(corner.0, corner.1)).collect();
        all.line(&points, pen);
        Some(all)
    }

    fn fraction(&self, above: &[Figure], below: &[Figure]) -> Laid {
        let (above, below) = (self.parts(above), self.parts(below));
        let (bar, gap) = (self.thin(), self.size * 0.05);
        let side = self.size * 0.06;
        let inner = above.width.max(below.width);
        let axis = -self.size * AXIS;
        let mut all = Laid {
            width: inner + 2.0 * side,
            ..Laid::default()
        };
        all.line(&[(side / 2.0, axis), (inner + 1.5 * side, axis)], bar);
        let middle = |part: &Laid| side + (inner - part.width) / 2.0;
        let up = (middle(&above), axis - bar / 2.0 - gap - above.descent);
        let down = (middle(&below), axis + bar / 2.0 + gap + below.ascent);
        all.put(above, up);
        all.put(below, down);
        all
    }

    fn root(&self, degree: &[Figure], content: &[Figure]) -> Laid {
        let content = self.parts(content);
        let pen = self.thin();
        let (top, bottom) = (-content.ascent - 2.0 * pen, content.descent * 0.6);
        let height = bottom - top;
        let sign = self.size * 0.4 + height * 0.06;
        let mut all = Laid::default();
        let mut left = 0.0;
        if !degree.is_empty() {
            let degree = self.parts(degree);
            let (width, scale) = (degree.width, 0.65);
            let mut small = Laid::default();
            let down = degree.descent * scale;
            for (piece, place) in degree.pieces {
                let place = place * Matrix::create_scale(scale, scale);
                small.pieces.push((piece, place));
            }
            for mut stroke in degree.strokes {
                let points = stroke.points.iter_mut();
                points.for_each(|at| *at = (at.0 * scale, at.1 * scale));
                stroke.width *= scale;
                small.strokes.push(stroke);
            }
            small.ascent = degree.ascent * scale;
            left = (width * scale - sign * 0.45).max(0.0);
            let x = (sign * 0.45 - width * scale).max(0.0);
            all.put(small, (x, bottom - height * 0.45 - down));
        }
        let at = |x: f64, y: f64| (left + sign * x, bottom - height * y);
        // The foot of the sign is heavier on its way down.
        all.line(&[at(0.0, 0.36), at(0.2, 0.42)], pen);
        all.line(&[at(0.2, 0.42), at(0.5, 0.0)], pen * 2.0);
        let end = left + sign + content.width + self.size * 0.05;
        let rise = [at(0.5, 0.0), (left + sign * 0.92, top), (end, top)];
        all.line(&rise, pen);
        all.ascent = all.ascent.max(-top + pen);
        all.width = end;
        all.put(content, (left + sign, 0.0));
        all
    }

    fn boxed(&self, sides: [bool; 4], content: Laid) -> Laid {
        let pen = self.thin();
        let side = self.size * 0.12;
        let (right, top) = (content.width + 2.0 * side, -content.ascent - pen);
        let bottom = content.descent + pen;
        let mut all = Laid {
            width: right,
            ascent: pen / 2.0 - top,
            descent: bottom + pen / 2.0,
            ..Laid::default()
        };
        let corners = [(0.0, bottom), (0.0, top), (right, top), (right, bottom)];
        match sides {
            [true, true, true, true] => {
                all.line(&[corners[0], corners[1], corners[2], corners[3]], pen);
                all.line(&[corners[3], corners[0]], pen);
            }
            sides => {
                for (index, _) in sides.iter().enumerate().filter(|(_, side)| **side) {
                    all.line(&[corners[index], corners[(index + 1) % 4]], pen);
                }
            }
        }
        all.put(content, (side, 0.0));
        all
    }

    fn bracket(&self, left: Option<char>, right: Option<char>, content: Laid) -> Laid {
        let (height, up, down) = (content.height(), content.ascent, content.descent);
        // Beside text on one line the signs of the font are right.
        let is_line = height < self.line * 1.25;
        let sign = |sign: Option<char>| match sign {
            None => Laid::default(),
            Some(sign) if is_line => self.sign(sign, 1.0),
            Some(sign) => self.tall(sign, up, down),
        };
        let mut all = sign(left);
        all.add(content);
        all.add(sign(right));
        all
    }

    /// A sign that is as high as something.
    fn tall(&self, sign: char, up: f64, down: f64) -> Laid {
        let (top, bottom) = (-up, down);
        let (height, middle) = (up + down, (down - up) / 2.0);
        let wide = (self.size * 0.2 + height * 0.05).min(self.size * 0.6);
        let pen = self.thin() * 1.3;
        let side = self.size * 0.08;
        let is_closing = matches!(sign, ')' | ']' | '}' | '>' | '\u{232A}' | '\u{27E9}');
        // The signs are drawn as the ones on the left.
        let curl = (height * 0.12).min(self.size * 0.35);
        let half = wide / 2.0;
        let straight = |from: f64, to: f64| [(half, (from + to) / 2.0), (half, to)];
        let (points, is_curved): (Vec<(f64, f64)>, bool) = match sign {
            '(' | ')' => {
                let quarter = height * 0.27;
                let points = [
                    (wide, top),
                    (0.0, top + quarter),
                    (0.0, middle),
                    (0.0, bottom - quarter),
                    (wide, bottom),
                ];
                (points.into(), true)
            }
            '{' | '}' => {
                let mut points = vec![(wide, top), (half, top), (half, top + curl)];
                points.extend(straight(top + curl, middle - curl));
                points.extend([
                    (half, middle),
                    (0.0, middle),
                    (half, middle),
                    (half, middle + curl),
                ]);
                points.extend(straight(middle + curl, bottom - curl));
                points.extend([(half, bottom), (wide, bottom)]);
                (points, true)
            }
            '[' | ']' => {
                let points = [(wide, top), (0.0, top), (0.0, bottom), (wide, bottom)];
                (points.into(), false)
            }
            '<' | '>' | '\u{2329}' | '\u{232A}' | '\u{27E8}' | '\u{27E9}' => {
                let points = [(wide, top), (0.0, middle), (wide, bottom)];
                (points.into(), false)
            }
            '|' => (vec![(half, top), (half, bottom)], false),
            _ => {
                // Another sign is made higher.
                let glyph = self.sign(sign, 1.0);
                let scale = height / glyph.height().max(1.0);
                let mut all = Laid {
                    width: glyph.width,
                    ascent: up,
                    descent: down,
                    ..Laid::default()
                };
                let place = Matrix::create_scale(1.0, scale)
                    * Matrix::create_translation(0.0, glyph.ascent * scale - up);
                let pieces = glyph.pieces.into_iter();
                all.pieces
                    .extend(pieces.map(|(piece, own)| (piece, own * place)));
                return all;
            }
        };
        let place = |(x, y): (f64, f64)| match is_closing {
            true => (side + wide - x, y),
            false => (side + x, y),
        };
        let stroke = Stroke {
            points: points.into_iter().map(place).collect(),
            width: pen,
            is_curved,
        };
        Laid {
            width: wide + 2.0 * side,
            ascent: up,
            descent: down,
            pieces: Vec::new(),
            strokes: vec![stroke],
        }
    }

    fn sum(
        &self,
        operator: &Operator,
        lower: &[Figure],
        upper: &[Figure],
        content: &[Figure],
    ) -> Laid {
        let content = self.parts(content);
        let (lower, upper) = (self.parts(lower), self.parts(upper));
        let mut scale: f64 = 1.5;
        if operator.grows {
            scale = scale.max(content.height() / self.line);
        }
        let mut sign = self.sign(operator.sign, scale);
        // A line of text has more room above its letters than the sign needs.
        let size = self.size * scale;
        (sign.ascent, sign.descent) = (size * 0.8, size * 0.22);
        let drop = (size - self.size) * AXIS;
        let (top, bottom) = (drop - sign.ascent, drop + sign.descent);
        let mut all = Laid::default();
        if operator.is_inline {
            let right = sign.width;
            all.put(sign, (0.0, drop));
            all.width = right + lower.width.max(upper.width);
            let up = top + upper.ascent * 0.5;
            let down = bottom + self.size * 0.15;
            all.put(upper, (right, up));
            all.put(lower, (right, down));
        } else {
            let width = sign.width.max(lower.width).max(upper.width);
            let middle = |part: &Laid| (width - part.width) / 2.0;
            let places = [
                (middle(&sign), drop),
                (middle(&upper), top - upper.descent + self.size * 0.08),
                (middle(&lower), bottom + lower.ascent - self.size * 0.08),
            ];
            all.width = width;
            for (part, place) in [sign, upper, lower].into_iter().zip(places) {
                all.put(part, place);
            }
        }
        all.width += self.size * 0.1;
        all.add(content);
        all
    }
}

/// The letters of the text that is in the line of some parts.
fn letters(parts: &[Figure]) -> usize {
    let count = |part: &Figure| match part {
        Figure::Text(text) => text.iter().map(|(text, _)| text.chars().count()).sum(),
        Figure::Shifted(parts) => parts.iter().map(|(_, part)| letters(part)).sum(),
        _ => 0,
    };
    parts.iter().map(count).sum()
}

/// The same parts with more room between their letters.
fn spaced(parts: &[Figure], twips: i32) -> Vec<Figure> {
    let wide = |part: &Figure| match part {
        Figure::Text(text) => {
            let wide = text.iter().map(|(text, props)| {
                let mut props = RunProps::clone(props);
                props.spacing = Some(props.spacing.unwrap_or(0) + twips);
                (text.clone(), Arc::new(props))
            });
            Figure::Text(wide.collect())
        }
        Figure::Shifted(parts) => {
            let wide = parts
                .iter()
                .map(|(shift, part)| (*shift, spaced(part, twips)));
            Figure::Shifted(wide.collect())
        }
        part => part.clone(),
    };
    parts.iter().map(wide).collect()
}
