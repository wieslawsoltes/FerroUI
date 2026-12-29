use crate::helpers::drawing_context_helper::try_create_dash_effect;
use crate::sk_paint_cache::SkPaintCache;
use crate::skia_sharp_extensions::{to_sk_stroke_cap, to_sk_stroke_join};
use ferroui_rendering_contracts::media::IPen;
use ferroui_rendering_contracts::utilities::MathUtilities;
use skia_safe::{path_utils, Path, PathBuilder, PathVerb, Point};

/// Calls `segment` with the verb, the points and the conic weight of each segment of `path`, in the order and with the points of
/// `skia_safe::path::Iter`, which makes a list of the points of each segment: here they are the ones of the path.
///
/// A contour that is closed and does not end where it began has a line to there before it is closed. With `force_close` every contour is closed.
pub(crate) fn for_each_segment(path: &Path, force_close: bool, mut segment: impl FnMut(PathVerb, &[Point], f32)) {
    fn close(ends: [Point; 2], segment: &mut impl FnMut(PathVerb, &[Point], f32)) {
        if ends[0] != ends[1] {
            segment(PathVerb::Line, &ends, 1.0);
        }
        segment(PathVerb::Close, &[], 1.0);
    }

    let (mut start, mut last, mut is_open) = (Point::default(), Point::default(), false);

    for part in path.iter() {
        let points = part.points();
        match part.verb() {
            PathVerb::Move => {
                if is_open {
                    close([last, start], &mut segment);
                }
                (start, last, is_open) = (points[0], points[0], force_close);
                segment(PathVerb::Move, points, 1.0);
            }
            PathVerb::Close => {
                close([last, start], &mut segment);
                (last, is_open) = (start, false);
            }
            verb => {
                last = points[points.len() - 1];
                segment(verb, points, part.conic_weight());
            }
        }
    }
    if is_open {
        close([last, start], &mut segment);
    }
}

/// Creates a new path that is a closed version of the source path: every
/// contour that returns to its starting point is closed explicitly.
pub fn create_closed_path(path: &Path) -> Path {
    let mut rv = PathBuilder::new();

    for_each_segment(path, true, |verb, points, weight| {
        match verb {
            PathVerb::Move => {
                rv.move_to(points[0]);
            }
            PathVerb::Line => {
                rv.line_to(points[1]);
            }
            PathVerb::Close => {
                rv.close();
            }
            PathVerb::Quad => {
                rv.quad_to(points[1], points[2]);
            }
            PathVerb::Cubic => {
                rv.cubic_to(points[1], points[2], points[3]);
            }
            PathVerb::Conic => {
                rv.conic_to(points[1], points[2], weight);
            }
        }
    });

    rv.detach()
}

/// Creates a new path from the stroke of `path` with the given pen: the
/// outline that filling would paint. Returns `None` for a zero thickness pen.
pub fn create_stroked_path(path: &Path, pen: &dyn IPen) -> Option<Path> {
    if MathUtilities::is_zero(pen.thickness()) {
        return None;
    }

    let mut paint = SkPaintCache::get();
    paint.set_stroke(true);
    paint.set_stroke_width(pen.thickness() as f32);
    paint.set_stroke_cap(to_sk_stroke_cap(pen.line_cap()));
    paint.set_stroke_join(to_sk_stroke_join(pen.line_join()));
    paint.set_stroke_miter(pen.miter_limit() as f32);

    if let Some(dash_effect) = try_create_dash_effect(Some(pen)) {
        paint.set_path_effect(dash_effect);
    }

    let mut result = PathBuilder::new();
    path_utils::fill_path_with_paint(path, &paint, &mut result, None, None);

    SkPaintCache::return_reset(paint);

    Some(result.detach())
}
