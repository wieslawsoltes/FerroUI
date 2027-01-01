//! Outlines: the figures that are filled, stroked and clipped with.

use ferroui_drawingml::geometry::PathCommand;
use ferroui_geometry::{Matrix, Point, Rect};
use std::f64::consts::{FRAC_PI_2, TAU};

/// The coordinates of a picture go no further than this from its corner. It keeps what a broken
/// file asks for within what the render backends can draw.
const FARTHEST: f64 = 1e6;

/// Figures of lines and cubic curves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub commands: Vec<PathCommand>,
    /// Figures that overlap are filled by the winding rule, and not by the even-odd rule.
    pub winding: bool,
}

fn add(a: Point, b: Point, share: f64) -> Point {
    Point::new(a.x + b.x * share, a.y + b.y * share)
}

/// The point where a command ends.
pub(crate) fn end_of(command: &PathCommand) -> Option<Point> {
    match command {
        PathCommand::MoveTo(to) | PathCommand::LineTo(to) | PathCommand::CubicTo(_, _, to) => {
            Some(*to)
        }
        PathCommand::Close => None,
    }
}

/// The point through a matrix, kept in bounds.
pub(crate) fn place(point: Point, matrix: Matrix) -> Point {
    let keep = |value: f64| {
        if value.is_nan() {
            0.0
        } else {
            value.clamp(-FARTHEST, FARTHEST)
        }
    };
    Point::new(
        keep(point.x * matrix.m11 + point.y * matrix.m21 + matrix.m31),
        keep(point.x * matrix.m12 + point.y * matrix.m22 + matrix.m32),
    )
}

/// The box an ellipse is in, and its angles, for the arcs of the formats.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ellipse {
    pub center: Point,
    pub radius: Point,
}

impl Ellipse {
    pub fn within(left: f64, top: f64, right: f64, bottom: f64) -> Self {
        Self {
            center: Point::new((left + right) / 2.0, (top + bottom) / 2.0),
            radius: Point::new((right - left).abs() / 2.0, (bottom - top).abs() / 2.0),
        }
    }

    pub fn of(rect: Rect) -> Self {
        Self::within(rect.x, rect.y, rect.right(), rect.bottom())
    }

    fn at(&self, angle: f64) -> Point {
        let (sin, cos) = angle.sin_cos();
        Point::new(
            self.center.x + self.radius.x * cos,
            self.center.y + self.radius.y * sin,
        )
    }

    /// The angle of the curve where a line from the center through a point meets it.
    pub fn angle_to(&self, point: Point) -> f64 {
        let (x, y) = (point.x - self.center.x, point.y - self.center.y);
        (y * self.radius.x).atan2(x * self.radius.y)
    }

    /// The angle of the curve for an angle that is measured on the page.
    pub fn angle_of(&self, angle: f64) -> f64 {
        let (sin, cos) = angle.sin_cos();
        // The turns are kept, so that a sweep of more than half a turn stays one.
        let turned = (sin * self.radius.x).atan2(cos * self.radius.y);
        turned + ((angle - turned) / TAU).round() * TAU
    }
}

impl Outline {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    pub(crate) fn move_to(&mut self, to: Point) {
        self.commands.push(PathCommand::MoveTo(to));
    }

    pub(crate) fn line_to(&mut self, to: Point) {
        self.commands.push(PathCommand::LineTo(to));
    }

    pub(crate) fn curve_to(&mut self, a: Point, b: Point, to: Point) {
        self.commands.push(PathCommand::CubicTo(a, b, to));
    }

    pub(crate) fn close(&mut self) {
        if !self.commands.is_empty() {
            self.commands.push(PathCommand::Close);
        }
    }

    /// The end of the last figure.
    pub(crate) fn last_point(&self) -> Option<Point> {
        self.commands.iter().rev().find_map(end_of)
    }

    pub(crate) fn polygon(points: &[Point], is_closed: bool) -> Self {
        let mut outline = Self {
            commands: Vec::with_capacity(points.len() + 1),
            winding: false,
        };
        outline.add_polygon(points, is_closed);
        outline
    }

    pub(crate) fn add_polygon(&mut self, points: &[Point], is_closed: bool) {
        let Some((first, others)) = points.split_first() else {
            return;
        };
        self.move_to(*first);
        others.iter().for_each(|point| self.line_to(*point));
        if is_closed {
            self.close();
        }
    }

    /// Curves through every third point.
    pub(crate) fn add_beziers(&mut self, points: &[Point]) {
        for [a, b, to] in points.as_chunks::<3>().0 {
            self.curve_to(*a, *b, *to);
        }
    }

    pub(crate) fn rectangle(left: f64, top: f64, right: f64, bottom: f64) -> Self {
        let corners = [
            Point::new(left, top),
            Point::new(right, top),
            Point::new(right, bottom),
            Point::new(left, bottom),
        ];
        Self::polygon(&corners, true)
    }

    pub(crate) fn of_rect(rect: Rect) -> Self {
        Self::rectangle(rect.x, rect.y, rect.right(), rect.bottom())
    }

    pub(crate) fn round_rectangle(
        left: f64,
        top: f64,
        right: f64,
        bottom: f64,
        width: f64,
        height: f64,
    ) -> Self {
        let (left, right) = (left.min(right), left.max(right));
        let (top, bottom) = (top.min(bottom), top.max(bottom));
        let (rx, ry) = (
            (width.abs() / 2.0).min((right - left) / 2.0),
            (height.abs() / 2.0).min((bottom - top) / 2.0),
        );
        if rx <= 0.0 || ry <= 0.0 {
            return Self::rectangle(left, top, right, bottom);
        }
        let mut outline = Self::new();
        let corners = [
            (right - rx, top + ry, -FRAC_PI_2),
            (right - rx, bottom - ry, 0.0),
            (left + rx, bottom - ry, FRAC_PI_2),
            (left + rx, top + ry, 2.0 * FRAC_PI_2),
        ];
        for (x, y, start) in corners {
            let corner = Ellipse {
                center: Point::new(x, y),
                radius: Point::new(rx, ry),
            };
            outline.add_arc(corner, start, FRAC_PI_2);
        }
        outline.close();
        outline
    }

    pub(crate) fn ellipse(ellipse: Ellipse) -> Self {
        let mut outline = Self::new();
        outline.add_arc(ellipse, 0.0, TAU);
        outline.close();
        outline
    }

    /// An arc from `start` on, clockwise where y goes down. It begins a figure, or goes on with one
    /// by a line.
    pub(crate) fn add_arc(&mut self, ellipse: Ellipse, start: f64, sweep: f64) {
        let sweep = sweep.clamp(-TAU, TAU);
        let first = ellipse.at(start);
        match self.commands.last() {
            None | Some(PathCommand::Close) => self.move_to(first),
            Some(_) => self.line_to(first),
        }
        let pieces = (sweep.abs() / FRAC_PI_2 - 1e-9).ceil().max(1.0);
        let step = sweep / pieces;
        let length = 4.0 / 3.0 * (step / 4.0).tan();
        for piece in 0..pieces as u32 {
            let (from, to) = (
                start + step * f64::from(piece),
                start + step * f64::from(piece + 1),
            );
            let along = |angle: f64| {
                let (sin, cos) = angle.sin_cos();
                Point::new(-ellipse.radius.x * sin, ellipse.radius.y * cos)
            };
            let (a, b) = (ellipse.at(from), ellipse.at(to));
            self.curve_to(add(a, along(from), length), add(b, along(to), -length), b);
        }
    }

    /// The cardinal spline through the points from `first` on, with so many pieces.
    pub(crate) fn spline(
        points: &[Point],
        tension: f64,
        is_closed: bool,
        first: usize,
        pieces: usize,
    ) -> Self {
        let mut outline = Self::new();
        let count = points.len();
        if count < 2 {
            return outline;
        }
        let at = |index: isize| {
            let index = if is_closed {
                index.rem_euclid(count as isize)
            } else {
                index.clamp(0, count as isize - 1)
            };
            points[index as usize]
        };
        // The direction of the curve in a point is the one between its neighbours.
        let along = |index: usize| {
            let (before, after) = (at(index as isize - 1), at(index as isize + 1));
            Point::new(
                (after.x - before.x) * tension / 3.0,
                (after.y - before.y) * tension / 3.0,
            )
        };
        let all = if is_closed { count } else { count - 1 };
        let first = first.min(all);
        outline.move_to(points[first % count]);
        for index in first..first.saturating_add(pieces).min(all) {
            let next = (index + 1) % count;
            let (from, to) = (points[index], points[next]);
            outline.curve_to(add(from, along(index), 1.0), add(to, along(next), -1.0), to);
        }
        if is_closed {
            outline.close();
        }
        outline
    }

    pub(crate) fn transformed(&self, matrix: Matrix) -> Self {
        let commands = self
            .commands
            .iter()
            .map(|command| command.map(|point| place(point, matrix)))
            .collect();
        Self {
            commands,
            winding: self.winding,
        }
    }

    pub(crate) fn append(&mut self, other: &Outline) {
        self.commands.extend_from_slice(&other.commands);
    }

    /// The box around all points, those beside the curves included.
    pub fn bounds(&self) -> Option<Rect> {
        let mut bounds: Option<(Point, Point)> = None;
        let mut add = |point: Point| {
            let (low, high) = bounds.get_or_insert((point, point));
            *low = Point::new(low.x.min(point.x), low.y.min(point.y));
            *high = Point::new(high.x.max(point.x), high.y.max(point.y));
        };
        for command in &self.commands {
            match *command {
                PathCommand::MoveTo(to) | PathCommand::LineTo(to) => add(to),
                PathCommand::CubicTo(a, b, to) => [a, b, to].into_iter().for_each(&mut add),
                PathCommand::Close => {}
            }
        }
        bounds.map(|(low, high)| Rect::new(low.x, low.y, high.x - low.x, high.y - low.y))
    }

    /// About how long the lines are. Curves count with the lines beside them.
    pub(crate) fn length(&self) -> f64 {
        let (mut length, mut start, mut current) = (0.0, Point::default(), Point::default());
        for command in &self.commands {
            let mut go = |to: Point| {
                length += Point::distance(current, to);
                current = to;
            };
            match *command {
                PathCommand::MoveTo(to) => (start, current) = (to, to),
                PathCommand::LineTo(to) => go(to),
                PathCommand::CubicTo(a, b, to) => [a, b, to].into_iter().for_each(go),
                PathCommand::Close => go(start),
            }
        }
        length
    }

    /// The outline with lines instead of curves.
    pub(crate) fn flattened(&self) -> Self {
        const STEPS: u32 = 16;
        let mut flat = Self {
            commands: Vec::with_capacity(self.commands.len()),
            winding: self.winding,
        };
        let mut current = Point::default();
        for command in &self.commands {
            match *command {
                PathCommand::CubicTo(a, b, to) => {
                    for step in 1..=STEPS {
                        let t = f64::from(step) / f64::from(STEPS);
                        let s = 1.0 - t;
                        let mix = |p: f64, a: f64, b: f64, q: f64| {
                            s * s * s * p
                                + 3.0 * s * s * t * a
                                + 3.0 * s * t * t * b
                                + t * t * t * q
                        };
                        flat.line_to(Point::new(
                            mix(current.x, a.x, b.x, to.x),
                            mix(current.y, a.y, b.y, to.y),
                        ));
                    }
                    current = to;
                }
                PathCommand::MoveTo(to) | PathCommand::LineTo(to) => {
                    flat.commands.push(*command);
                    current = to;
                }
                PathCommand::Close => flat.close(),
            }
        }
        flat
    }

    /// The rectangle, when the outline is one whose sides are upright and level.
    pub fn as_rect(&self) -> Option<Rect> {
        let [PathCommand::MoveTo(a), PathCommand::LineTo(b), PathCommand::LineTo(c), PathCommand::LineTo(d), rest @ ..] =
            &*self.commands
        else {
            return None;
        };
        if !matches!(rest, [] | [PathCommand::Close]) {
            return None;
        }
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        let level_first = near(a.y, b.y) && near(b.x, c.x) && near(c.y, d.y) && near(d.x, a.x);
        let upright_first = near(a.x, b.x) && near(b.y, c.y) && near(c.x, d.x) && near(d.y, a.y);
        (level_first || upright_first).then(|| {
            let (left, top) = (a.x.min(c.x), a.y.min(c.y));
            Rect::new(left, top, (a.x - c.x).abs(), (a.y - c.y).abs())
        })
    }
}
