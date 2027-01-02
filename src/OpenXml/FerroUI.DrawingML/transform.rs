//! Where a shape is: its rectangle, its rotation and its flips, and the coordinates of a group
//! (ECMA-376 Part 1, 20.1.7).

use crate::xml::{a, ElementExt};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_openxml::units::{emu_to_pixels, pixels_to_emu};
use ferroui_openxml::{Element, Ns};

/// A rectangle in EMU.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct EmuRect {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

impl EmuRect {
    pub const fn new(x: i64, y: i64, width: i64, height: i64) -> Self {
        Self { x, y, width, height }
    }

    pub fn from_pixels(rect: Rect) -> Self {
        Self::new(pixels_to_emu(rect.x), pixels_to_emu(rect.y), pixels_to_emu(rect.width), pixels_to_emu(rect.height))
    }

    /// The rectangle in device-independent pixels, which everything is drawn in.
    pub fn to_pixels(self) -> Rect {
        Rect::new(emu_to_pixels(self.x), emu_to_pixels(self.y), emu_to_pixels(self.width), emu_to_pixels(self.height))
    }
}

/// `a:xfrm` and `p:xfrm`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Transform2D {
    /// The rectangle before the rotation, which is about its centre.
    pub bounds: EmuRect,
    /// Clockwise, in 60,000ths of a degree.
    pub rotation: i32,
    pub flips_horizontally: bool,
    pub flips_vertically: bool,
    /// The coordinates of the children of a group, which `bounds` shows.
    pub children: Option<EmuRect>,
}

impl Transform2D {
    pub fn new(bounds: EmuRect) -> Self {
        Self { bounds, ..Self::default() }
    }

    pub fn read(element: &Element) -> Self {
        let rect = |offset, extent| {
            let point = element.child_local(offset);
            let size = element.child_local(extent);
            let value = |element: Option<&Element>, name| element.and_then(|element| element.emu(name));
            (point.is_some() || size.is_some()).then(|| {
                EmuRect::new(
                    value(point, "x").unwrap_or(0),
                    value(point, "y").unwrap_or(0),
                    value(size, "cx").unwrap_or(0),
                    value(size, "cy").unwrap_or(0),
                )
            })
        };
        Self {
            bounds: rect("off", "ext").unwrap_or_default(),
            rotation: element.int("rot").unwrap_or(0),
            flips_horizontally: element.flag("flipH").unwrap_or(false),
            flips_vertically: element.flag("flipV").unwrap_or(false),
            children: rect("chOff", "chExt"),
        }
    }

    pub fn write(&self, ns: Ns) -> Element {
        let mut element = Element::new(ns, "xfrm");
        element.put("rot", (self.rotation != 0).then_some(self.rotation));
        element.put_flag("flipH", self.flips_horizontally.then_some(true));
        element.put_flag("flipV", self.flips_vertically.then_some(true));
        let mut rect = |offset: &str, extent: &str, rect: EmuRect| {
            element.push(a(offset).with_attr("x", rect.x.to_string()).with_attr("y", rect.y.to_string()));
            element.push(a(extent).with_attr("cx", rect.width.to_string()).with_attr("cy", rect.height.to_string()));
        };
        rect("off", "ext", self.bounds);
        if let Some(children) = self.children {
            rect("chOff", "chExt", children);
        }
        element
    }

    pub fn rotation_degrees(&self) -> f64 {
        f64::from(self.rotation) / 60_000.0
    }

    /// Sets the rotation, brought to 0 up to 360 degrees.
    pub fn set_rotation_degrees(&mut self, degrees: f64) {
        self.rotation = (degrees.rem_euclid(360.0) * 60_000.0).round() as i32 % 21_600_000;
    }

    pub fn size(&self) -> Size {
        Size::new(emu_to_pixels(self.bounds.width), emu_to_pixels(self.bounds.height))
    }

    /// From the coordinates of the shape, whose top left corner is 0, 0, to those it is in, in
    /// device-independent pixels.
    pub fn matrix(&self) -> Matrix {
        let rect = self.bounds.to_pixels();
        let (half_width, half_height) = (rect.width / 2.0, rect.height / 2.0);
        let mut matrix = Matrix::create_translation(rect.x, rect.y);
        if self.rotation != 0 || self.flips_horizontally || self.flips_vertically {
            let flip = |flips: bool| if flips { -1.0 } else { 1.0 };
            matrix = Matrix::create_translation(-half_width, -half_height)
                * Matrix::create_scale(flip(self.flips_horizontally), flip(self.flips_vertically))
                * Matrix::create_rotation(self.rotation_degrees().to_radians())
                * Matrix::create_translation(half_width, half_height)
                * matrix;
        }
        matrix
    }

    /// From the coordinates of the children of a group to those of the group itself.
    pub fn child_matrix(&self) -> Matrix {
        let Some(children) = self.children else { return Matrix::IDENTITY };
        let scale = |outer: i64, inner: i64| if inner == 0 { 1.0 } else { outer as f64 / inner as f64 };
        Matrix::create_translation(-emu_to_pixels(children.x), -emu_to_pixels(children.y))
            * Matrix::create_scale(scale(self.bounds.width, children.width), scale(self.bounds.height, children.height))
    }

    /// Whether the rotation turns the shape nearer to a quarter turn than to none: its width is
    /// then across. Groups and text boxes that fit their text measure such a shape turned.
    pub fn is_sideways(&self) -> bool {
        let quarter = self.rotation.rem_euclid(10_800_000);
        (2_700_000..8_100_000).contains(&quarter)
    }

    /// The rectangle around the rotated shape, in EMU.
    pub fn outer_bounds(&self) -> EmuRect {
        if self.rotation == 0 {
            return self.bounds;
        }
        let size = self.size();
        EmuRect::from_pixels(Rect::new(0.0, 0.0, size.width, size.height).transform_to_aabb(self.matrix()))
    }

    /// The transform of a shape of a group after the group is taken apart: what `self` is in the
    /// coordinates the group is in.
    pub fn out_of_group(&self, group: &Transform2D) -> Self {
        let to_group = group.child_matrix();
        let scale = (to_group.m11.abs(), to_group.m22.abs());
        // A sideways shape is as wide as the group stretches it down.
        let scale = if self.is_sideways() { (scale.1, scale.0) } else { scale };
        let rect = self.bounds.to_pixels();
        let center = Point::new(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        let center = center * to_group * group.matrix();
        let (width, height) = (rect.width * scale.0, rect.height * scale.1);
        let mut result = *self;
        result.bounds = EmuRect::from_pixels(Rect::new(center.x - width / 2.0, center.y - height / 2.0, width, height));
        // A mirrored group turns its shapes the other way.
        let mirrored = group.flips_horizontally != group.flips_vertically;
        let own = if mirrored { -self.rotation_degrees() } else { self.rotation_degrees() };
        result.set_rotation_degrees(own + group.rotation_degrees());
        result.flips_horizontally ^= group.flips_horizontally;
        result.flips_vertically ^= group.flips_vertically;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::parse;

    fn corner(transform: &Transform2D, x: f64, y: f64) -> (f64, f64) {
        let point = Point::new(x, y) * transform.matrix();
        ((point.x * 1000.0).round() / 1000.0, (point.y * 1000.0).round() / 1000.0)
    }

    #[test]
    fn a_transform_is_written_as_it_was_read() {
        let element = parse(
            r#"<a:xfrm rot="5400000" flipH="1"><a:off x="1" y="-2"/><a:ext cx="3" cy="4"/><a:chOff x="5" y="6"/><a:chExt cx="7" cy="8"/></a:xfrm>"#,
        );
        assert_eq!(Transform2D::read(&element).write(Ns::A), element);
    }

    #[test]
    fn a_rotation_is_clockwise_about_the_centre_after_the_flip() {
        let mut transform = Transform2D::new(EmuRect::from_pixels(Rect::new(10.0, 20.0, 40.0, 20.0)));
        assert_eq!(corner(&transform, 0.0, 0.0), (10.0, 20.0));
        transform.set_rotation_degrees(90.0);
        // The top left corner goes to the top right of the turned rectangle.
        assert_eq!(corner(&transform, 0.0, 0.0), (40.0, 10.0));
        transform.flips_horizontally = true;
        assert_eq!(corner(&transform, 40.0, 0.0), (40.0, 10.0));
    }

    #[test]
    fn a_shape_stays_in_its_place_when_its_group_is_taken_apart() {
        let pixels = |x, y, width, height| EmuRect::from_pixels(Rect::new(x, y, width, height));
        let mut group = Transform2D::new(pixels(100.0, 100.0, 200.0, 100.0));
        group.children = Some(pixels(0.0, 0.0, 100.0, 50.0));
        for (rotation, flips) in [(0.0, false), (30.0, false), (30.0, true)] {
            group.set_rotation_degrees(rotation);
            group.flips_horizontally = flips;
            for own_rotation in [0.0, 90.0] {
                let mut shape = Transform2D::new(pixels(10.0, 10.0, 20.0, 10.0));
                shape.set_rotation_degrees(own_rotation);
                let apart = shape.out_of_group(&group);
                for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)] {
                    let inside =
                        Point::new(20.0 * x, 10.0 * y) * shape.matrix() * group.child_matrix() * group.matrix();
                    let size = apart.size();
                    let outside = Point::new(size.width * x, size.height * y) * apart.matrix();
                    assert!(
                        (inside.x - outside.x).abs() < 0.01 && (inside.y - outside.y).abs() < 0.01,
                        "{rotation} {flips} {own_rotation}: {inside:?} {outside:?}"
                    );
                }
            }
        }
    }
}
