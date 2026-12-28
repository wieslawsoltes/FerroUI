use crate::media::{IPen, PenLineCap};
use crate::{Point, Rect};

/// Helper for computing stroked line bounding rectangles.
pub struct LineBoundsHelper;

/// The sine and the cosine of the angle of a line.
type Direction = (f64, f64);

impl LineBoundsHelper {
    pub fn calculate_opp_side(angle: f64, hyp: f64) -> f64 {
        angle.sin() * hyp
    }

    pub fn calculate_adj_side(angle: f64, hyp: f64) -> f64 {
        angle.cos() * hyp
    }

    /// The direction from `p1` to `p2`: that of the x axis where they are the same point. The angle itself is not needed for it (upstream
    /// takes it with `atan2`, and both numbers from it, which for a vertical line leaves a cosine of 6e-17).
    fn direction(p1: Point, p2: Point) -> Direction {
        let (x_diff, y_diff) = (p2.x - p1.x, p2.y - p1.y);
        let squared = x_diff * x_diff + y_diff * y_diff;
        if squared.is_normal() {
            let length = squared.sqrt();
            (y_diff / length, x_diff / length)
        } else {
            // No length, or one whose square is no number to divide by.
            y_diff.atan2(x_diff).sin_cos()
        }
    }

    fn translate_points_along_tangent(p1: Point, p2: Point, (sin, cos): Direction, distance: f64) -> (Point, Point) {
        let x_diff = sin * distance;
        let y_diff = cos * distance;

        let c1 = Point::new(p1.x + x_diff, p1.y - y_diff);
        let c2 = Point::new(p1.x - x_diff, p1.y + y_diff);
        let c3 = Point::new(p2.x + x_diff, p2.y - y_diff);
        let c4 = Point::new(p2.x - x_diff, p2.y + y_diff);

        let min_x = c1.x.min(c2.x.min(c3.x.min(c4.x)));
        let min_y = c1.y.min(c2.y.min(c3.y.min(c4.y)));
        let max_x = c1.x.max(c2.x.max(c3.x.max(c4.x)));
        let max_y = c1.y.max(c2.y.max(c3.y.max(c4.y)));

        (Point::new(min_x, min_y), Point::new(max_x, max_y))
    }

    fn calculate_bounds_along(p1: Point, p2: Point, thickness: f64, direction: Direction) -> Rect {
        let pts = Self::translate_points_along_tangent(p1, p2, direction, thickness / 2.0);
        Rect::from_points(pts.0, pts.1)
    }

    /// The bounds of a line stroked with a pen.
    pub fn calculate_bounds(p1: Point, p2: Point, p: &dyn IPen) -> Rect {
        Self::calculate_bounds_of(p1, p2, p.thickness(), p.line_cap())
    }

    fn calculate_bounds_of(p1: Point, p2: Point, thickness: f64, cap: PenLineCap) -> Rect {
        let direction = Self::direction(p1, p2);

        if cap != PenLineCap::Flat {
            // A quarter turn back.
            let (sin, cos) = direction;
            let pts = Self::translate_points_along_tangent(p1, p2, (-cos, sin), thickness / 2.0);
            Self::calculate_bounds_along(pts.0, pts.1, thickness, direction)
        } else {
            Self::calculate_bounds_along(p1, p2, thickness, direction)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bounds from the angle, as upstream has them.
    fn bounds_by_angle(p1: Point, p2: Point, thickness: f64, cap: PenLineCap) -> Rect {
        let along = |p1: Point, p2: Point, angle: f64| {
            LineBoundsHelper::translate_points_along_tangent(p1, p2, (angle.sin(), angle.cos()), thickness / 2.0)
        };
        let radians = (p2.y - p1.y).atan2(p2.x - p1.x);
        let (p1, p2) = if cap != PenLineCap::Flat { along(p1, p2, radians - std::f64::consts::PI / 2.0) } else { (p1, p2) };
        let pts = along(p1, p2, radians);
        Rect::from_points(pts.0, pts.1)
    }

    /// The same but for the last bits of the numbers.
    fn are_close(a: Rect, b: Rect) -> bool {
        [(a.x, b.x), (a.y, b.y), (a.width, b.width), (a.height, b.height)]
            .into_iter()
            .all(|(a, b)| a == b || (a - b).abs() < 1e-9 || (a.is_nan() && b.is_nan()))
    }

    const CAPS: [PenLineCap; 3] = [PenLineCap::Flat, PenLineCap::Round, PenLineCap::Square];

    #[test]
    fn the_bounds_of_a_line_are_those_from_its_angle() {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut number = |limit: f64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            ((state >> 11) as f64 / (1_u64 << 53) as f64 * 2.0 - 1.0) * limit
        };
        for round in 0..30_000 {
            // Far away, near, and next to nothing apart.
            let limit = [4000.0, 40.0, 1e-3][round % 3];
            let p1 = Point::new(number(4000.0), number(4000.0));
            let p2 = Point::new(p1.x + number(limit), p1.y + number(limit));
            let thickness = number(20.0).abs();
            for cap in CAPS {
                let bounds = LineBoundsHelper::calculate_bounds_of(p1, p2, thickness, cap);
                let expected = bounds_by_angle(p1, p2, thickness, cap);
                assert!(are_close(bounds, expected), "{p1:?} {p2:?} {thickness} {cap:?}: {bounds:?} instead of {expected:?}");
            }
        }
    }

    /// Where the angle has no exact number the bounds have one: a vertical line reaches no further than its ends.
    #[test]
    fn the_bounds_of_a_line_along_an_axis_are_exact() {
        let from = Point::new(10.0, 20.0);
        for (to, flat, square) in [
            (Point::new(10.0, 50.0), Rect::new(8.0, 20.0, 4.0, 30.0), Rect::new(8.0, 18.0, 4.0, 34.0)),
            (Point::new(10.0, -10.0), Rect::new(8.0, -10.0, 4.0, 30.0), Rect::new(8.0, -12.0, 4.0, 34.0)),
            (Point::new(40.0, 20.0), Rect::new(10.0, 18.0, 30.0, 4.0), Rect::new(8.0, 18.0, 34.0, 4.0)),
            (Point::new(-20.0, 20.0), Rect::new(-20.0, 18.0, 30.0, 4.0), Rect::new(-22.0, 18.0, 34.0, 4.0)),
        ] {
            assert_eq!(flat, LineBoundsHelper::calculate_bounds_of(from, to, 4.0, PenLineCap::Flat), "{to:?}");
            assert_eq!(square, LineBoundsHelper::calculate_bounds_of(from, to, 4.0, PenLineCap::Square), "{to:?}");
        }
    }

    /// Lines without a length, or of one whose square is no number, have the bounds they had.
    #[test]
    fn the_bounds_of_a_line_without_a_usable_length_are_those_from_its_angle() {
        for to in [(3.0, 4.0), (3.0 + 1e-15, 4.0), (1e200, 4.0), (-1e200, 1e200), (f64::INFINITY, 4.0), (3.0, f64::NEG_INFINITY)] {
            for cap in CAPS {
                let (p1, p2) = (Point::new(3.0, 4.0), Point::new(to.0, to.1));
                let (bounds, expected) =
                    (LineBoundsHelper::calculate_bounds_of(p1, p2, 2.0, cap), bounds_by_angle(p1, p2, 2.0, cap));
                assert!(are_close(bounds, expected), "{to:?} {cap:?}: {bounds:?} instead of {expected:?}");
            }
        }
    }
}
