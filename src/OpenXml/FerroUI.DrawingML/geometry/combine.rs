//! Outlines made of others: what both cover, what one covers without the other, and so on.

use super::{PathCommand, PathFill, ShapePath};
use ferroui_geometry::Point;
use kurbo::{BezPath, PathEl};
use linesweeper::{binary_op, BinaryOp, FillRule};

/// How shapes become one shape, or several.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Merge {
    /// What any of the shapes covers.
    Union,
    /// What an odd number of the shapes covers: where two of them meet is a hole.
    Combine,
    /// Every part that the outlines cut out, each for itself.
    Fragment,
    /// What all the shapes cover.
    Intersect,
    /// What the first shape covers without the others.
    Subtract,
}

/// Merges the areas of shapes, whose outlines are all in the same coordinates. Each element of the
/// result is the outline of a shape; only [`Merge::Fragment`] gives more than one. It is empty when
/// nothing is left.
pub fn merge(shapes: &[&[ShapePath]], how: Merge) -> Vec<ShapePath> {
    let mut areas = shapes.iter().map(|paths| area_of(paths));
    let Some(first) = areas.next() else { return Vec::new() };
    let merged = match how {
        Merge::Union => vec![areas.fold(first, |one, two| combined(&one, &two, BinaryOp::Union))],
        Merge::Combine => vec![areas.fold(first, |one, two| combined(&one, &two, BinaryOp::Xor))],
        Merge::Intersect => vec![areas.fold(first, |one, two| combined(&one, &two, BinaryOp::Intersection))],
        Merge::Subtract => vec![areas.fold(first, |one, two| combined(&one, &two, BinaryOp::Difference))],
        Merge::Fragment => {
            let mut parts = vec![first];
            for mut rest in areas {
                let mut cut = Vec::new();
                for part in &parts {
                    cut.push(combined(part, &rest, BinaryOp::Intersection));
                    cut.push(combined(part, &rest, BinaryOp::Difference));
                    rest = combined(&rest, part, BinaryOp::Difference);
                }
                cut.push(rest);
                cut.retain(|part| !part.is_empty());
                parts = cut;
            }
            parts.iter().flat_map(islands).collect()
        }
    };
    merged.iter().map(to_shape_path).filter(|path| !path.commands.is_empty()).collect()
}

/// The area that the filled outlines of a shape cover together.
fn area_of(paths: &[ShapePath]) -> BezPath {
    let filled = paths.iter().filter(|path| path.fill != PathFill::None).map(closed);
    // A hole is a figure inside another one, whatever its direction, until the first operation.
    filled.map(|path| combined(&path, &BezPath::new(), BinaryOp::Union)).fold(BezPath::new(), |one, two| {
        if one.is_empty() {
            two
        } else {
            combined(&one, &two, BinaryOp::Union)
        }
    })
}

/// The outline for the crate that merges: every figure is closed.
fn closed(path: &ShapePath) -> BezPath {
    let point = |point: Point| kurbo::Point::new(point.x, point.y);
    let mut result = BezPath::new();
    let (mut is_open, mut start) = (false, Point::new(0.0, 0.0));
    for command in &path.commands {
        // After a close, the next figure goes on from where the last one began.
        if !is_open && matches!(command, PathCommand::LineTo(_) | PathCommand::CubicTo(..)) {
            result.move_to(point(start));
            is_open = true;
        }
        match *command {
            PathCommand::MoveTo(to) => {
                if is_open {
                    result.close_path();
                    is_open = false;
                }
                start = to;
            }
            PathCommand::LineTo(to) => result.line_to(point(to)),
            PathCommand::CubicTo(first, second, to) => result.curve_to(point(first), point(second), point(to)),
            PathCommand::Close if is_open => {
                result.close_path();
                is_open = false;
            }
            PathCommand::Close => {}
        }
    }
    if is_open {
        result.close_path();
    }
    result
}

fn contours(one: &BezPath, two: &BezPath, how: BinaryOp) -> Option<linesweeper::topology::Contours> {
    let is_finite = |path: &BezPath| path.control_box().is_finite();
    if !is_finite(one) || !is_finite(two) {
        return None;
    }
    // The sweep gives up on some outlines with a panic. Nothing is shared with it, so the shapes are
    // as they were, and the merge does nothing.
    std::panic::catch_unwind(|| binary_op(one, two, FillRule::EvenOdd, how)).ok()?.ok()
}

fn combined(one: &BezPath, two: &BezPath, how: BinaryOp) -> BezPath {
    let mut path = BezPath::new();
    for contour in contours(one, two, how).iter().flat_map(|contours| contours.contours()) {
        // Parts without a width are left where two outlines touch.
        if area(&contour.path) > 1.0e-3 {
            path.extend(contour.path.iter());
        }
    }
    path
}

fn area(path: &BezPath) -> f64 {
    kurbo::Shape::area(path).abs()
}

/// The parts of an area that do not touch each other, each with its holes.
fn islands(path: &BezPath) -> Vec<BezPath> {
    let Some(contours) = contours(path, &BezPath::new(), BinaryOp::Union) else { return vec![path.clone()] };
    let all: Vec<_> = contours.contours().collect();
    let island = |group: Vec<linesweeper::topology::ContourIdx>| {
        group.into_iter().flat_map(|index| all[index.0].path.iter()).collect::<BezPath>()
    };
    contours.grouped().into_iter().map(island).filter(|path| area(path) > 1.0e-3).collect()
}

/// The outline for a shape. Lines that go on in the same direction are one line.
fn to_shape_path(path: &BezPath) -> ShapePath {
    let point = |point: kurbo::Point| Point::new(point.x, point.y);
    let mut commands: Vec<PathCommand> = Vec::new();
    let end_of = |command: &PathCommand| match *command {
        PathCommand::MoveTo(to) | PathCommand::LineTo(to) | PathCommand::CubicTo(_, _, to) => Some(to),
        PathCommand::Close => None,
    };
    for element in path.elements() {
        match *element {
            PathEl::MoveTo(to) => commands.push(PathCommand::MoveTo(point(to))),
            PathEl::LineTo(to) => {
                let to = point(to);
                let count = commands.len();
                if let [.., before, PathCommand::LineTo(middle)] = &commands[..] {
                    let (before, middle) = (end_of(before), *middle);
                    if before.is_some_and(|before| is_straight(before, middle, to)) {
                        commands[count - 1] = PathCommand::LineTo(to);
                        continue;
                    }
                }
                commands.push(PathCommand::LineTo(to));
            }
            PathEl::QuadTo(control, to) => {
                let from = commands.last().and_then(end_of).unwrap_or_default();
                let (control, to) = (point(control), point(to));
                let third = |from: Point| {
                    Point::new(from.x + (control.x - from.x) * 2.0 / 3.0, from.y + (control.y - from.y) * 2.0 / 3.0)
                };
                commands.push(PathCommand::CubicTo(third(from), third(to), to));
            }
            PathEl::CurveTo(first, second, to) => {
                commands.push(PathCommand::CubicTo(point(first), point(second), point(to)));
            }
            PathEl::ClosePath => {
                // The close draws the last line itself.
                let start = commands.iter().rev().find_map(|command| match command {
                    PathCommand::MoveTo(start) => Some(*start),
                    _ => None,
                });
                if matches!(commands.last(), Some(PathCommand::LineTo(to)) if Some(*to) == start) {
                    commands.pop();
                }
                commands.push(PathCommand::Close);
            }
        }
    }
    ShapePath { commands, fill: PathFill::Normal, is_stroked: true, is_extrusion_allowed: true }
}

fn is_straight(from: Point, middle: Point, to: Point) -> bool {
    let (one, two) = ((middle.x - from.x, middle.y - from.y), (to.x - middle.x, to.y - middle.y));
    let length = one.0.hypot(one.1) * two.0.hypot(two.1);
    let (cross, along) = (one.0 * two.1 - one.1 * two.0, one.0 * two.0 + one.1 * two.1);
    along >= 0.0 && cross.abs() <= 1.0e-6 * length.max(1.0e-6)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::PresetShape;
    use ferroui_geometry::{Matrix, Rect};

    fn preset(name: &str, x: f64, y: f64, width: f64, height: f64) -> Vec<ShapePath> {
        let geometry = PresetShape::from_name(name).unwrap().definition().evaluate(width, height, &[]);
        geometry.paths.iter().map(|path| path.transformed(Matrix::create_translation(x, y))).collect()
    }

    fn area_of_result(path: &ShapePath) -> f64 {
        area(&combined(&closed(path), &BezPath::new(), BinaryOp::Union))
    }

    #[test]
    fn two_rectangles_are_merged_in_every_way() {
        let (one, two) = (preset("rect", 0.0, 0.0, 100.0, 100.0), preset("rect", 50.0, 50.0, 100.0, 100.0));
        let areas = |how| {
            let mut areas: Vec<f64> =
                merge(&[&one, &two], how).iter().map(|path| area_of_result(path).round()).collect();
            areas.sort_by(f64::total_cmp);
            areas
        };
        assert_eq!(areas(Merge::Union), [17_500.0]);
        assert_eq!(areas(Merge::Combine), [15_000.0]);
        assert_eq!(areas(Merge::Intersect), [2_500.0]);
        assert_eq!(areas(Merge::Subtract), [7_500.0]);
        assert_eq!(areas(Merge::Fragment), [2_500.0, 7_500.0, 7_500.0]);
        let union = &merge(&[&one, &two], Merge::Union)[0];
        assert_eq!(union.bounds(), Some(Rect::new(0.0, 0.0, 150.0, 150.0)));
        // Eight corners: a start, seven lines and the close.
        assert_eq!(union.commands.len(), 9, "{:?}", union.commands);
    }

    #[test]
    fn curves_stay_curves() {
        let (one, two) = (preset("ellipse", 0.0, 0.0, 200.0, 100.0), preset("rect", 100.0, -50.0, 200.0, 200.0));
        let half = &merge(&[&one, &two], Merge::Subtract)[0];
        assert!((area_of_result(half) - std::f64::consts::PI * 100.0 * 50.0 / 2.0).abs() < 5.0);
        let curves = half.commands.iter().filter(|command| matches!(command, PathCommand::CubicTo(..))).count();
        assert!((2..12).contains(&curves), "{curves}");
    }

    #[test]
    fn shapes_without_a_common_part_have_no_intersection() {
        let (one, two) = (preset("rect", 0.0, 0.0, 10.0, 10.0), preset("ellipse", 50.0, 0.0, 10.0, 10.0));
        assert!(merge(&[&one, &two], Merge::Intersect).is_empty());
        assert_eq!(merge(&[&one, &two], Merge::Union).len(), 1);
        assert_eq!(merge(&[&one, &two], Merge::Fragment).len(), 2);
        assert!(merge(&[&one, &one], Merge::Subtract).is_empty());
        assert!(merge(&[], Merge::Union).is_empty());
    }

    /// No pair of shapes may end in a panic, and the areas have to add up.
    #[test]
    fn every_shape_can_be_merged() {
        let other = preset("star5", 40.0, 30.0, 110.0, 90.0);
        let star = area_of_result(&merge(&[&other], Merge::Union)[0]);
        for shape in PresetShape::all().filter(|shape| !shape.is_connector()) {
            let one = preset(shape.name(), 0.0, 0.0, 120.0, 80.0);
            let area = |how| merge(&[&one, &other], how).iter().map(area_of_result).sum::<f64>();
            let whole: f64 = merge(&[&one], Merge::Union).iter().map(area_of_result).sum();
            let (union, common) = (area(Merge::Union), area(Merge::Intersect));
            assert!((union + common - whole - star).abs() < 1.0, "{}: {union} {common} {whole}", shape.name());
            assert!((area(Merge::Fragment) - union).abs() < 1.0, "{}", shape.name());
        }
    }
}
