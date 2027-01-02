//! Text bent into a form (WordArt): along a path, or between two of them.

use super::{LaidLine, TextAlignment, TextLayout, WarpReference};
use crate::geometry::{PathCommand, ShapePath};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_rendering_contracts::media::{FillRule, GeometryPathSegment};
use ferroui_rendering_contracts::platform::{IGeometryImpl, IPlatformRenderInterface};
use std::sync::Arc;

/// A path of a warp as short lines, to find a point by the way along it.
struct Rail {
    points: Vec<Point>,
    /// The way to each point.
    lengths: Vec<f64>,
}

impl Rail {
    fn new(path: &ShapePath) -> Option<Self> {
        const STEPS: u32 = 32;
        let mut points: Vec<Point> = Vec::new();
        for command in &path.commands {
            match *command {
                PathCommand::MoveTo(to) | PathCommand::LineTo(to) => points.push(to),
                PathCommand::CubicTo(a, b, to) => {
                    let from = *points.last()?;
                    for step in 1..=STEPS {
                        let t = f64::from(step) / f64::from(STEPS);
                        let s = 1.0 - t;
                        let mix = |p: f64, q: f64, r: f64, end: f64| {
                            s * s * s * p + 3.0 * s * s * t * q + 3.0 * s * t * t * r + t * t * t * end
                        };
                        points.push(Point::new(mix(from.x, a.x, b.x, to.x), mix(from.y, a.y, b.y, to.y)));
                    }
                }
                PathCommand::Close => {}
            }
        }
        Self::of_points(points)
    }

    fn of_points(points: Vec<Point>) -> Option<Self> {
        let mut lengths = Vec::with_capacity(points.len());
        let mut way = 0.0;
        for (index, point) in points.iter().enumerate() {
            if let Some(before) = index.checked_sub(1).map(|before| points[before]) {
                way += f64::hypot(point.x - before.x, point.y - before.y);
            }
            lengths.push(way);
        }
        (points.len() > 1 && way > 0.0).then_some(Self { points, lengths })
    }

    /// Which way the path turns: positive for clockwise, and 0 for a straight line.
    fn turn(&self) -> f64 {
        let cross = |p: &[Point]| (p[1].x - p[0].x) * (p[2].y - p[1].y) - (p[1].y - p[0].y) * (p[2].x - p[1].x);
        let turn: f64 = self.points.windows(3).map(cross).sum();
        if turn.abs() < 1e-6 {
            0.0
        } else {
            turn
        }
    }

    /// The path beside this one, above the letters that go along it.
    fn beside(&self, distance: f64) -> Option<Self> {
        let last = self.points.len() - 1;
        let moved = self.points.iter().enumerate().map(|(index, point)| {
            let (from, to) = (self.points[index.saturating_sub(1)], self.points[(index + 1).min(last)]);
            let length = f64::hypot(to.x - from.x, to.y - from.y).max(1e-9);
            Point::new(point.x + (to.y - from.y) / length * distance, point.y - (to.x - from.x) / length * distance)
        });
        Self::of_points(moved.collect())
    }

    fn length(&self) -> f64 {
        self.lengths.last().copied().unwrap_or(0.0)
    }

    /// The point after a way along the path, and the direction there. Before the start and behind
    /// the end the path goes on straight.
    fn at(&self, way: f64) -> (Point, Point) {
        let index = self.lengths.partition_point(|length| *length <= way).clamp(1, self.points.len() - 1);
        let (from, to) = (self.points[index - 1], self.points[index]);
        let length = (self.lengths[index] - self.lengths[index - 1]).max(1e-9);
        let direction = Point::new((to.x - from.x) / length, (to.y - from.y) / length);
        let rest = way - self.lengths[index - 1];
        (Point::new(from.x + direction.x * rest, from.y + direction.y * rest), direction)
    }
}

/// What bends the lines of a text.
pub(super) struct Bender {
    /// The paths of the warp, or one for each line when the text goes along them and is not stretched
    /// between two of them.
    rails: Vec<Rail>,
    follows: bool,
    /// The box of the lines of each path or pair of paths.
    bands: Vec<Rect>,
    /// The band of each line.
    of_line: Vec<usize>,
    /// The part of the free way along a path that is in front of the text, by its alignment.
    start: f64,
    /// A text that is longer than its path gets smaller.
    scales: Vec<f64>,
}

/// A path for each line that goes along one, and the scale of the letters on each path of the warp.
/// The lines are outside of a bend: the last one is on the path of an arch, and the first one on a path
/// along the bottom.
fn lanes(
    layout: &TextLayout,
    paths: &[Rail],
    of_line: &[usize],
    bands: &[Option<Rect>],
) -> Option<(Vec<Rail>, Vec<f64>)> {
    let scales: Vec<f64> = paths
        .iter()
        .zip(bands)
        .map(|(path, band)| band.map_or(1.0, |band| (path.length() / band.width.max(1e-6)).min(1.0)))
        .collect();
    let on_path: Vec<f64> = (0..paths.len())
        .map(|index| {
            let mut lines = layout.lines.iter().zip(of_line).filter(|(_, path)| **path == index);
            let first = lines.next().map_or(0.0, |(line, _)| line.baseline);
            let last = lines.next_back().map_or(first, |(line, _)| line.baseline);
            match paths[index].turn() {
                turn if turn > 0.0 => last,
                turn if turn < 0.0 => first,
                _ => (first + last) / 2.0,
            }
        })
        .collect();
    let rails: Option<Vec<Rail>> = layout
        .lines
        .iter()
        .zip(of_line)
        .map(|(line, path)| paths[*path].beside((on_path[*path] - line.baseline) * scales[*path]))
        .collect();
    Some((rails?, scales))
}

/// The box of the letters of a line as they are drawn: a text that is stretched into a form touches
/// its edges with them.
fn ink(layout: &TextLayout, line: &LaidLine, render: &dyn IPlatformRenderInterface) -> Option<Rect> {
    let paragraph = &layout.paragraphs[line.paragraph];
    let mut ink: Option<Rect> = None;
    for run in paragraph.shaped.visual_runs(&line.line) {
        let rect = match (run.glyph_run(0.0), paragraph.object(run.run)) {
            (_, Some(object)) => {
                let room = object.room();
                Rect::new(line.x + run.x, line.baseline - room.ascent, room.width, room.ascent + room.descent)
            }
            (Some(glyphs), None) => {
                let origin = glyphs.baseline_origin();
                glyphs.set_baseline_origin(Point::new(line.x + origin.x, line.baseline + origin.y));
                glyphs.build_geometry_impl_with(render).bounds()
            }
            (None, None) => continue,
        };
        if rect.width > 0.0 && rect.height > 0.0 {
            ink = Some(ink.map_or(rect, |ink| ink.union(rect)));
        }
    }
    ink
}

impl Bender {
    /// The way lines bend for a warp. `size` is the one of the room of the text.
    pub(super) fn new(
        reference: &WarpReference,
        layout: &TextLayout,
        size: Size,
        render: &dyn IPlatformRenderInterface,
    ) -> Option<Self> {
        if size.width <= 0.0 || size.height <= 0.0 || layout.lines.is_empty() {
            return None;
        }
        let warp = reference.warp?;
        let adjusts: Vec<(&str, f64)> = reference.adjusts.iter().map(|(name, value)| (name.as_str(), *value)).collect();
        // The formulas have constants in EMU.
        const UNIT: f64 = 9_525.0;
        let geometry = warp.definition().evaluate(size.width * UNIT, size.height * UNIT, &adjusts);
        let scale = Matrix::create_scale(1.0 / UNIT, 1.0 / UNIT);
        let rails: Option<Vec<Rail>> = geometry.paths.iter().map(|path| Rail::new(&path.transformed(scale))).collect();
        let rails = rails.filter(|rails| !rails.is_empty())?;
        let follows = matches!(warp.name(), "textArchUp" | "textArchDown" | "textCircle" | "textButton");
        if !follows && rails.len() % 2 != 0 {
            return None;
        }
        let count = if follows { rails.len() } else { rails.len() / 2 };
        // Every path takes a paragraph, the last one what is left.
        let of_line: Vec<usize> = layout.lines.iter().map(|line| line.paragraph.min(count - 1)).collect();
        let mut bands: Vec<Option<Rect>> = vec![None; count];
        for (line, band) in layout.lines.iter().zip(&of_line) {
            let rect = if follows {
                let left = line.x + line.line.offset;
                Some(Rect::new(left, line.baseline - line.ascent, line.line.width, line.ascent + line.descent))
            } else {
                ink(layout, line, render)
            };
            let band = &mut bands[*band];
            *band = match (*band, rect) {
                (Some(band), Some(rect)) => Some(band.union(rect)),
                (band, rect) => band.or(rect),
            };
        }
        let start = match layout.paragraphs.first().and_then(|paragraph| paragraph.properties.alignment) {
            Some(TextAlignment::Center) => 0.5,
            Some(TextAlignment::Right) => 1.0,
            _ => 0.0,
        };
        let (rails, scales) = if follows { lanes(layout, &rails, &of_line, &bands)? } else { (rails, Vec::new()) };
        let bands = bands.into_iter().map(Option::unwrap_or_default).collect();
        Some(Self { rails, follows, bands, of_line, start, scales })
    }

    /// Whether the letters are stretched and do not keep their form.
    pub(super) fn stretches(&self) -> bool {
        !self.follows
    }

    /// The place of a point of a line.
    fn bend(&self, line: usize, point: Point) -> Point {
        let index = self.of_line[line];
        let band = self.bands[index];
        let (width, height) = (band.width.max(1e-6), band.height.max(1e-6));
        let (u, v) = ((point.x - band.x) / width, (point.y - band.y) / height);
        let (top, bottom) = (&self.rails[index * 2], &self.rails[index * 2 + 1]);
        let (a, b) = (top.at(u * top.length()).0, bottom.at(u * bottom.length()).0);
        Point::new(a.x + (b.x - a.x) * v, a.y + (b.y - a.y) * v)
    }

    /// The place of a letter that goes along the path as it is. `center` is the middle of the letter
    /// on the line.
    pub(super) fn follow(&self, line: usize, baseline: f64, center: f64) -> Option<Matrix> {
        if !self.follows {
            return None;
        }
        let index = self.of_line[line];
        let (rail, band, scale) = (&self.rails[line], self.bands[index], self.scales[index]);
        let start = (rail.length() - band.width * scale) * self.start;
        let (point, direction) = rail.at(start + (center - band.x) * scale);
        Some(
            Matrix::create_translation(-center, -baseline)
                * Matrix::create_scale(scale, scale)
                * Matrix::new(direction.x, direction.y, -direction.y, direction.x, point.x, point.y),
        )
    }

    /// The box of a text that goes along paths, where its letters are.
    pub(super) fn bounds(&self, layout: &TextLayout) -> Option<Rect> {
        const STEPS: u32 = 32;
        let (mut from, mut to) = (Point::new(f64::MAX, f64::MAX), Point::new(f64::MIN, f64::MIN));
        for (index, line) in layout.lines.iter().enumerate() {
            for step in 0..=STEPS {
                let center = line.x + line.line.offset + line.line.width * f64::from(step) / f64::from(STEPS);
                let place = self.follow(index, line.baseline, center)?;
                for y in [line.baseline - line.ascent, line.baseline + line.descent] {
                    let corner = Point::new(center, y).transform(place);
                    from = Point::new(from.x.min(corner.x), from.y.min(corner.y));
                    to = Point::new(to.x.max(corner.x), to.y.max(corner.y));
                }
            }
        }
        (from.x < to.x && from.y < to.y).then(|| Rect::from_points(from, to))
    }

    /// The outline of letters, bent.
    pub(super) fn geometry(
        &self,
        render: &dyn IPlatformRenderInterface,
        line: usize,
        letters: &Arc<dyn IGeometryImpl>,
    ) -> Option<Arc<dyn IGeometryImpl>> {
        let data = letters.try_get_path_data()?.fill?;
        let mut builder = render.create_stream_geometry_builder(None);
        builder.set_fill_rule(FillRule::NonZero);
        let (mut current, mut start) = (Point::default(), Point::default());
        let mut is_open = false;
        // Straight edges bend as well: they are cut into pieces of a few pixels.
        let step = (self.bands[self.of_line[line]].height / 24.0).max(0.5);
        for segment in &data.segments {
            let (from, control, to) = match *segment {
                GeometryPathSegment::MoveTo(to) => {
                    if is_open {
                        builder.end_figure(true);
                    }
                    builder.begin_figure(self.bend(line, to), true);
                    (is_open, current, start) = (true, to, to);
                    continue;
                }
                GeometryPathSegment::LineTo(to) => (current, None, to),
                GeometryPathSegment::QuadraticTo { control, point } => {
                    let third = |end: Point| {
                        Point::new(end.x + (control.x - end.x) * 2.0 / 3.0, end.y + (control.y - end.y) * 2.0 / 3.0)
                    };
                    (current, Some((third(current), third(point))), point)
                }
                GeometryPathSegment::CubicTo { control1, control2, point } => {
                    (current, Some((control1, control2)), point)
                }
                GeometryPathSegment::Close => (current, None, start),
            };
            let length = f64::hypot(to.x - from.x, to.y - from.y);
            let pieces = ((length / step).ceil() as u32).clamp(if control.is_some() { 4 } else { 1 }, 64);
            for piece in 1..=pieces {
                let t = f64::from(piece) / f64::from(pieces);
                let s = 1.0 - t;
                let point = match control {
                    None => Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t),
                    Some((a, b)) => {
                        let mix = |p: f64, q: f64, r: f64, end: f64| {
                            s * s * s * p + 3.0 * s * s * t * q + 3.0 * s * t * t * r + t * t * t * end
                        };
                        Point::new(mix(from.x, a.x, b.x, to.x), mix(from.y, a.y, b.y, to.y))
                    }
                };
                builder.line_to(self.bend(line, point), true);
            }
            current = to;
        }
        if is_open {
            builder.end_figure(true);
        }
        let geometry = builder.to_geometry();
        builder.dispose();
        Some(geometry)
    }
}
