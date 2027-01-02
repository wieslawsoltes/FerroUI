//! An outline in the coordinates of its shape.

use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_rendering_contracts::media::FillRule;
use ferroui_rendering_contracts::platform::{IGeometryImpl, IPlatformRenderInterface};
use std::sync::Arc;

/// How the fill of the shape is changed for one of its paths (ECMA-376 Part 1, 20.1.10.37).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PathFill {
    /// The path is not filled.
    None,
    #[default]
    Normal,
    Lighten,
    LightenLess,
    Darken,
    DarkenLess,
}

/// A command of an outline. Arcs and quadratic curves are cubic curves here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCommand {
    MoveTo(Point),
    LineTo(Point),
    CubicTo(Point, Point, Point),
    Close,
}

/// An outline of a shape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapePath {
    pub commands: Vec<PathCommand>,
    pub fill: PathFill,
    pub is_stroked: bool,
    pub is_extrusion_allowed: bool,
}

impl PathCommand {
    /// The command with every point through `map`.
    pub fn map(self, mut map: impl FnMut(Point) -> Point) -> Self {
        match self {
            PathCommand::MoveTo(to) => PathCommand::MoveTo(map(to)),
            PathCommand::LineTo(to) => PathCommand::LineTo(map(to)),
            PathCommand::CubicTo(a, b, c) => PathCommand::CubicTo(map(a), map(b), map(c)),
            PathCommand::Close => PathCommand::Close,
        }
    }
}

impl ShapePath {
    /// A closed line through points, filled and without a line around it.
    pub fn polygon(corners: impl IntoIterator<Item = Point>) -> Self {
        let mut commands: Vec<PathCommand> = corners.into_iter().map(PathCommand::LineTo).collect();
        if let Some(PathCommand::LineTo(start)) = commands.first().copied() {
            commands[0] = PathCommand::MoveTo(start);
            commands.push(PathCommand::Close);
        }
        Self { commands, ..Self::default() }
    }

    /// The path with every point through `map`.
    pub fn map(&self, mut map: impl FnMut(Point) -> Point) -> Self {
        Self { commands: self.commands.iter().map(|command| command.map(&mut map)).collect(), ..*self }
    }

    /// The path through a matrix.
    pub fn transformed(&self, matrix: Matrix) -> Self {
        self.map(|point| matrix.transform(point))
    }

    /// The box around the path; `None` when the path has no point.
    pub fn bounds(&self) -> Option<Rect> {
        let mut bounds: Option<(Point, Point)> = None;
        let mut add = |point: Point| {
            let (low, high) = bounds.get_or_insert((point, point));
            *low = Point::new(low.x.min(point.x), low.y.min(point.y));
            *high = Point::new(high.x.max(point.x), high.y.max(point.y));
        };
        let mut current = Point::new(0.0, 0.0);
        for command in &self.commands {
            match *command {
                PathCommand::MoveTo(to) | PathCommand::LineTo(to) => {
                    add(to);
                    current = to;
                }
                PathCommand::CubicTo(first, second, end) => {
                    add(end);
                    let horizontal = cubic_extremes(current.x, first.x, second.x, end.x);
                    let vertical = cubic_extremes(current.y, first.y, second.y, end.y);
                    for t in horizontal.into_iter().chain(vertical).flatten() {
                        add(Point::new(
                            cubic_at(current.x, first.x, second.x, end.x, t),
                            cubic_at(current.y, first.y, second.y, end.y, t),
                        ));
                    }
                    current = end;
                }
                PathCommand::Close => {}
            }
        }
        bounds.map(|(low, high)| Rect::new(low.x, low.y, high.x - low.x, high.y - low.y))
    }

    /// Whether every figure of the path ends where it begins.
    pub fn is_closed(&self) -> bool {
        let mut is_open = false;
        for command in &self.commands {
            match command {
                PathCommand::MoveTo(_) if is_open => return false,
                PathCommand::MoveTo(_) => {}
                PathCommand::LineTo(_) | PathCommand::CubicTo(..) => is_open = true,
                PathCommand::Close => is_open = false,
            }
        }
        !is_open
    }

    /// The path as a geometry of the render backend.
    pub fn to_geometry(&self, render: &dyn IPlatformRenderInterface) -> Arc<dyn IGeometryImpl> {
        build_geometry(render, std::iter::once(self), self.fill != PathFill::None)
    }
}

/// One geometry of the render backend from several outlines, with the even-odd rule: a hole of a
/// shape is a figure inside another one, whatever its direction.
pub fn build_geometry<'a>(
    render: &dyn IPlatformRenderInterface,
    paths: impl IntoIterator<Item = &'a ShapePath>,
    is_filled: bool,
) -> Arc<dyn IGeometryImpl> {
    let mut builder = render.create_stream_geometry_builder(None);
    builder.set_fill_rule(FillRule::EvenOdd);
    for path in paths {
        let mut is_open = false;
        let mut start = Point::new(0.0, 0.0);
        for command in &path.commands {
            // After a close, the next figure goes on from where the last one began.
            if !is_open && !matches!(command, PathCommand::MoveTo(_) | PathCommand::Close) {
                builder.begin_figure(start, is_filled);
                is_open = true;
            }
            match *command {
                PathCommand::MoveTo(to) => {
                    if is_open {
                        builder.end_figure(false);
                        is_open = false;
                    }
                    start = to;
                }
                PathCommand::LineTo(to) => builder.line_to(to, true),
                PathCommand::CubicTo(a, b, c) => builder.cubic_bezier_to(a, b, c, true),
                PathCommand::Close => {
                    if is_open {
                        builder.end_figure(true);
                        is_open = false;
                    }
                }
            }
        }
        if is_open {
            builder.end_figure(false);
        }
    }
    let geometry = builder.to_geometry();
    builder.dispose();
    geometry
}

fn cubic_at(a: f64, b: f64, c: f64, d: f64, t: f64) -> f64 {
    let u = 1.0 - t;
    u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
}

/// Where a coordinate of a cubic curve turns around, inside of the curve.
fn cubic_extremes(a: f64, b: f64, c: f64, d: f64) -> [Option<f64>; 2] {
    // The derivative is a quadratic function of the parameter.
    let (square, linear, constant) = (d - 3.0 * c + 3.0 * b - a, 2.0 * (c - 2.0 * b + a), b - a);
    let inside = |t: f64| (t > 0.0 && t < 1.0).then_some(t);
    if square.abs() < 1.0e-12 {
        return [if linear == 0.0 { None } else { inside(-constant / linear) }, None];
    }
    let discriminant = linear * linear - 4.0 * square * constant;
    if discriminant < 0.0 {
        return [None, None];
    }
    let root = discriminant.sqrt();
    [inside((-linear + root) / (2.0 * square)), inside((-linear - root) / (2.0 * square))]
}
