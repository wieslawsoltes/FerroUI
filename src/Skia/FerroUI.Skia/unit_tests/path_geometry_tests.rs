//! Port of upstream's `PathGeometryTests.cs` of the Skia unit tests.

use super::mock_platform_render_interface;
use crate::PlatformRenderInterface;
use ferroui_base::media::{PathGeometry, TranslateTransform};
use ferroui_base::platform::IGeometryContext;
use ferroui_base::{Point, Rect};
use ferroui_controls::testing::UnitTestApplication;
use std::rc::Rc;

#[test]
fn open_keeps_content_when_transform_is_set() {
    let _app = UnitTestApplication::start(
        mock_platform_render_interface().with_render_interface(Rc::new(PlatformRenderInterface::default())),
    );

    let geometry = PathGeometry::new();
    geometry.set_transform(TranslateTransform::with_offset(10.0, 20.0));

    {
        let mut context = geometry.open();
        context.begin_figure(Point::new(20.0, 20.0), true);
        context.line_to(Point::new(100.0, 20.0), true);
        context.line_to(Point::new(100.0, 100.0), true);
        context.end_figure(true);
        context.dispose();
    }

    assert_eq!(Rect::new(30.0, 40.0, 80.0, 80.0), geometry.bounds());
}

// Not from upstream: the path data of a geometry, which the vector output of printing reads
// (#1883). With the feature `printing`, which gives it.
#[cfg(feature = "printing")]
#[test]
fn path_data_keeps_the_curves_and_makes_cubics_of_conics() {
    use crate::geometry_impl::FillPath;
    use crate::simple_geometry_impl::SimpleGeometryImpl;
    use ferroui_base::media::{FillRule, GeometryPathSegment};
    use ferroui_base::platform::IGeometryImpl;

    let p = |x: f32, y: f32| skia_safe::Point::new(x, y);
    let mut builder = skia_safe::PathBuilder::new();
    builder.move_to(p(1.0, 2.0));
    builder.quad_to(p(3.0, 4.0), p(5.0, 6.0));
    builder.cubic_to(p(7.0, 8.0), p(9.0, 10.0), p(11.0, 12.0));
    builder.conic_to(p(11.0, 0.0), p(1.0, 2.0), 0.5);
    builder.close();
    let geometry = SimpleGeometryImpl::new(builder.detach(), FillPath::SameAsStroke, None);

    let data = geometry.try_get_path_data().expect("Skia geometries have path data");
    assert_eq!(data.fill, data.stroke);
    let path = data.fill.expect("a fill");
    assert_eq!(FillRule::NonZero, path.fill_rule);
    assert_eq!(GeometryPathSegment::MoveTo(Point::new(1.0, 2.0)), path.segments[0]);
    assert_eq!(
        GeometryPathSegment::QuadraticTo { control: Point::new(3.0, 4.0), point: Point::new(5.0, 6.0) },
        path.segments[1]
    );
    assert_eq!(
        GeometryPathSegment::CubicTo {
            control1: Point::new(7.0, 8.0),
            control2: Point::new(9.0, 10.0),
            point: Point::new(11.0, 12.0)
        },
        path.segments[2]
    );
    let GeometryPathSegment::CubicTo { control1, control2, point } = path.segments[3] else {
        panic!("the conic is a cubic: {:?}", path.segments[3]);
    };
    let close = |a: Point, b: Point| (a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3;
    // k = 4w / (3 (1 + w)) = 4/9 for a weight of one half.
    assert!(close(Point::new(11.0, 12.0 - 12.0 * 4.0 / 9.0), control1), "{control1:?}");
    assert!(close(Point::new(1.0 + 10.0 * 4.0 / 9.0, 2.0 - 2.0 * 4.0 / 9.0), control2), "{control2:?}");
    assert!(close(Point::new(1.0, 2.0), point), "{point:?}");
    assert_eq!(Some(&GeometryPathSegment::Close), path.segments.last());

    // An empty geometry has present, empty paths.
    let empty = SimpleGeometryImpl::new(skia_safe::Path::new(), FillPath::SameAsStroke, None);
    let data = empty.try_get_path_data().expect("path data");
    assert!(data.fill.is_some_and(|path| path.segments.is_empty()));
}
