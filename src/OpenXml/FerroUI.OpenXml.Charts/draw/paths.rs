//! The outlines that charts are made of.

use crate::model::MarkerSymbol;
use ferroui_drawingml::geometry::{PathCommand, PathFill, ShapePath};
use ferroui_geometry::{Point, Rect};
use std::f64::consts::{FRAC_PI_2, PI};

pub(crate) fn path(commands: Vec<PathCommand>) -> ShapePath {
    ShapePath { commands, fill: PathFill::Normal, is_stroked: true, is_extrusion_allowed: true }
}

pub(crate) fn polyline(points: &[Point], is_closed: bool) -> ShapePath {
    let mut commands = Vec::with_capacity(points.len() + 1);
    for (index, point) in points.iter().enumerate() {
        commands.push(if index == 0 { PathCommand::MoveTo(*point) } else { PathCommand::LineTo(*point) });
    }
    if is_closed && !points.is_empty() {
        commands.push(PathCommand::Close);
    }
    path(commands)
}

/// One path of several lines.
pub(crate) fn segments(lines: impl IntoIterator<Item = (Point, Point)>) -> ShapePath {
    path(lines.into_iter().flat_map(|(from, to)| [PathCommand::MoveTo(from), PathCommand::LineTo(to)]).collect())
}

pub(crate) fn corners(area: Rect) -> [Point; 4] {
    [area.top_left(), area.top_right(), area.bottom_right(), area.bottom_left()]
}

pub(crate) fn rectangle(area: Rect) -> ShapePath {
    polyline(&corners(area), true)
}

pub(crate) fn rounded(area: Rect, radius: f64) -> ShapePath {
    let mut commands = Vec::new();
    let centers = [
        (area.right() - radius, area.y + radius, -FRAC_PI_2),
        (area.right() - radius, area.bottom() - radius, 0.0),
        (area.x + radius, area.bottom() - radius, FRAC_PI_2),
        (area.x + radius, area.y + radius, PI),
    ];
    for (x, y, start) in centers {
        arc(&mut commands, Point::new(x, y), (radius, radius), start, FRAC_PI_2);
    }
    commands.push(PathCommand::Close);
    path(commands)
}

/// A point of an ellipse. The angle is in radians clockwise from the right.
pub(crate) fn on_ellipse(center: Point, radii: (f64, f64), angle: f64) -> Point {
    Point::new(center.x + radii.0 * angle.cos(), center.y + radii.1 * angle.sin())
}

/// Adds an arc, after a line to where it starts when there is something before it.
pub(crate) fn arc(commands: &mut Vec<PathCommand>, center: Point, radii: (f64, f64), start: f64, sweep: f64) {
    let from = on_ellipse(center, radii, start);
    commands.push(if commands.is_empty() || matches!(commands.last(), Some(PathCommand::Close)) {
        PathCommand::MoveTo(from)
    } else {
        PathCommand::LineTo(from)
    });
    let parts = (sweep.abs() / FRAC_PI_2).ceil().max(1.0);
    let step = sweep / parts;
    let reach = 4.0 / 3.0 * (step / 4.0).tan();
    for index in 0..parts as usize {
        let (a, b) = (start + step * index as f64, start + step * (index + 1) as f64);
        let (p, q) = (on_ellipse(center, radii, a), on_ellipse(center, radii, b));
        commands.push(PathCommand::CubicTo(
            Point::new(p.x - reach * radii.0 * a.sin(), p.y + reach * radii.1 * a.cos()),
            Point::new(q.x + reach * radii.0 * b.sin(), q.y - reach * radii.1 * b.cos()),
            q,
        ));
    }
}

pub(crate) fn ellipse(center: Point, radii: (f64, f64)) -> ShapePath {
    let mut commands = Vec::new();
    arc(&mut commands, center, radii, 0.0, 2.0 * PI);
    commands.push(PathCommand::Close);
    path(commands)
}

/// A part of a ring, or of a circle when the inner radius is zero.
pub(crate) fn sector(center: Point, radius: f64, inner: f64, start: f64, sweep: f64) -> ShapePath {
    let is_whole = sweep.abs() >= 2.0 * PI - 1e-6;
    let mut commands = Vec::new();
    if inner <= 0.0 && !is_whole {
        commands.push(PathCommand::MoveTo(center));
    }
    arc(&mut commands, center, (radius, radius), start, sweep);
    if inner > 0.0 {
        if is_whole {
            commands.push(PathCommand::Close);
        }
        arc(&mut commands, center, (inner, inner), start + sweep, -sweep);
    }
    commands.push(PathCommand::Close);
    path(commands)
}

/// The commands of a curve through points, after a command that goes to the first one.
pub(crate) fn curve(points: &[Point]) -> impl Iterator<Item = PathCommand> + '_ {
    let at = |index: isize| points[index.clamp(0, points.len() as isize - 1) as usize];
    (0..points.len().saturating_sub(1)).map(move |index| {
        let index = index as isize;
        let (before, from, to, after) = (at(index - 1), at(index), at(index + 1), at(index + 2));
        // The curve leaves a point in the direction between its neighbors, and not further than
        // half of the way, so that it makes no loop between points of different distances.
        let length = f64::hypot(to.x - from.x, to.y - from.y);
        let handle = |origin: Point, dx: f64, dy: f64| {
            let (dx, dy) = (dx / 6.0, dy / 6.0);
            let reach = f64::hypot(dx, dy);
            let scale = if reach > length / 2.0 { length / 2.0 / reach } else { 1.0 };
            Point::new(origin.x + dx * scale, origin.y + dy * scale)
        };
        PathCommand::CubicTo(
            handle(from, to.x - before.x, to.y - before.y),
            handle(to, from.x - after.x, from.y - after.y),
            to,
        )
    })
}

/// A line through points, smooth or not. Each run of points is a figure.
pub(crate) fn through(runs: &[Vec<Point>], is_smooth: bool) -> ShapePath {
    let mut commands = Vec::new();
    for run in runs.iter().filter(|run| !run.is_empty()) {
        commands.push(PathCommand::MoveTo(run[0]));
        if is_smooth {
            commands.extend(curve(run));
        } else {
            commands.extend(run[1..].iter().map(|point| PathCommand::LineTo(*point)));
        }
    }
    path(commands)
}

/// The symbol of a point, in a square of a size. `None` for the symbols that are no form.
pub(crate) fn symbol(symbol: MarkerSymbol, center: Point, size: f64) -> Option<ShapePath> {
    let half = size / 2.0;
    let at = |x: f64, y: f64| Point::new(center.x + x * half, center.y + y * half);
    let lines = |lines: &[(f64, f64, f64, f64)]| {
        let mut path = segments(lines.iter().map(|(a, b, c, d)| (at(*a, *b), at(*c, *d))));
        path.fill = PathFill::None;
        path
    };
    Some(match symbol {
        MarkerSymbol::None => return None,
        MarkerSymbol::Circle => ellipse(center, (half, half)),
        MarkerSymbol::Square | MarkerSymbol::Picture => {
            polyline(&[at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)], true)
        }
        MarkerSymbol::Diamond | MarkerSymbol::Automatic => {
            polyline(&[at(0.0, -1.0), at(1.0, 0.0), at(0.0, 1.0), at(-1.0, 0.0)], true)
        }
        MarkerSymbol::Triangle => polyline(&[at(0.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)], true),
        MarkerSymbol::Dash => polyline(&[at(-1.0, -0.25), at(1.0, -0.25), at(1.0, 0.25), at(-1.0, 0.25)], true),
        MarkerSymbol::Dot => polyline(&[at(0.0, -0.25), at(1.0, -0.25), at(1.0, 0.25), at(0.0, 0.25)], true),
        MarkerSymbol::Cross => lines(&[(-1.0, -1.0, 1.0, 1.0), (1.0, -1.0, -1.0, 1.0)]),
        MarkerSymbol::Plus => lines(&[(-1.0, 0.0, 1.0, 0.0), (0.0, -1.0, 0.0, 1.0)]),
        MarkerSymbol::Star => {
            lines(&[(-1.0, -1.0, 1.0, 1.0), (1.0, -1.0, -1.0, 1.0), (0.0, -1.0, 0.0, 1.0)])
        }
    })
}

/// The symbols that automatic markers have, by the index of the series.
pub(crate) const SYMBOLS: [MarkerSymbol; 9] = [
    MarkerSymbol::Diamond,
    MarkerSymbol::Square,
    MarkerSymbol::Triangle,
    MarkerSymbol::Cross,
    MarkerSymbol::Star,
    MarkerSymbol::Circle,
    MarkerSymbol::Plus,
    MarkerSymbol::Dot,
    MarkerSymbol::Dash,
];
