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
    ServerCompositionBackdropBrush, ServerCompositionEffectBrush, ServerCompositionExperimentalAcrylicVisual,
    ServerCompositionSimpleSolidColorBrush, ServerCompositionSolidColorBrush, ServerCompositionSolidColorVisual,
    ServerCompositionVisual, ServerLayerVisual, ServerRedirectVisual, ServerSpriteVisual,
};
use crate::media::ISolidColorBrush;
use crate::platform::{LtrbPixelRect, LtrbRect};
use crate::rendering::composition::CompositionCompositeMode;
use crate::{CornerRadius, Matrix, PixelRegion};
use rustc_hash::FxHashSet;
use std::any::{Any, TypeId};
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

/// What the pass asks of the content of a visual.
#[derive(Clone, Copy, PartialEq)]
enum Content {
    /// It reads pixels behind it (Acrylic/Mica/backdrop/effect brushes, redirect
    /// visuals), so opaque occlusion culling must conservatively abort for the frame.
    ReadsBehind,
    /// Its children are composed into a layer.
    Layer,
    /// It fills the rectangle of the visual with a color that nothing is seen through.
    Opaque,
    Other,
}

impl Content {
    fn of_color(is_opaque: bool) -> Self {
        if is_opaque {
            Self::Opaque
        } else {
            Self::Other
        }
    }

    /// What the content of `visual` is: the pass comes here for every visual it visits, and
    /// asks for its class once.
    fn of(visual: &ServerCompositionVisual) -> Self {
        let content = visual.content().as_any();
        let class = (*content).type_id();
        if let Some(sprite) = of_class::<ServerSpriteVisual>(content, class) {
            sprite.props().with_brush(|brush| brush.map_or(Self::Other, |brush| Self::of_brush(brush.as_any())))
        } else if let Some(solid) = of_class::<ServerCompositionSolidColorVisual>(content, class) {
            Self::of_color(solid.color().a == 255)
        } else if let Some(layer) = of_class::<ServerLayerVisual>(content, class) {
            if layer.props().has_effect_brush() {
                Self::ReadsBehind
            } else {
                Self::Layer
            }
        } else if class == TypeId::of::<ServerCompositionExperimentalAcrylicVisual>()
            || class == TypeId::of::<ServerRedirectVisual>()
        {
            Self::ReadsBehind
        } else {
            Self::Other
        }
    }

    /// What the content of a sprite with `brush` is.
    fn of_brush(brush: &dyn Any) -> Self {
        let class = (*brush).type_id();
        if class == TypeId::of::<ServerCompositionBackdropBrush>() || class == TypeId::of::<ServerCompositionEffectBrush>() {
            Self::ReadsBehind
        } else if let Some(solid) = of_class::<ServerCompositionSolidColorBrush>(brush, class) {
            Self::of_color(is_opaque(solid))
        } else if let Some(solid) = of_class::<ServerCompositionSimpleSolidColorBrush>(brush, class) {
            Self::of_color(is_opaque(solid))
        } else {
            Self::Other
        }
    }
}

/// `object`, whose class is `class`, as a `T` when it is one.
fn of_class<T: 'static>(object: &dyn Any, class: TypeId) -> Option<&T> {
    (class == TypeId::of::<T>()).then(|| object.downcast_ref::<T>()).flatten()
}

fn is_opaque(brush: &impl ISolidColorBrush) -> bool {
    brush.opacity() >= 1.0 && brush.color().a == 255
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
        false,
        false,
        &mut visible_dirty,
        &mut plan,
    );
    plan
}

#[allow(clippy::too_many_arguments)]
fn walk_front_to_back(
    visual: &Rc<ServerCompositionVisual>,
    parent_transform: Matrix,
    parent_clip: LtrbRect,
    parent_opacity: f64,
    skip_transform: bool,
    ancestor_blocks_occlusion: bool,
    ancestor_in_effect: bool,
    visible_dirty: &mut PixelRegion,
    plan: &mut OpaqueOcclusionPlan,
) {
    if plan.aborted_for_backdrop {
        return;
    }
    if visible_dirty.is_empty() {
        plan.terminated_early = true;
        if plan.occluder_count > 0 && !ancestor_in_effect {
            plan.occluded.insert(Rc::as_ptr(visual));
            plan.culled_visual_count += 1;
        }
        return;
    }
    if !visual.visible() {
        return;
    }
    let Some(transformed_sub_tree_bounds) = visual.transformed_sub_tree_bounds.get() else {
        return;
    };
    let effective_opacity = parent_opacity * f64::from(visual.opacity());
    if !effective_opacity.is_finite() || effective_opacity <= 0.003 {
        return;
    }

    let mut world_transform = parent_transform;
    if !skip_transform {
        if let Some(own_transform) = visual.own_transform.get() {
            world_transform = own_transform * parent_transform;
        }
    }

    let axis_aligned = is_axis_aligned_transform(world_transform);
    let mut world_clip = parent_clip;
    if let Some(own_clip) = visual.own_clip_rect.get() {
        world_clip = world_clip.intersect_or_empty(own_clip.transform_to_aabb(world_transform));
    }
    if world_clip.is_zero_size() {
        return;
    }

    // Backdrops (Acrylic / Mica / BackdropBrush / EffectBrush / RedirectVisual)
    // sample pixels behind them across blur radii, and adorned subtrees may paint
    // out-of-order; conservatively abort culling for the entire frame.
    let content = Content::of(visual);
    if content == Content::ReadsBehind || visual.has_backdrop_effect() || visual.has_adorned_visual() {
        plan.aborted_for_backdrop = true;
        plan.occluded.clear();
        plan.culled_visual_count = 0;
        return;
    }

    // Check whether ANY part of this subtree's world bounds (which already
    // includes `effect_output_padding` and `sub_tree_bounds_padding`) still
    // intersects the remaining unoccluded dirty PixelRegion.
    // Only mark as occluded once at least one foreground opaque occluder has
    // subtracted area (off-dirty-rect visuals are already skipped by the normal
    // forward walk without building a HashSet).
    let sub_tree_world = transformed_sub_tree_bounds
        .transform_to_aabb(parent_transform)
        .intersect_or_empty(world_clip);
    let Some(sub_tree_px) = outward_pixel_rect(sub_tree_world) else {
        return;
    };
    if !visible_dirty.intersects_ltrb(sub_tree_px) {
        if plan.occluder_count > 0 && !ancestor_in_effect {
            plan.occluded.insert(Rc::as_ptr(visual));
            plan.culled_visual_count += 1;
        }
        return;
    }

    // Any ancestor with a non-rectangular/rotated clip, opacity mask, effect,
    // layer visual, or non-SourceOver blend prevents descendants from claiming
    // full rectangular opaque coverage over background visuals.
    let child_in_effect = ancestor_in_effect
        || content == Content::Layer
        || visual.has_effect()
        || visual.content().has_effect(visual);
    let child_blocks_occlusion = ancestor_blocks_occlusion
        || child_in_effect
        || !axis_aligned
        || visual.has_clip()
        || visual.has_opacity_mask()
        || visual.composition_clip_shape().is_some()
        || !matches!(
            visual.composite_mode(),
            CompositionCompositeMode::Inherit | CompositionCompositeMode::SourceOver
        );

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
                child_blocks_occlusion,
                child_in_effect,
                visible_dirty,
                plan,
            );
            if plan.aborted_for_backdrop {
                return;
            }
        }
    }

    // If this visual is conservatively opaque, subtract its inward-snapped
    // inscribed rectangle from `visible_dirty` so earlier background visuals
    // covered by it are culled. What keeps its children from claiming coverage keeps it, too.
    if content != Content::Opaque || child_blocks_occlusion || effective_opacity < 1.0 {
        return;
    }
    let size = visual.size();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    let local_bounds = LtrbRect::new(0.0, 0.0, size.x, size.y);
    if let Some(opaque_rect) = inscribed_opaque_pixel_rect(local_bounds, CornerRadius::default(), world_transform, world_clip) {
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

    /// A visual of an opaque color covers what is behind it, unless it, or one above it, is drawn in another way than as that rectangle.
    #[test]
    fn what_is_drawn_in_another_way_covers_nothing() {
        use crate::media::immutable::ImmutableSolidColorBrush;
        use crate::media::{Colors, ImmutableBlurEffect};
        use crate::rendering::composition::server::IDirtyRectTracker;
        use crate::rendering::composition::test_compositor::TestCompositor;
        use crate::rendering::composition::{CompositionVisual, Compositor};
        use crate::Vector;

        let occluders = |change: &dyn Fn(&Rc<Compositor>, &CompositionVisual), of_parent: bool| {
            let tc = TestCompositor::new();
            let root = tc.compositor.create_container_visual();
            let parent = tc.compositor.create_container_visual();
            let cover = tc.compositor.create_solid_color_visual();
            cover.set_color(Colors::BLUE);
            for visual in [&*root, &*parent, &**cover] {
                visual.set_size(Vector::new(200.0, 200.0));
            }
            change(&tc.compositor, if of_parent { &*parent } else { &**cover });
            parent.children().add((*cover).clone());
            root.children().add(parent.clone());
            tc.run_jobs();

            let server_root = tc.server::<ServerCompositionVisual>(root.server());
            let bounds = LtrbRect::new(0.0, 0.0, 200.0, 200.0);
            let tracker = Rc::new(super::super::SingleDirtyRectTracker::new());
            tracker.initialize(bounds);
            server_root.update_root(tracker.clone(), Matrix::IDENTITY, bounds);
            tracker.finalize_frame(bounds);
            compute_opaque_occlusion_plan(&server_root, Matrix::IDENTITY, bounds, &tracker.dirty_pixel_region(), false).occluder_count
        };
        for of_parent in [false, true] {
            assert_eq!(occluders(&|_, _| {}, of_parent), 1);
            let changes: [(&str, &dyn Fn(&Rc<Compositor>, &CompositionVisual)); 5] = [
                ("an effect", &|_, visual| visual.set_effect(Some(std::sync::Arc::new(ImmutableBlurEffect::new(4.0))))),
                ("a mask", &|_, visual| visual.set_opacity_mask(Some(Rc::new(ImmutableSolidColorBrush::new(Colors::WHITE))))),
                ("a clip", &|compositor, visual| {
                    let clip = compositor.create_inset_clip_with_insets(1.0, 1.0, 1.0, 1.0);
                    visual.set_composition_clip(Some((*clip).clone()));
                }),
                ("another mode", &|_, visual| visual.set_composite_mode(CompositionCompositeMode::MinBlend)),
                ("an opacity", &|_, visual| visual.set_opacity(0.5)),
            ];
            for (what, change) in changes {
                assert_eq!(occluders(change, of_parent), 0, "{what}, of the parent: {of_parent}");
            }
        }
    }

    /// One walk that draws into several places leaves out what is covered in all of them, although it is seen
    /// between them, where nothing is drawn.
    #[test]
    fn what_is_covered_in_every_place_of_a_walk_is_not_drawn() {
        use crate::media::Colors;
        use crate::rendering::composition::server::dirty_rects::test_mocks::MockDrawingContext;
        use crate::rendering::composition::server::dirty_rects::{InPlaces, Places};
        use crate::rendering::composition::server::IDirtyRectTracker;
        use crate::rendering::composition::test_compositor::TestCompositor;
        use crate::{Vector, Vector3D};

        let tc = TestCompositor::new();
        let root = tc.compositor.create_container_visual();
        root.set_size(Vector::new(200.0, 200.0));
        let behind = tc.compositor.create_solid_color_visual();
        behind.set_color(Colors::RED);
        behind.set_size(Vector::new(200.0, 200.0));
        let cover = tc.compositor.create_solid_color_visual();
        cover.set_color(Colors::BLUE);
        cover.set_offset(Vector3D::new(20.0, 20.0, 0.0));
        cover.set_size(Vector::new(120.0, 120.0));
        root.children().add((*behind).clone());
        root.children().add((*cover).clone());
        tc.run_jobs();

        let server_root = tc.server::<ServerCompositionVisual>(root.server());
        let bounds = LtrbRect::new(0.0, 0.0, 200.0, 200.0);
        let tracker = Rc::new(super::super::SingleDirtyRectTracker::new());
        tracker.initialize(bounds);
        server_root.update_root(tracker.clone(), Matrix::IDENTITY, bounds);
        tracker.finalize_frame(bounds);

        let draws_behind = |rects: &[LtrbRect]| {
            let mut places = Places::default();
            places.set(rects);
            let mut context = MockDrawingContext::default();
            let in_places = InPlaces { places: &places, part: bounds, transform: Matrix::IDENTITY };
            server_root.render_in_places(&mut context, bounds, in_places);
            assert!(context.log.iter().any(|entry| entry.contains("ff0000ff")), "{:?}", context.log);
            context.log.iter().any(|entry| entry.contains("ffff0000"))
        };
        let (one, other) = (LtrbRect::new(30.0, 30.0, 60.0, 60.0), LtrbRect::new(100.0, 100.0, 120.0, 120.0));
        assert!(!draws_behind(&[one, other]));
        assert!(draws_behind(&[one, other, LtrbRect::new(150.0, 150.0, 160.0, 160.0)]));
    }

    #[test]
    fn ancestor_clip_mask_backdrop_brush_and_nan_opacity_never_falsely_cull() {
        use crate::media::immutable::ImmutableSolidColorBrush;
        use crate::media::Colors;
        use crate::rendering::composition::server::IDirtyRectTracker;
        use crate::rendering::composition::test_compositor::TestCompositor;
        use crate::{Matrix, Vector, Vector3D};

        let tc = TestCompositor::new();
        let root = tc.compositor.create_container_visual();
        root.set_size(Vector::new(200.0, 200.0));

        // Zero SpriteVisual/SolidColorVisual -> zero-walk fast path flag stays false.
        tc.run_jobs();
        let server_root = tc.server::<ServerCompositionVisual>(root.server());
        assert!(
            !server_root
                .compositor()
                .expect("server compositor")
                .has_opaque_occluder_visuals()
        );

        // Translucent background visual at [20, 20, 120, 120] (not an occluder itself).
        let bg = tc.compositor.create_solid_color_visual();
        bg.set_color(crate::media::Color::new(200, 255, 0, 0));
        bg.set_offset(Vector3D::new(20.0, 20.0, 0.0));
        bg.set_size(Vector::new(100.0, 100.0));

        // Ancestor container with an opacity mask wraps an opaque foreground visual.
        let masked_parent = tc.compositor.create_container_visual();
        masked_parent.set_size(Vector::new(200.0, 200.0));
        masked_parent.set_opacity_mask(Some(Rc::new(ImmutableSolidColorBrush::new(
            Colors::WHITE,
        ))));
        let masked_fg = tc.compositor.create_solid_color_visual();
        masked_fg.set_color(Colors::BLUE);
        masked_fg.set_size(Vector::new(200.0, 200.0));
        masked_parent.children().add((*masked_fg).clone());

        // Foreground visual with NaN opacity must never act as an occluder.
        let nan_fg = tc.compositor.create_solid_color_visual();
        nan_fg.set_color(Colors::GREEN);
        nan_fg.set_opacity(f32::NAN);
        nan_fg.set_size(Vector::new(200.0, 200.0));

        root.children().add((*bg).clone());
        root.children().add(masked_parent.clone());
        root.children().add((*nan_fg).clone());
        tc.run_jobs();

        assert!(
            server_root
                .compositor()
                .expect("server compositor")
                .has_opaque_occluder_visuals()
        );
        let server_bg = tc.server::<ServerCompositionVisual>(bg.server());
        let bounds = LtrbRect::new(0.0, 0.0, 200.0, 200.0);
        let dirty_tracker = Rc::new(super::super::SingleDirtyRectTracker::new());
        dirty_tracker.initialize(bounds);
        server_root.update_root(dirty_tracker.clone(), Matrix::IDENTITY, bounds);
        dirty_tracker.finalize_frame(bounds);

        let plan = compute_opaque_occlusion_plan(
            &server_root,
            Matrix::IDENTITY,
            bounds,
            &dirty_tracker.dirty_pixel_region(),
            false,
        );
        assert_eq!(plan.occluder_count, 0, "masked and NaN visuals must not occlude");
        assert!(!plan.is_occluded(&server_bg));

        // Now add an opaque foreground occluder PLUS a SpriteVisual with a backdrop brush:
        // backdrop brush must abort occlusion culling for the entire frame!
        let opaque_fg = tc.compositor.create_solid_color_visual();
        opaque_fg.set_color(Colors::BLACK);
        opaque_fg.set_size(Vector::new(200.0, 200.0));
        let backdrop_sprite = tc.compositor.create_sprite_visual();
        backdrop_sprite.set_size(Vector::new(200.0, 200.0));
        let backdrop_brush = tc.compositor.create_backdrop_brush();
        backdrop_sprite.set_brush(Some((*backdrop_brush).clone()));
        root.children().add((*opaque_fg).clone());
        root.children().add((*backdrop_sprite).clone());
        tc.run_jobs();

        server_root.update_root(dirty_tracker.clone(), Matrix::IDENTITY, bounds);
        dirty_tracker.finalize_frame(bounds);
        let backdrop_plan = compute_opaque_occlusion_plan(
            &server_root,
            Matrix::IDENTITY,
            bounds,
            &dirty_tracker.dirty_pixel_region(),
            false,
        );
        assert!(
            backdrop_plan.aborted_for_backdrop,
            "SpriteVisual with CompositionBackdropBrush must abort occlusion culling"
        );
        assert!(!backdrop_plan.is_occluded(&server_bg));
    }
}
