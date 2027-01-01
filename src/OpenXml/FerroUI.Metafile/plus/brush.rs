//! Brushes and pens of EMF+ as paint and strokes.

use super::objects::{between, Brush, LineCap, PathGradient, Pen};
use crate::bitmap::{pixel, Image, Pixels};
use crate::operation::{Cap, Gradient, Join, Output, Paint, Repeat, Stroke, Tiles};
use crate::outline::{end_of, Outline};
use crate::pattern::{pattern_image, pattern_kind, pattern_paint};
use ferroui_drawingml::geometry::PathCommand;
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_graphics_contracts::Color;
use std::rc::Rc;

/// The side of the image of a gradient to the center, in pixels.
const SIDE: u32 = 96;
/// The most corners such a gradient takes note of.
const MOST_CORNERS: usize = 360;

/// Paint in the picture, where `matrix` leads from the coordinates of the brush. `dot` is the size
/// of a dot of a pattern, which begins at `origin`.
pub(super) fn paint(
    brush: &Brush,
    matrix: Matrix,
    dot: f64,
    origin: Point,
    out: &mut Output,
) -> Option<Paint> {
    Some(match brush {
        Brush::Solid(color) => Paint::Solid(*color),
        Brush::Hatch {
            number,
            line,
            ground,
            image,
        } => {
            match image.get_or_init(|| {
                pattern_image(pattern_kind(*number), *line, *ground, &mut out.pixels)
            }) {
                Some(image) => pattern_paint(image, dot, origin),
                None => Paint::Solid(between(*line, *ground, 0.5)),
            }
        }
        Brush::Texture {
            image,
            repeat,
            matrix: own,
        } => Paint::Tiles(Rc::new(Tiles {
            image: Rc::clone(image),
            matrix: *own * matrix,
            repeat: *repeat,
        })),
        Brush::Linear(linear) => {
            let middle = linear.rect.y + linear.rect.height / 2.0;
            Paint::Gradient(Rc::new(Gradient {
                from: Point::new(linear.rect.x, middle),
                to: Point::new(linear.rect.right(), middle),
                stops: Rc::clone(&linear.stops),
                repeat: along_one_axis(linear.repeat),
                matrix: linear.matrix * matrix,
            }))
        }
        Brush::Path(gradient) => {
            let image = gradient.image.get_or_init(|| gradient_image(gradient, out));
            let Some((image, bounds)) = image else {
                return Some(Paint::Solid(gradient.center_color));
            };
            let to_bounds = Matrix::create_scale(
                bounds.width / f64::from(SIDE),
                bounds.height / f64::from(SIDE),
            ) * Matrix::create_translation(bounds.x, bounds.y);
            let matrix = to_bounds * gradient.matrix * matrix;
            Paint::Tiles(Rc::new(Tiles {
                image: Rc::clone(image),
                matrix,
                repeat: gradient.repeat,
            }))
        }
    })
}

/// The values at a position between two others, and the share of the second one.
fn at_position<T: Copy>(stops: &[(f64, T)], position: f64) -> Option<(T, T, f64)> {
    let next = stops
        .iter()
        .position(|(at, _)| *at >= position)
        .unwrap_or(stops.len().checked_sub(1)?);
    let (to, second) = stops[next];
    let (from, first) = stops[next.saturating_sub(1)];
    let share = if to > from {
        ((position - from) / (to - from)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    Some((first, second, share))
}

/// A gradient from an edge to the center as an image, and the box of it.
fn gradient_image(gradient: &PathGradient, out: &mut Output) -> Option<(Rc<Image>, Rect)> {
    let step = gradient.edge.len().div_ceil(MOST_CORNERS).max(1);
    let corners: Vec<(Point, Color)> = gradient
        .edge
        .iter()
        .enumerate()
        .step_by(step)
        .map(|(index, point)| {
            let color = gradient
                .colors
                .get(index)
                .or(gradient.colors.last())
                .copied();
            (*point, color.unwrap_or(gradient.center_color))
        })
        .collect();
    if corners.len() < 3 {
        return None;
    }
    let bounds = Outline::polygon(
        &corners.iter().map(|(point, _)| *point).collect::<Vec<_>>(),
        true,
    )
    .bounds()?;
    if !(bounds.width > 0.0 && bounds.height > 0.0) {
        return None;
    }
    // Every pixel looks at every side of the edge.
    let cost = u64::from(SIDE * SIDE) * (corners.len() as u64 / 4);
    out.pixels = out.pixels.checked_sub(cost)?;
    let mut pixels = Pixels::clear(SIDE, SIDE, &mut out.pixels)?;
    let center = gradient.center;
    let unit = f64::from(SIDE);
    for (y, row) in pixels.rows_mut().enumerate() {
        for (x, dot) in row.iter_mut().enumerate() {
            let part = |index: usize| (index as f64 + 0.5) / unit;
            let ray = Point::new(
                bounds.x + part(x) * bounds.width - center.x,
                bounds.y + part(y) * bounds.height - center.y,
            );
            let Some((way, edge)) = edge_at(&corners, center, ray) else {
                continue;
            };
            // Half a pixel beyond the edge still has its color, so that the edge stays full.
            let length = f64::hypot(ray.x / bounds.width, ray.y / bounds.height) * unit;
            if (way - 1.0) * length > 2.0 * way {
                continue;
            }
            // From the edge to the center.
            let position = ((1.0 - way) / (1.0 - gradient.focus)).clamp(0.0, 1.0);
            let color = if let Some((from, to, share)) = at_position(&gradient.stops, position) {
                between(from, to, share)
            } else {
                let share = at_position(&gradient.blend, position)
                    .map_or(position, |(from, to, share)| from + (to - from) * share);
                between(edge, gradient.center_color, share)
            };
            *dot = pixel(color);
        }
    }
    Some((Rc::new(Image::Pixels(pixels)), bounds))
}

/// How far a point is on its way from the center to the edge, and the color of the edge there.
fn edge_at(corners: &[(Point, Color)], center: Point, ray: Point) -> Option<(f64, Color)> {
    let mut found: Option<(f64, Color)> = None;
    for (index, (from, first)) in corners.iter().enumerate() {
        let (to, second) = &corners[(index + 1) % corners.len()];
        let a = Point::new(from.x - center.x, from.y - center.y);
        let side = Point::new(to.x - from.x, to.y - from.y);
        let cross = ray.x * side.y - ray.y * side.x;
        if cross == 0.0 {
            continue;
        }
        // The ray meets the side at `reach` times its length and at `share` of the side.
        let reach = (a.x * side.y - a.y * side.x) / cross;
        let share = (a.x * ray.y - a.y * ray.x) / cross;
        if reach > 0.0 && (-1e-9..=1.0 + 1e-9).contains(&share) {
            let way = 1.0 / reach;
            if found.is_none_or(|(known, _)| way < known) {
                found = Some((way, between(*first, *second, share)));
            }
        }
    }
    found
}

/// The size of a unit in a direction, and the matrix that stretches a round pen, if it does.
fn stretch_of(matrix: Matrix) -> (f64, Option<Matrix>) {
    let mean = (matrix.m11 * matrix.m22 - matrix.m12 * matrix.m21)
        .abs()
        .sqrt();
    if !(mean > 0.0 && mean.is_finite()) {
        return (
            f64::hypot(matrix.m11, matrix.m12).max(f64::hypot(matrix.m21, matrix.m22)),
            None,
        );
    }
    let of_unit = Matrix::new(
        matrix.m11 / mean,
        matrix.m12 / mean,
        matrix.m21 / mean,
        matrix.m22 / mean,
        0.0,
        0.0,
    );
    // The squares of the axes of the ellipse that a circle becomes add up to 2 when it stays one.
    let sum = of_unit.m11.powi(2) + of_unit.m12.powi(2) + of_unit.m21.powi(2) + of_unit.m22.powi(2);
    (mean, (sum > 2.01).then_some(of_unit))
}

/// How a pen draws in the picture. `unit` is the size of the unit of its width in the picture, or
/// `None` when it is that of the coordinates.
pub(super) fn stroke(
    pen: &Pen,
    paint: Paint,
    matrix: Matrix,
    unit: Option<f64>,
    least: f64,
) -> Stroke {
    let (scale, stretch) = match unit {
        Some(unit) => (unit, None),
        None => stretch_of(pen.matrix * matrix),
    };
    let natural = pen.width.abs() * scale;
    let width = natural.max(least);
    let is_fine =
        pen.dashes.iter().all(|dash| *dash >= 0.0) && pen.dashes.iter().sum::<f64>() > 1e-3;
    let dashes = if is_fine {
        pen.dashes.clone()
    } else {
        Vec::new()
    };
    let cap_of = |cap: &LineCap| match cap {
        LineCap::Simple(1) => Cap::Square,
        LineCap::Simple(2) => Cap::Round,
        _ => Cap::Flat,
    };
    let cap = match pen.dash_cap {
        _ if dashes.is_empty() => match cap_of(&pen.start) {
            Cap::Flat => cap_of(&pen.end),
            cap => cap,
        },
        2 => Cap::Round,
        _ => Cap::Flat,
    };
    Stroke {
        paint,
        width,
        dashes,
        dash_offset: pen.dash_offset,
        cap,
        join: match pen.join {
            1 => Join::Bevel,
            2 => Join::Round,
            _ => Join::Miter,
        },
        miter_limit: pen.miter_limit.max(1.0),
        stretch: stretch.filter(|_| natural > least),
    }
}

/// A figure at the end of a line, in widths of the line.
fn shape_of(cap: &LineCap) -> Option<(Outline, bool, f64)> {
    let polygon = |points: &[(f64, f64)]| {
        Outline::polygon(
            &points
                .iter()
                .map(|(x, y)| Point::new(*x, *y))
                .collect::<Vec<_>>(),
            true,
        )
    };
    Some(match cap {
        LineCap::Shape {
            outline,
            is_filled,
            length,
        } => (outline.clone(), *is_filled, *length),
        // A triangle beyond the end.
        LineCap::Simple(3) => (polygon(&[(-0.5, 0.0), (0.5, 0.0), (0.0, 0.5)]), true, 0.0),
        LineCap::Simple(0x11) => {
            let side = std::f64::consts::FRAC_1_SQRT_2;
            (Outline::rectangle(-side, -side, side, side), true, 0.0)
        }
        LineCap::Simple(0x12) => (
            Outline::ellipse(crate::outline::Ellipse::within(-1.0, -1.0, 1.0, 1.0)),
            true,
            0.0,
        ),
        LineCap::Simple(0x13) => (
            polygon(&[(-1.0, 0.0), (0.0, -1.0), (1.0, 0.0), (0.0, 1.0)]),
            true,
            0.0,
        ),
        LineCap::Simple(0x14) => {
            let height = 3.0_f64.sqrt();
            (
                polygon(&[(-1.0, -height), (1.0, -height), (0.0, 0.0)]),
                true,
                height,
            )
        }
        LineCap::Simple(_) => return None,
    })
}

/// Cuts the ends of the lines of an outline under the figures that the pen has there. Gives the
/// figures that are filled, and those that are drawn with the line.
pub(super) fn line_ends(
    pen: &Pen,
    outline: &mut Outline,
    width: f64,
    out: &mut Output,
) -> [Outline; 2] {
    let mut shapes = [
        Outline {
            winding: true,
            ..Outline::default()
        },
        Outline::new(),
    ];
    let (start, end) = (shape_of(&pen.start), shape_of(&pen.end));
    if start.is_none() && end.is_none() {
        return shapes;
    }
    let commands = &mut outline.commands;
    let figures = commands
        .iter()
        .filter(|command| matches!(command, PathCommand::MoveTo(_)))
        .count();
    let size = [&start, &end]
        .iter()
        .filter_map(|shape| shape.as_ref())
        .map(|shape| shape.0.commands.len())
        .sum();
    if !out.has_points(figures.saturating_mul(size)) {
        return shapes;
    }
    let mut first = 0;
    while first < commands.len() {
        let length = commands[first + 1..]
            .iter()
            .position(|command| matches!(command, PathCommand::MoveTo(_)))
            .map_or(commands.len() - first, |length| length + 1);
        let figure = &mut commands[first..first + length];
        first += length;
        if figure.len() < 2
            || figure
                .iter()
                .any(|command| matches!(command, PathCommand::Close))
        {
            continue;
        }
        if let Some(shape) = &start {
            // The line goes the other way at its start.
            if let (Some(tip), Some(from)) = (end_of(&figure[0]), towards(&figure[1], true)) {
                let back = put(shape, from, tip, width, &mut shapes);
                if let (PathCommand::LineTo(_), Some(back)) = (&figure[1], back) {
                    figure[0] = PathCommand::MoveTo(back);
                }
            }
        }
        if let Some(shape) = &end {
            let last = figure.len() - 1;
            let before = towards(&figure[last], false).or(end_of(&figure[last - 1]));
            if let (Some(tip), Some(from)) = (end_of(&figure[last]), before) {
                let back = put(shape, from, tip, width, &mut shapes);
                if let (PathCommand::LineTo(_), Some(back)) = (&figure[last], back) {
                    figure[last] = PathCommand::LineTo(back);
                }
            }
        }
    }
    shapes
}

/// The point that a piece goes to at its start, or comes from at its end.
fn towards(command: &PathCommand, is_start: bool) -> Option<Point> {
    match command {
        PathCommand::CubicTo(a, b, _) => Some(if is_start { *a } else { *b }),
        PathCommand::LineTo(to) if is_start => Some(*to),
        _ => None,
    }
}

/// Puts a figure at the end of a line. Gives the point where the line may end under it.
fn put(
    (shape, is_filled, length): &(Outline, bool, f64),
    from: Point,
    tip: Point,
    width: f64,
    shapes: &mut [Outline; 2],
) -> Option<Point> {
    let (x, y) = (tip.x - from.x, tip.y - from.y);
    let distance = f64::hypot(x, y);
    if distance <= 0.0 {
        return None;
    }
    let (x, y) = (x / distance, y / distance);
    let matrix = Matrix::new(-y * width, x * width, x * width, y * width, tip.x, tip.y);
    shapes[usize::from(!is_filled)].append(&shape.transformed(matrix));
    let back = (length * width * 0.9).min(distance * 0.9);
    Some(Point::new(tip.x - x * back, tip.y - y * back))
}

/// How the repetition of a brush is meant for a gradient along one axis.
fn along_one_axis(repeat: Repeat) -> Repeat {
    match repeat {
        Repeat::FlipX | Repeat::FlipXY => Repeat::FlipX,
        Repeat::Once => Repeat::Once,
        Repeat::Tile | Repeat::FlipY => Repeat::Tile,
    }
}
