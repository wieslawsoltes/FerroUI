use super::{is_hit, ICompositionHitTester};
use crate::drawing::{transform_geometry_impl, CompositionRenderData};
use crate::media::IntersectionResult;
use crate::platform::{IGeometryImpl, LtrbRect};
use crate::CompositionVisual;
use crate::{Matrix, Rect, Size};
use std::sync::Arc;

/// Hit testing with a platform geometry (`Option<Arc<dyn IGeometryImpl>>`).
pub struct GeometryCompositionHitTester;

impl ICompositionHitTester for GeometryCompositionHitTester {
    type Input = Option<Arc<dyn IGeometryImpl>>;

    fn transform(input: &Option<Arc<dyn IGeometryImpl>>, matrix: Matrix) -> Option<Arc<dyn IGeometryImpl>> {
        input.as_ref().map(|geometry| transform_geometry_impl(geometry, matrix))
    }

    fn hit_test(visual: &CompositionVisual, input: &Option<Arc<dyn IGeometryImpl>>) -> IntersectionResult {
        visual.hit_test_geometry(input)
    }

    fn hit_test_drawing(data: &CompositionRenderData, input: &Option<Arc<dyn IGeometryImpl>>) -> IntersectionResult {
        data.hit_test_geometry(input)
    }

    fn drawing_bounds_match(bounds: &dyn Fn() -> Option<LtrbRect>, input: &Option<Arc<dyn IGeometryImpl>>) -> bool {
        // A geometry that only touches a drawing intersects it for the backend, and does not
        // meet its bounds.
        bounds().is_some_and(|bounds| Self::transformed_sub_tree_bounds_match(bounds, input))
    }

    fn transformed_sub_tree_bounds_match(bounds: LtrbRect, input: &Option<Arc<dyn IGeometryImpl>>) -> bool {
        let geometry_render_bounds = input.as_ref().map_or(Rect::default(), |g| g.bounds());
        bounds.intersects(LtrbRect::from_rect(geometry_render_bounds))
    }

    fn clipped_bounds_match(visual: &CompositionVisual, input: &Option<Arc<dyn IGeometryImpl>>) -> bool {
        let bounds = input.as_ref().map_or(Rect::default(), |g| g.bounds());
        let size = visual.effective_size();
        bounds.width > 0.0 && bounds.height > 0.0 && bounds.intersects(Rect::from_size(Size::new(size.x, size.y)))
    }

    fn clip_matches(clip: &dyn IGeometryImpl, input: &Option<Arc<dyn IGeometryImpl>>) -> bool {
        input.as_ref().is_some_and(|geometry_impl| is_hit(clip.get_fill_intersection_result(&**geometry_impl)))
    }
}
