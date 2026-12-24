//! What a visual cuts in another shape than before is drawn again.

use super::*;
use crate::media::{ExperimentalAcrylicMaterial, ImmutableExperimentalAcrylicMaterial};
use crate::rendering::composition::CompositionExperimentalAcrylicVisual;

/// The acrylic rectangle and the clip of its visual have the corners and the material it is given last, although its bounds are the same.
#[test]
fn an_acrylic_visual_with_other_corners_is_drawn_again() {
    let s = CompositorCanvas::new();
    let host = TestBorder::new();
    let acrylic = CompositionExperimentalAcrylicVisual::new(&s.compositor, &host);
    acrylic.set_offset(Vector3D::new(10.0, 20.0, 0.0));
    acrylic.set_size(Vector::new(50.0, 40.0));
    acrylic.set_clip_to_bounds(true);
    ElementComposition::set_element_child_visual(&s.canvas, Some((**acrylic).clone()));
    s.run_jobs();
    s.assert_rects(&[Rect::new(10.0, 20.0, 50.0, 40.0)]);
    for corners in [4.0, 0.0] {
        acrylic.set_corner_radius(CornerRadius::uniform(corners));
        s.run_jobs();
        s.assert_rects(&[Rect::new(10.0, 20.0, 50.0, 40.0)]);
    }
    let material = ExperimentalAcrylicMaterial::new();
    material.set_tint_color(Colors::RED);
    acrylic.set_material(ImmutableExperimentalAcrylicMaterial::new(&*material.to_immutable()));
    s.run_jobs();
    s.assert_rects(&[Rect::new(10.0, 20.0, 50.0, 40.0)]);
    // Nothing changes.
    acrylic.set_corner_radius(CornerRadius::default());
    s.run_jobs();
    s.assert_rects(&[]);
}
