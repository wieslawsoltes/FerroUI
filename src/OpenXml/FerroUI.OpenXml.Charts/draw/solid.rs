//! Solids and how they are seen: what the charts with depth are made of.

use super::{paths, Canvas};
use ferroui_drawingml::color::Rgba;
use ferroui_drawingml::drawing::{solid_brush, Scene};
use ferroui_drawingml::geometry::ShapePath;
use ferroui_geometry::{Point, Rect, Size};

/// A place in a chart with depth: to the right, upward, and away from who looks at it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Place {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Place {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
}

/// How a box is seen, and where on the screen it is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct View {
    /// The size of the box in the units of the places in it.
    pub size: Place,
    /// In radians.
    elevation: f64,
    turn: f64,
    has_right_angles: bool,
    /// The distance of the eye, if it is not infinitely far away.
    distance: Option<f64>,
    scale: f64,
    offset: Point,
}

impl View {
    pub fn new(size: Place, elevation: f64, turn: f64, has_right_angles: bool, perspective: f64) -> Self {
        let radius = f64::hypot(f64::hypot(size.x, size.y), size.z) / 2.0;
        // The number of the file is twice the angle.
        let half = (perspective / 4.0).to_radians();
        Self {
            size,
            elevation: elevation.to_radians(),
            turn: turn.to_radians(),
            has_right_angles,
            distance: (!has_right_angles && half > 1e-3).then(|| radius / half.tan() + radius),
            scale: 1.0,
            offset: Point::new(0.0, 0.0),
        }
    }

    fn raw(&self, place: Place) -> Point {
        let (x, y, z) = (place.x - self.size.x / 2.0, place.y - self.size.y / 2.0, place.z - self.size.z / 2.0);
        if self.has_right_angles {
            return Point::new(x + z * self.turn.sin(), -(y + z * self.elevation.sin()));
        }
        let (sin, cos) = self.turn.sin_cos();
        let (x, z) = (x * cos + z * sin, z * cos - x * sin);
        let (sin, cos) = self.elevation.sin_cos();
        let (y, z) = (y * cos + z * sin, z * cos - y * sin);
        let scale = self.distance.map_or(1.0, |distance| distance / (distance + z).max(distance * 0.05));
        Point::new(x * scale, -y * scale)
    }

    /// Where a place is on the screen.
    pub fn at(&self, place: Place) -> Point {
        let raw = self.raw(place);
        Point::new(raw.x * self.scale + self.offset.x, raw.y * self.scale + self.offset.y)
    }

    fn raw_bounds(&self) -> Rect {
        let Place { x, y, z } = self.size;
        let corners: Vec<Point> = [0.0, x]
            .into_iter()
            .flat_map(|x| [0.0, y].map(|y| [0.0, z].map(|z| Place::new(x, y, z))))
            .flatten()
            .map(|place| self.raw(place))
            .collect();
        super::bounds_of(&corners).unwrap_or_default()
    }

    /// The size of the box on the screen before it is fitted.
    pub fn extent(&self) -> Size {
        self.raw_bounds().size()
    }

    /// Makes the box as large as an area has room for.
    pub fn fitted(mut self, area: Rect) -> Self {
        let bounds = self.raw_bounds();
        self.scale = (area.width / bounds.width.max(1e-9)).min(area.height / bounds.height.max(1e-9));
        let (from, to) = (bounds.center(), area.center());
        self.offset = Point::new(to.x - from.x * self.scale, to.y - from.y * self.scale);
        self
    }

    /// The side wall is the one at the end of the horizontal axis.
    pub fn has_wall_at_end(&self) -> bool {
        self.turn.sin() < 0.0
    }

    /// The back wall is where the depth begins, when the box is seen from behind.
    pub fn is_from_behind(&self) -> bool {
        !self.has_right_angles && self.turn.cos() < 0.0
    }

    pub fn is_from_below(&self) -> bool {
        self.elevation < 0.0
    }

    pub fn points(&self, places: &[Place]) -> Vec<Point> {
        places.iter().map(|place| self.at(*place)).collect()
    }

    /// Whether a face is seen from its outside. Its corners go around clockwise there.
    pub fn is_visible(&self, corners: &[Point]) -> bool {
        area_of(corners) > 1e-6
    }
}

/// Twice the area in corners that go around clockwise on the screen; negative the other way.
fn area_of(corners: &[Point]) -> f64 {
    let pairs = corners.iter().zip(corners.iter().cycle().skip(1));
    pairs.map(|(a, b)| a.x * b.y - b.x * a.y).sum()
}

/// The outline around points.
pub(crate) fn hull(points: &[Point]) -> Vec<Point> {
    let mut points = points.to_vec();
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let cross = |o: Point, a: Point, b: Point| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let chain = |points: &mut dyn Iterator<Item = Point>| {
        let mut chain: Vec<Point> = Vec::new();
        for point in points {
            while chain.len() > 1 && cross(chain[chain.len() - 2], chain[chain.len() - 1], point) <= 0.0 {
                chain.pop();
            }
            chain.push(point);
        }
        chain.pop();
        chain
    };
    let mut outline = chain(&mut points.iter().copied());
    outline.extend(chain(&mut points.iter().rev().copied()));
    outline
}

/// Makes a form darker, from 0 to 1.
pub(crate) fn shade(canvas: &Canvas<'_>, scene: &mut Scene, path: &ShapePath, amount: f64) {
    if amount > 0.0 {
        let brush = solid_brush(Rgba { alpha: amount, ..Rgba::BLACK });
        scene.geometry(&path.to_geometry(canvas.painter.render), Some(brush), None);
    }
}

/// How dark the sides of a solid are.
pub(crate) const SIDE: f64 = 0.32;
pub(crate) const TOP: f64 = 0.16;

/// The corners of the six faces of a box, each clockwise from outside, and how dark they are.
pub(crate) fn box_faces(from: Place, to: Place) -> [([Place; 4], f64); 6] {
    let at = |x: bool, y: bool, z: bool| {
        Place::new(if x { to.x } else { from.x }, if y { to.y } else { from.y }, if z { to.z } else { from.z })
    };
    let (o, i) = (false, true);
    [
        // Back, left, bottom, right, top, front.
        ([at(i, i, i), at(o, i, i), at(o, o, i), at(i, o, i)], SIDE),
        ([at(o, i, i), at(o, i, o), at(o, o, o), at(o, o, i)], SIDE),
        ([at(o, o, o), at(i, o, o), at(i, o, i), at(o, o, i)], SIDE),
        ([at(i, i, o), at(i, i, i), at(i, o, i), at(i, o, o)], SIDE),
        ([at(o, i, i), at(i, i, i), at(i, i, o), at(o, i, o)], TOP),
        ([at(o, i, o), at(i, i, o), at(i, o, o), at(o, o, o)], 0.0),
    ]
}

pub(crate) fn polygon(points: &[Point]) -> ShapePath {
    paths::polyline(points, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_faces_of_a_box_are_seen() {
        let size = Place::new(4.0, 3.0, 2.0);
        for (elevation, turn, right_angles, expected) in [
            (15.0, 20.0, false, [false, false, false, true, true, true]),
            (15.0, 20.0, true, [false, false, false, true, true, true]),
            (-15.0, 200.0, false, [true, true, true, false, false, false]),
        ] {
            let view = View::new(size, elevation, turn, right_angles, 30.0).fitted(Rect::new(10.0, 20.0, 300.0, 200.0));
            let faces = box_faces(Place::default(), size);
            assert_eq!(faces.map(|(corners, _)| view.is_visible(&view.points(&corners))), expected, "{turn}");
        }
    }

    #[test]
    fn a_box_fills_its_area() {
        let size = Place::new(4.0, 3.0, 2.0);
        let area = Rect::new(10.0, 20.0, 300.0, 200.0);
        let view = View::new(size, 15.0, 20.0, false, 30.0).fitted(area);
        let bounds = hull(&box_faces(Place::default(), size).iter().flat_map(|(face, _)| view.points(face)).collect::<Vec<_>>());
        let bounds = super::super::bounds_of(&bounds).unwrap();
        assert!((bounds.height - 200.0).abs() < 1e-6 || (bounds.width - 300.0).abs() < 1e-6);
        assert!((bounds.center().x - area.center().x).abs() < 1e-6);
    }
}
