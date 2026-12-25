//! Render-thread front-to-back opaque visual occlusion culling backed by
//! [`PixelRegion::difference_ltrb`] (#2497).
//!
//! Before forward GPU command recording, the compositor walks visible visuals
//! in reverse paint order (front-to-back) against the frame's dirty
//! [`PixelRegion`]:
//! - Any visual whose world bounds no longer intersect the remaining unoccluded
//!   dirty region is marked occluded and skipped during draw recording.
//! - Any conservatively opaque visual (effective opacity == 1.0, axis-aligned
//!   integer-convertible world transform without skew/perspective, opaque
//!   solid brush/content, no translucent effect/opacity-mask/custom-clip, and
//!   rounded corners inset to their largest inscribed axis-aligned [`PixelRect`])
//!   subtracts its inward-snapped opaque [`LtrbPixelRect`] from the remaining
//!   dirty region.
//! - Traversal terminates early as soon as `visible_dirty_region.is_empty()`.

use super::{
    ServerCompositionSolidColorBrush, ServerCompositionSolidColorVisual, ServerCompositionVisual, ServerSpriteVisual,
};
use crate::media::{IBrush, ISolidColorBrush};
use crate::platform::{LtrbPixelRect, LtrbRect};
use crate::rendering::composition::CompositionCompositeMode;
use crate::{CornerRadius, Matrix, PixelRegion};
use rustc_hash::FxHashSet;
use std::rc::Rc;

/// Result of the render-thread front-to-back opaque occlusion pass.
#[derive(Default)]
pub(crate) struct OpaqueOcclusionPlan {
    /// Visual pointers proven completely occluded for the current frame.
    occluded: FxHashSet<*const ServerCompositionVisual>,
    /// True if `visible_dirty` became empty before traversing the entire tree.
    pub(crate) terminated_early: bool,
    /// True if a backdrop-reading visual was encountered, aborting culling so
    /// backdrop blurs always sample behind them cleanly.
    aborted_for_backdrop: bool,
    /// Number of opaque occluders that subtracted area from `visible_dirty`.
    pub(crate) occluder_count: usize,
    /// Number of visuals/subtrees marked occluded.
    pub(crate) culled_visual_count: usize,
}

impl OpaqueOcclusionPlan {
    /// Returns `true` if `visual` is completely occluded for the current frame.
    #[inline]
    pub(crate) fn is_occluded(&self, visual: &ServerCompositionVisual) -> bool {
        !self.aborted_for_backdrop
            && !self.occluded.is_empty()
            && self.occluded.contains(&(visual as *const ServerCompositionVisual))
    }

    /// Returns `true` if at least one visual was culled.
    #[inline]
    pub(crate) fn has_culled_visuals(&self) -> bool {
        !self.aborted_for_backdrop && !self.occluded.is_empty()
    }
}

/// Returns `true` if `m` is an axis-aligned 2D transform (translation + scale
/// and/or exact 90-degree rotation, with zero skew and no perspective).
#[inline]
pub fn is_axis_aligned_transform(m: Matrix) -> bool {
    if m.contains_perspective() {
        return false;
    }
    let finite = m.m11.is_finite()
        && m.m12.is_finite()
        && m.m21.is_finite()
        && m.m22.is_finite()
        && m.m31.is_finite()
        && m.m32.is_finite();
    if !finite {
        return false;
    }
    let scale_translate = m.m12 == 0.0 && m.m21 == 0.0 && m.m11 != 0.0 && m.m22 != 0.0;
    let quarter_turn = m.m11 == 0.0 && m.m22 == 0.0 && m.m12 != 0.0 && m.m21 != 0.0;
    scale_translate || quarter_turn
}

/// Conservatively computes the largest inscribed axis-aligned integer pixel
/// rectangle inside a rounded rectangle transformed by `world_transform` and
/// clipped to `world_clip`.
///
/// Uses **inward** snapping (`ceil` on left/top, `floor` on right/bottom) so
/// antialiased fractional boundary pixels are never mistakenly treated as
/// opaque occluders.
pub fn inscribed_opaque_pixel_rect(
    local_bounds: LtrbRect,
    corner_radius: CornerRadius,
    world_transform: Matrix,
    world_clip: LtrbRect,
) -> Option<LtrbPixelRect> {
    if !is_axis_aligned_transform(world_transform) || local_bounds.is_zero_size() {
        return None;
    }
    // Inset rounded corners by the maximum corner radius on each edge.
    let inset_left = corner_radius.top_left.max(corner_radius.bottom_left).max(0.0);
    let inset_right = corner_radius.top_right.max(corner_radius.bottom_right).max(0.0);
    let inset_top = corner_radius.top_left.max(corner_radius.top_right).max(0.0);
    let inset_bottom = corner_radius.bottom_left.max(corner_radius.bottom_right).max(0.0);

    let inner_local = LtrbRect::new(
        local_bounds.left + inset_left,
        local_bounds.top + inset_top,
        local_bounds.right - inset_right,
        local_bounds.bottom - inset_bottom,
    );
    if inner_local.left >= inner_local.right || inner_local.top >= inner_local.bottom {
        return None;
    }

    let world = inner_local.transform_to_aabb(world_transform);
    let clipped = world.intersect_or_empty(world_clip);
    if clipped.is_zero_size() {
        return None;
    }

    // Inward pixel snap guarantees 100% opaque coverage of every included pixel.
    let left = clipped.left.ceil() as i32;
    let top = clipped.top.ceil() as i32;
    let right = clipped.right.floor() as i32;
    let bottom = clipped.bottom.floor() as i32;
    if left < right && top < bottom {
        Some(LtrbPixelRect::new(left, top, right, bottom))
    } else {
        None
    }
}

/// Outward pixel snap for visual visibility bounds tests (encloses fractional
/// pixels conservatively so a partially visible visual is never culled).
#[inline]
fn outward_pixel_rect(rect: LtrbRect) -> Option<LtrbPixelRect> {
    if rect.is_zero_size() || !rect.left.is_finite() || !rect.top.is_finite() || !rect.right.is_finite() || !rect.bottom.is_finite() {
        return None;
    }
    let left = rect.left.floor() as i32;
    let top = rect.top.floor() as i32;
    let right = rect.right.ceil() as i32;
    let bottom = rect.bottom.ceil() as i32;
    (left < right && top < bottom).then_some(LtrbPixelRect::new(left, top, right, bottom))
}

/// Returns the conservatively opaque [`LtrbPixelRect`] covered by `visual`'s own
/// content in device pixels, or `None` if the visual is not provably opaque.
fn visual_opaque_occluder_rect(
    visual: &ServerCompositionVisual,
    effective_opacity: f64,
    world_transform: Matrix,
    world_clip: LtrbRect,
) -> Option<LtrbPixelRect> {
    if effective_opacity < 1.0 {
        return None;
    }
    if visual.effect().is_some()
        || visual.opacity_mask_brush().is_some()
        || visual.backdrop_effect().is_some()
        || visual.clip().is_some()
        || visual.composition_clip_shape().is_some()
    {
        return None;
    }
    if !matches!(
        visual.composite_mode(),
        CompositionCompositeMode::Inherit | CompositionCompositeMode::SourceOver
    ) {
        return None;
    }
    let size = visual.size();
    if size.x <= 0.0 || size.y <= 0.0 {
        return None;
    }

    // Check SpriteVisual with solid opaque brush (alpha == 255, brush opacity == 1.0),
    // handling both WinUI `ServerCompositionSolidColorBrush` and simple solid brushes.
    let is_opaque_content = if let Some(sprite) = visual.content_as::<ServerSpriteVisual>() {
        sprite.brush().is_some_and(|brush_obj| {
            if let Some(solid) = brush_obj
                .as_any()
                .downcast_ref::<ServerCompositionSolidColorBrush>()
            {
                let b: &dyn IBrush = solid;
                let s: &dyn ISolidColorBrush = solid;
                b.opacity() >= 1.0 && s.color().a == 255
            } else if let Some(solid) = brush_obj
                .as_any()
                .downcast_ref::<super::ServerCompositionSimpleSolidColorBrush>()
            {
                let b: &dyn IBrush = solid;
                let s: &dyn ISolidColorBrush = solid;
                b.opacity() >= 1.0 && s.color().a == 255
            } else {
                false
            }
        })
    } else if let Some(solid_vis) = visual.content_as::<ServerCompositionSolidColorVisual>() {
        solid_vis.color().a == 255
    } else {
        false
    };

    if !is_opaque_content {
        return None;
    }

    let local_bounds = LtrbRect::new(0.0, 0.0, size.x, size.y);
    inscribed_opaque_pixel_rect(local_bounds, CornerRadius::default(), world_transform, world_clip)
}

/// Builds an [`OpaqueOcclusionPlan`] by walking `root` front-to-back within
/// `initial_dirty_region`.
pub(crate) fn compute_opaque_occlusion_plan(
    root: &Rc<ServerCompositionVisual>,
    root_transform: Matrix,
    root_clip: LtrbRect,
    initial_dirty_region: &PixelRegion,
    skip_root_visual_transform: bool,
) -> OpaqueOcclusionPlan {
    let mut plan = OpaqueOcclusionPlan::default();
    if initial_dirty_region.is_empty() || root_clip.is_zero_size() {
        return plan;
    }
    let Some(clip_px) = outward_pixel_rect(root_clip) else {
        return plan;
    };
    let mut visible_dirty = initial_dirty_region.clone();
    visible_dirty.op_ltrb(clip_px, crate::PixelRegionOp::Intersect);
    if visible_dirty.is_empty() {
        return plan;
    }

    walk_front_to_back(
        root,
        root_transform,
        root_clip,
        1.0,
        skip_root_visual_transform,
        &mut visible_dirty,
        &mut plan,
    );
    plan
}

fn walk_front_to_back(
    visual: &Rc<ServerCompositionVisual>,
    parent_transform: Matrix,
    parent_clip: LtrbRect,
    parent_opacity: f64,
    skip_transform: bool,
    visible_dirty: &mut PixelRegion,
    plan: &mut OpaqueOcclusionPlan,
) {
    if visible_dirty.is_empty() {
        plan.terminated_early = true;
        plan.occluded.insert(Rc::as_ptr(visual));
        plan.culled_visual_count += 1;
        return;
    }
    if !visual.visible() {
        return;
    }
    let Some(transformed_sub_tree_bounds) = visual.transformed_sub_tree_bounds.get() else {
        return;
    };
    let effective_opacity = parent_opacity * f64::from(visual.opacity());
    if effective_opacity <= 0.003 {
        return;
    }

    let mut world_transform = parent_transform;
    if !skip_transform {
        if let Some(own_transform) = visual.own_transform.get() {
            world_transform = own_transform * parent_transform;
        }
    }

    let mut world_clip = parent_clip;
    if let Some(own_clip) = visual.own_clip_rect.get() {
        world_clip = world_clip.intersect_or_empty(own_clip.transform_to_aabb(world_transform));
    }
    if world_clip.is_zero_size() {
        return;
    }

    // Check whether ANY part of this subtree's world bounds still intersects
    // the remaining unoccluded dirty PixelRegion.
    let sub_tree_world = transformed_sub_tree_bounds
        .transform_to_aabb(parent_transform)
        .intersect_or_empty(world_clip);
    let Some(sub_tree_px) = outward_pixel_rect(sub_tree_world) else {
        return;
    };
    if !visible_dirty.intersects_ltrb(sub_tree_px) {
        plan.occluded.insert(Rc::as_ptr(visual));
        plan.culled_visual_count += 1;
        return;
    }

    if plan.aborted_for_backdrop {
        return;
    }
    // Backdrops (Acrylic / Mica) sample pixels behind them across blur radii,
    // and adorned subtrees may paint out-of-order relative to their target;
    // conservatively disable culling for this frame when encountered.
    if visual.backdrop_effect().is_some() || visual.adorned_visual().is_some() {
        plan.aborted_for_backdrop = true;
        plan.occluded.clear();
        plan.culled_visual_count = 0;
        return;
    }

    // Children paint ON TOP OF this visual in index order `0..count`, so visit
    // them in reverse (`count - 1 ..= 0`) first!
    if let Some(children) = visual.children() {
        let list = children.list();
        for child in list.iter().rev() {
            walk_front_to_back(
                child,
                world_transform,
                world_clip,
                effective_opacity,
                false,
                visible_dirty,
                plan,
            );
        }
    }

    // Now test this visual's own content against whatever remains visible.
    if let Some(own_bounds) = visual.own_content_bounds.get() {
        let own_world = own_bounds
            .transform_to_aabb(world_transform)
            .intersect_or_empty(world_clip);
        if let Some(own_px) = outward_pixel_rect(own_world) {
            if !visible_dirty.intersects_ltrb(own_px) {
                // Only mark the node occluded if it has no unoccluded children
                // (we mark leaf visuals or skip own content cleanly).
                if visual.children().is_none_or(|c| c.count() == 0) {
                    plan.occluded.insert(Rc::as_ptr(visual));
                    plan.culled_visual_count += 1;
                    return;
                }
            }
        }
    }

    // If this visual is conservatively opaque, subtract its inward-snapped
    // inscribed rectangle from `visible_dirty` so earlier background visuals
    // covered by it are culled.
    if let Some(opaque_rect) = visual_opaque_occluder_rect(
        visual,
        effective_opacity,
        world_transform,
        world_clip,
    ) {
        visible_dirty.difference_ltrb(opaque_rect);
        plan.occluder_count += 1;
        if visible_dirty.is_empty() {
            plan.terminated_early = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PixelRect;

    #[test]
    fn inscribed_opaque_rect_insets_rounded_corners_and_snaps_inward() {
        let local = LtrbRect::new(0.2, 0.3, 100.8, 80.7);
        let clip = LtrbRect::new(0.0, 0.0, 500.0, 500.0);

        // No corner radius: inward snap yields [1, 1, 100, 80].
        let rect = inscribed_opaque_pixel_rect(
            local,
            CornerRadius::default(),
            Matrix::IDENTITY,
            clip,
        )
        .unwrap();
        assert_eq!(rect, LtrbPixelRect::new(1, 1, 100, 80));

        // Corner radius 8 on all corners: inset to [8.2, 8.3, 92.8, 72.7] -> inward [9, 9, 92, 72].
        let rounded = inscribed_opaque_pixel_rect(
            local,
            CornerRadius::uniform(8.0),
            Matrix::IDENTITY,
            clip,
        )
        .unwrap();
        assert_eq!(rounded, LtrbPixelRect::new(9, 9, 92, 72));
    }

    #[test]
    fn skewed_or_rotated_transform_rejects_opaque_occlusion() {
        let local = LtrbRect::new(0.0, 0.0, 100.0, 100.0);
        let clip = LtrbRect::new(0.0, 0.0, 500.0, 500.0);
        let rotated_45 = Matrix::create_rotation(std::f64::consts::FRAC_PI_4);
        assert!(!is_axis_aligned_transform(rotated_45));
        assert!(inscribed_opaque_pixel_rect(local, CornerRadius::default(), rotated_45, clip).is_none());

        // Exact 90-degree matrix with zero diagonal is axis-aligned.
        let rot90 = Matrix::new(0.0, 1.0, -1.0, 0.0, 200.0, 10.0);
        assert!(is_axis_aligned_transform(rot90));
        let r90 = inscribed_opaque_pixel_rect(local, CornerRadius::default(), rot90, clip).unwrap();
        assert_eq!(r90, LtrbPixelRect::new(100, 10, 200, 110));
    }

    #[test]
    fn pixel_region_occlusion_subtraction_terminates_when_covered() {
        let mut dirty = PixelRegion::from_rect(PixelRect::new(0, 0, 800, 600));
        // Foreground opaque dialog covers [100, 100, 600, 400].
        dirty.difference_ltrb(LtrbPixelRect::new(100, 100, 700, 500));
        // Background panel inside [150, 150, 500, 300] is completely occluded!
        assert!(!dirty.intersects_ltrb(LtrbPixelRect::new(150, 150, 650, 450)));
        // Background sidebar [0, 0, 100, 600] is still visible!
        assert!(dirty.intersects_ltrb(LtrbPixelRect::new(0, 0, 100, 600)));

        // Fullscreen opaque panel clears the remaining dirty region.
        dirty.difference_ltrb(LtrbPixelRect::new(0, 0, 800, 600));
        assert!(dirty.is_empty());
    }

    #[test]
    fn compositor_render_culls_completely_occluded_background_visual_and_preserves_translucent() {
        use crate::media::Colors;
        use crate::rendering::composition::server::dirty_rects::test_mocks::MockDrawingContext;
        use crate::rendering::composition::server::IDirtyRectTracker;
        use crate::rendering::composition::test_compositor::TestCompositor;
        use crate::{Matrix, Vector, Vector3D};

        let tc = TestCompositor::new();
        let root = tc.compositor.create_container_visual();
        root.set_size(Vector::new(200.0, 200.0));

        // Background solid visual completely inside [20, 20, 140, 140].
        let bg = tc.compositor.create_solid_color_visual();
        bg.set_color(Colors::RED);
        bg.set_offset(Vector3D::new(30.0, 30.0, 0.0));
        bg.set_size(Vector::new(80.0, 80.0));

        // Foreground opaque SpriteVisual covering [20, 20, 140, 140].
        let fg = tc.compositor.create_sprite_visual();
        fg.set_offset(Vector3D::new(20.0, 20.0, 0.0));
        fg.set_size(Vector::new(120.0, 120.0));
        let opaque_brush = tc.compositor.create_color_brush_with_color(Colors::BLUE);
        fg.set_brush(Some((*opaque_brush).clone()));

        // Translucent overlay at [0, 0, 200, 200] — must NOT cull anything behind it.
        let translucent = tc.compositor.create_solid_color_visual();
        translucent.set_color(crate::media::Color::new(128, 0, 255, 0));
        translucent.set_size(Vector::new(200.0, 200.0));

        root.children().add((*bg).clone());
        root.children().add((*fg).clone());
        root.children().add((*translucent).clone());
        tc.run_jobs();

        let server_root = tc.server::<ServerCompositionVisual>(root.server());
        let server_bg = tc.server::<ServerCompositionVisual>(bg.server());
        let server_fg = tc.server::<ServerCompositionVisual>(fg.server());
        let dirty_tracker = Rc::new(super::super::SingleDirtyRectTracker::new());
        let bounds = LtrbRect::new(0.0, 0.0, 200.0, 200.0);
        dirty_tracker.initialize(bounds);
        server_root.update_root(dirty_tracker.clone(), Matrix::IDENTITY, bounds);
        dirty_tracker.finalize_frame(bounds);

        // Plan must mark `bg` occluded while keeping `fg` visible.
        let plan = compute_opaque_occlusion_plan(
            &server_root,
            Matrix::IDENTITY,
            bounds,
            &dirty_tracker.dirty_pixel_region(),
            false,
        );
        assert!(plan.is_occluded(&server_bg), "covered background visual should be culled");
        assert!(!plan.is_occluded(&server_fg), "foreground opaque visual must not be culled");
        assert!(plan.occluder_count >= 1);

        // Rendering with culling enabled records zero draw calls for `bg` (no RED rect!).
        let mut ctx_culled = MockDrawingContext::default();
        let (_visited_culled, rendered_culled) =
            server_root.render(&mut ctx_culled, bounds, None, true, false, false);
        assert!(
            !ctx_culled.log.iter().any(|entry| entry.contains("ffff0000")),
            "occluded red background must emit zero draw calls: {:?}",
            ctx_culled.log
        );
        assert!(
            ctx_culled.log.iter().any(|entry| entry.contains("ff0000ff")),
            "opaque blue foreground must still render: {:?}",
            ctx_culled.log
        );
        assert!(rendered_culled >= 2);
    }
}
