//! The sides of a shape that has a depth, and its bevelled edge: flat surfaces along the outline,
//! each with the color that the light gives it.

use super::light::{normalized, Vector};
use super::paint::solid_brush;
use super::scene::Scene;
use crate::color::Rgba;
use crate::geometry::{build_geometry, PathCommand, PathFill, ShapePath};
use crate::three_d::BevelKind;
use ferroui_geometry::{Matrix, Point};
use ferroui_rendering_contracts::platform::IPlatformRenderInterface;

/// A closed line around a part of a shape or around a hole in it.
struct Figure {
    points: Vec<Point>,
    /// The direction out of the shape at the line from each point to the next one.
    outward: Vec<Point>,
    /// 1 when the line goes clockwise around the inside of the shape, else -1.
    direction: f64,
}

/// The closed lines of an outline, with curves as short straight lines.
pub(super) struct Solid {
    figures: Vec<Figure>,
}

/// How the sides of a solid are seen.
pub(super) struct Sides<'a> {
    /// Where the camera sees the face and the back.
    pub(super) face: Matrix,
    pub(super) back: Matrix,
    pub(super) depth: f64,
    /// The direction to the viewer, in the axes of the shape.
    pub(super) view: Vector,
    /// Whether the viewer sees the back and not the face.
    pub(super) is_back_seen: bool,
    /// The color of a surface with a direction, and whether it is a part of a curved one.
    pub(super) color: &'a dyn Fn(Vector, bool) -> Rgba,
}

/// Two lines that meet at less than this angle are parts of a curve, without an edge between them.
const SMOOTH: f64 = 0.45;

fn minus(a: Point, b: Point) -> Point {
    Point::new(a.x - b.x, a.y - b.y)
}

fn along(from: Point, to: Point, t: f64) -> Point {
    Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t)
}

fn cross(a: Point, b: Point) -> f64 {
    a.x * b.y - a.y * b.x
}

fn angle_between(a: Point, b: Point) -> f64 {
    cross(a, b).atan2(a.x * b.x + a.y * b.y).abs()
}

fn unit(a: Point) -> Point {
    let length = f64::hypot(a.x, a.y).max(1e-12);
    Point::new(a.x / length, a.y / length)
}

/// Twice the area inside a line, positive when it goes clockwise.
fn area(points: &[Point]) -> f64 {
    points.iter().zip(points.iter().cycle().skip(1)).map(|(a, b)| cross(*a, *b)).sum()
}

fn contains(points: &[Point], point: Point) -> bool {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .filter(|(a, b)| {
            (a.y > point.y) != (b.y > point.y) && point.x < a.x + (point.y - a.y) / (b.y - a.y) * (b.x - a.x)
        })
        .count()
        % 2
        == 1
}

/// The closed lines of a path.
fn lines(path: &ShapePath, curve_step: f64, lines: &mut Vec<Vec<Point>>) {
    let mut points: Vec<Point> = Vec::new();
    let mut finish = |points: &mut Vec<Point>| {
        let mut line = std::mem::take(points);
        line.dedup_by(|a, b| f64::hypot(a.x - b.x, a.y - b.y) < 1e-3);
        while line.len() > 1
            && f64::hypot(line[0].x - line[line.len() - 1].x, line[0].y - line[line.len() - 1].y) < 1e-3
        {
            line.pop();
        }
        if line.len() > 2 && area(&line).abs() > 1e-6 {
            lines.push(line);
        }
    };
    let mut start = Point::default();
    for command in &path.commands {
        match *command {
            PathCommand::MoveTo(to) => {
                finish(&mut points);
                start = to;
            }
            PathCommand::LineTo(to) => {
                if points.is_empty() {
                    points.push(start);
                }
                points.push(to);
            }
            PathCommand::CubicTo(first, second, end) => {
                if points.is_empty() {
                    points.push(start);
                }
                let from = points[points.len() - 1];
                let (a, b, c) = (minus(first, from), minus(second, first), minus(end, second));
                let turn = angle_between(a, b) + angle_between(b, c);
                let steps = (turn / curve_step).ceil().clamp(1.0, 64.0) as u32;
                for step in 1..=steps {
                    let t = f64::from(step) / f64::from(steps);
                    let (p, q, r) = (along(from, first, t), along(first, second, t), along(second, end, t));
                    points.push(along(along(p, q, t), along(q, r, t), t));
                }
            }
            PathCommand::Close => finish(&mut points),
        }
    }
    finish(&mut points);
}

/// A flat surface of the sides, as the camera sees it.
struct Side {
    corners: [Point; 4],
    distance: f64,
    color: Rgba,
}

impl Solid {
    /// The solid of the filled parts of an outline. `curve_step` is the angle that a curve turns by
    /// between two of its lines.
    pub(super) fn new<'a>(paths: impl IntoIterator<Item = &'a ShapePath>, curve_step: f64) -> Self {
        let mut all = Vec::new();
        for path in paths {
            if path.fill != PathFill::None && path.is_extrusion_allowed {
                lines(path, curve_step, &mut all);
            }
        }
        let figures = (0..all.len())
            .map(|index| {
                let points = &all[index];
                let middle = along(points[0], points[1], 0.5);
                let others = all.iter().enumerate().filter(|(other, _)| *other != index);
                let is_hole = others.filter(|(_, other)| contains(other, middle)).count() % 2 == 1;
                let direction = if (area(points) > 0.0) == is_hole { -1.0 } else { 1.0 };
                let outward = points
                    .iter()
                    .zip(points.iter().cycle().skip(1))
                    .map(|(a, b)| {
                        let line = unit(minus(*b, *a));
                        Point::new(line.y * direction, -line.x * direction)
                    })
                    .collect();
                Figure { points: points.clone(), outward, direction }
            })
            .collect();
        Self { figures }
    }

    /// Draws the sides between the face of a shape and its back.
    pub(super) fn draw_sides(&self, scene: &mut Scene, render: &dyn IPlatformRenderInterface, seen: &Sides<'_>) {
        let mut sides = Vec::new();
        for figure in &self.figures {
            let count = figure.points.len();
            let (front, rear): (Vec<Point>, Vec<Point>) =
                figure.points.iter().map(|point| (*point * seen.face, *point * seen.back)).unzip();
            let is_seen: Vec<bool> = (0..count)
                .map(|index| {
                    let next = (index + 1) % count;
                    area(&[front[next], front[index], rear[index], rear[next]]) * figure.direction > 1e-9
                })
                .collect();
            let is_smooth = |index: usize, other: usize| {
                is_seen[other] && angle_between(figure.outward[index], figure.outward[other]) < SMOOTH
            };
            for index in (0..count).filter(|index| is_seen[*index]) {
                let next = (index + 1) % count;
                let mut corners = [front[index], front[next], rear[next], rear[index]];
                // Surfaces that meet reach a little under each other and under the face, so that
                // nothing shines through between them.
                let reach = |from: Point, to: Point, points: &mut [Point]| {
                    let way = unit(minus(to, from));
                    for point in points {
                        *point = Point::new(point.x + way.x * 0.5, point.y + way.y * 0.5);
                    }
                };
                if is_smooth(index, (index + count - 1) % count) {
                    reach(front[next], front[index], &mut corners[0..1]);
                    reach(rear[next], rear[index], &mut corners[3..4]);
                }
                if is_smooth(index, next) {
                    reach(front[index], front[next], &mut corners[1..2]);
                    reach(rear[index], rear[next], &mut corners[2..3]);
                }
                if seen.is_back_seen {
                    reach(front[index], rear[index], &mut corners[2..4]);
                } else {
                    reach(rear[index], front[index], &mut corners[0..2]);
                }
                let middle = along(figure.points[index], figure.points[next], 0.5);
                let [x, y, z] = seen.view;
                let distance = z * seen.depth / 2.0 - x * middle.x - y * middle.y;
                let normal = [figure.outward[index].x, figure.outward[index].y, 0.0];
                let is_curved = is_smooth(index, (index + count - 1) % count) || is_smooth(index, next);
                sides.push(Side { corners, distance, color: (seen.color)(normal, is_curved) });
            }
        }
        sides.sort_by(|a, b| b.distance.total_cmp(&a.distance));
        for side in &sides {
            let geometry = build_geometry(render, [&ShapePath::polygon(side.corners)], true);
            scene.geometry(&geometry, Some(solid_brush(side.color)), None);
        }
    }

    /// The edges of the solid as open lines: of the face, of the back and between them.
    pub(super) fn wires(&self, face: Matrix, back: Matrix) -> ShapePath {
        let mut commands = Vec::new();
        for Figure { points, outward, .. } in &self.figures {
            for matrix in [face, back] {
                commands.extend(ShapePath::polygon(points.iter().map(|point| *point * matrix)).commands);
            }
            for (index, point) in points.iter().enumerate() {
                let before = outward[(index + outward.len() - 1) % outward.len()];
                if angle_between(before, outward[index]) >= SMOOTH {
                    commands.extend([PathCommand::MoveTo(*point * face), PathCommand::LineTo(*point * back)]);
                }
            }
        }
        ShapePath { commands, fill: PathFill::None, is_stroked: true, ..ShapePath::default() }
    }

    /// Draws the surfaces of a bevelled edge with what `cover` gives for the direction of each one:
    /// the color that is laid over the face. `bend` shows the perspective. `false` when the edge is too wide for the outline.
    pub(super) fn draw_bevel(
        &self,
        scene: &mut Scene,
        render: &dyn IPlatformRenderInterface,
        (kind, width, height): (BevelKind, f64, f64),
        bend: Matrix,
        cover: &dyn Fn(Vector) -> Rgba,
    ) -> bool {
        // How far each corner moves when the outline moves inward by 1.
        let inward: Vec<Vec<Point>> = self
            .figures
            .iter()
            .map(|Figure { outward, .. }| {
                (0..outward.len())
                    .map(|index| {
                        let (a, b) = (outward[(index + outward.len() - 1) % outward.len()], outward[index]);
                        let length = (1.0 + a.x * b.x + a.y * b.y).max(0.1);
                        Point::new(-(a.x + b.x) / length, -(a.y + b.y) / length)
                    })
                    .collect()
            })
            .collect();
        let moved = |figure: usize, index: usize, distance: f64| {
            let (point, way) = (self.figures[figure].points[index], inward[figure][index]);
            Point::new(point.x + way.x * distance, point.y + way.y * distance)
        };
        let keeps_lines = self.figures.iter().enumerate().all(|(figure, Figure { points, .. })| {
            (0..points.len()).all(|index| {
                let next = (index + 1) % points.len();
                let (line, inner) = (
                    minus(points[next], points[index]),
                    minus(moved(figure, next, width), moved(figure, index, width)),
                );
                line.x * inner.x + line.y * inner.y >= -1e-9
            })
        });
        if !keeps_lines {
            return false;
        }
        let rings = ring_count(kind);
        for ring in 0..rings {
            let (from, to) = (f64::from(ring) / f64::from(rings), f64::from(ring + 1) / f64::from(rings));
            let slope = (profile(kind, to) - profile(kind, from)) * height / ((to - from) * width);
            for (number, Figure { outward, .. }) in self.figures.iter().enumerate() {
                for (index, out) in outward.iter().enumerate() {
                    let color = cover(normalized([out.x * slope, out.y * slope, 1.0]));
                    if color.alpha < 0.004 {
                        continue;
                    }
                    let next = (index + 1) % outward.len();
                    let corners = [(index, from), (next, from), (next, to), (index, to)]
                        .map(|(index, t)| moved(number, index, t * width) * bend);
                    let geometry = build_geometry(render, [&ShapePath::polygon(corners)], true);
                    scene.geometry(&geometry, Some(solid_brush(color)), None);
                }
            }
        }
        true
    }
}

/// How many flat surfaces stand for the profile of a bevel.
fn ring_count(kind: BevelKind) -> u32 {
    match kind {
        BevelKind::Angle => 1,
        BevelKind::Circle | BevelKind::SoftRound | BevelKind::Slope | BevelKind::RelaxedInset => 5,
        _ => 10,
    }
}

/// The height of a bevel, from 0 at the outline to 1, at a part of its width.
fn profile(kind: BevelKind, t: f64) -> f64 {
    let circle = |t: f64| (1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(2)).sqrt();
    let smooth = |t: f64| t * t * (3.0 - 2.0 * t);
    let line = |points: &[(f64, f64)]| {
        let after = points.iter().position(|point| point.0 >= t).unwrap_or(points.len() - 1).max(1);
        let ((x0, y0), (x1, y1)) = (points[after - 1], points[after]);
        y0 + (y1 - y0) * ((t - x0) / (x1 - x0)).clamp(0.0, 1.0)
    };
    match kind {
        BevelKind::Circle => circle(t),
        BevelKind::SoftRound => (t * std::f64::consts::FRAC_PI_2).sin(),
        BevelKind::Slope | BevelKind::RelaxedInset => smooth(t),
        BevelKind::Angle => t,
        BevelKind::CoolSlant => line(&[(0.0, 0.0), (0.7, 0.9), (1.0, 1.0)]),
        BevelKind::HardEdge => line(&[(0.0, 0.0), (0.1, 0.5), (1.0, 1.0)]),
        BevelKind::Cross => 0.5 * circle(t / 0.4) + 0.5 * circle((t - 0.6) / 0.4),
        BevelKind::Convex => 0.5 * (t / 0.4).min(1.0) + 0.5 * circle((t - 0.4) / 0.6),
        BevelKind::Divot => line(&[(0.0, 0.0), (0.2, 0.8), (0.4, 1.0), (0.7, 0.6), (1.0, 1.0)]),
        BevelKind::Riblet => line(&[(0.0, 0.0), (0.3, 1.0), (0.5, 0.5), (0.7, 1.0), (1.0, 1.0)]),
        BevelKind::ArtDeco => {
            line(&[(0.0, 0.0), (0.1, 0.3), (0.4, 0.3), (0.5, 0.65), (0.8, 0.65), (0.9, 1.0), (1.0, 1.0)])
        }
    }
}
