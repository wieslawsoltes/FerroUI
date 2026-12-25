use super::ServerCompositionVisual;
use crate::platform::LtrbRect;
use crate::rendering::composition::generated::{CompositionVisualChangedFields as F, ServerCompositionVisualProps as P};
use crate::rendering::composition::server::CompositionProperty;
use std::rc::Rc;

const COMPOSITION_FIELDS_MASK: F = F::OPACITY
    .union(F::OPACITY_ANIMATED)
    .union(F::OPACITY_MASK_BRUSH)
    .union(F::CLIP)
    .union(F::CLIP_TO_BOUNDS)
    .union(F::CLIP_TO_BOUNDS_ANIMATED)
    .union(F::SIZE)
    .union(F::SIZE_ANIMATED)
    .union(F::RENDER_OPTIONS)
    .union(F::TEXT_OPTIONS)
    .union(F::EFFECT)
    .union(F::BACKDROP_EFFECT)
    .union(F::BACKDROP_EFFECT_BOUNDS_SOURCE)
    .union(F::BACKDROP_EFFECT_CACHE)
    .union(F::COMPOSITION_CLIP)
    .union(WINUI_SIZE_FIELDS_MASK);

/// The WinUI size adjustment (not from upstream): it changes the size of the
/// visual as `Size` does.
const WINUI_SIZE_FIELDS_MASK: F = F::RELATIVE_SIZE_ADJUSTMENT.union(F::RELATIVE_SIZE_ADJUSTMENT_ANIMATED);

/// The WinUI members that change the transform of the visual (not from
/// upstream).
const WINUI_TRANSFORM_FIELDS_MASK: F = F::ROTATION_AXIS
    .union(F::ROTATION_AXIS_ANIMATED)
    .union(F::RELATIVE_OFFSET_ADJUSTMENT)
    .union(F::RELATIVE_OFFSET_ADJUSTMENT_ANIMATED)
    .union(F::IS_PIXEL_SNAPPING_ENABLED)
    .union(F::PARENT_FOR_TRANSFORM)
    .union(WINUI_SIZE_FIELDS_MASK);

const OWN_BOUNDS_UPDATE_FIELDS_MASK: F = F::CLIP
    .union(F::CLIP_TO_BOUNDS)
    .union(F::CLIP_TO_BOUNDS_ANIMATED)
    .union(F::SIZE)
    .union(F::SIZE_ANIMATED)
    .union(F::EFFECT)
    .union(F::BACKDROP_EFFECT)
    .union(F::BACKDROP_EFFECT_BOUNDS_SOURCE)
    .union(F::COMPOSITION_CLIP)
    .union(WINUI_SIZE_FIELDS_MASK);

const COMBINED_TRANSFORM_FIELDS_MASK: F = F::SIZE
    .union(F::SIZE_ANIMATED)
    .union(F::ANCHOR_POINT)
    .union(F::ANCHOR_POINT_ANIMATED)
    .union(F::CENTER_POINT)
    .union(F::CENTER_POINT_ANIMATED)
    .union(F::ADORNED_VISUAL)
    .union(F::TRANSFORM_MATRIX)
    .union(F::SCALE)
    .union(F::SCALE_ANIMATED)
    .union(F::ROTATION_ANGLE)
    .union(F::ROTATION_ANGLE_ANIMATED)
    .union(F::ORIENTATION)
    .union(F::ORIENTATION_ANIMATED)
    .union(F::OFFSET)
    .union(F::OFFSET_ANIMATED)
    .union(F::TRANSLATION)
    .union(F::TRANSLATION_ANIMATED)
    .union(WINUI_TRANSFORM_FIELDS_MASK);

const CLIP_SIZE_DIRTY_MASK: F = F::SIZE
    .union(F::SIZE_ANIMATED)
    .union(F::CLIP_TO_BOUNDS)
    .union(F::CLIP)
    .union(F::CLIP_TO_BOUNDS_ANIMATED)
    .union(F::COMPOSITION_CLIP)
    .union(WINUI_SIZE_FIELDS_MASK);

/// What a bitmap cache renders of its own root into its layer (not from upstream). When the
/// layer is drawn, only the transform, the clip and the opacity of the root are applied
/// (`pre_subgraph` skips just those for the root of a cache); the opacity mask, the effect and the
/// render and text options of the root are in the cached pixels.
const CACHED_ROOT_FIELDS_MASK: F = F::OPACITY_MASK_BRUSH.union(F::EFFECT).union(F::RENDER_OPTIONS).union(F::TEXT_OPTIONS);

/// The content has drawing items: the render walk looks for them between the children.
const HAS_DRAW_ITEMS: u8 = 1;
/// Something of the drawing items changed since the update pass last took their changes.
const DRAW_ITEMS_DIRTY: u8 = 2;
/// The target's automatic kept-surface pool (#821) is tracking this visual.
const KEPT_SURFACE_TRACKED: u8 = 4;
/// Subtree content of a tracked visual changed since its kept surface was last valid (#821).
const KEPT_SURFACE_DIRTY: u8 = 8;
/// The visual is at another place than when it was last drawn, and that is all (section 9.152).
const MOVED_ONLY: u8 = 16;
/// Something below the visual cannot be in a kept surface of the visual ([`super::KeptSurfacePool::divide`]).
const KEPT_SURFACE_DIVIDED: u8 = 32;
/// Child visuals passed each other in the order they are painted in.
const CHILDREN_PASSED: u8 = 64;
/// Nothing of the visual was seen when the last update pass left it.
const SHOWED_NOTHING: u8 = 128;

const READBACK_DIRTY_MASK: F =
    COMBINED_TRANSFORM_FIELDS_MASK.union(F::ROOT).union(F::VISIBLE).union(F::VISIBLE_ANIMATED);

impl ServerCompositionVisual {
    /// Whether another size of the visual is seen in its clip and its transform alone, which
    /// are compared with what they were (not from upstream, which draws a visual again for
    /// each new size; docs/porting/desktop-performance.md, section 9.131).
    fn is_drawn_the_same_at_any_size(&self) -> bool {
        !self.content.draws_by_size()
            && self.opacity_mask_brush().is_none()
            && self.effect().is_none()
            && self.backdrop_effect().is_none()
            && self.composition_clip().is_none()
            && self.adorned_visual().is_none()
            && self.parent_for_transform().is_none()
    }

    pub(super) fn on_fields_deserialized_core(&self, changed: F) {
        const SIZE: F = F::SIZE.union(F::SIZE_ANIMATED);
        // What may be drawn in another way.
        let drawn = if changed.intersects(SIZE) && self.is_drawn_the_same_at_any_size() {
            changed.difference(SIZE)
        } else {
            changed
        };
        if drawn.intersects(COMPOSITION_FIELDS_MASK) {
            self.trigger_composition_fields_dirty();
        }
        if drawn.intersects(COMBINED_TRANSFORM_FIELDS_MASK) {
            self.trigger_combined_transform_dirty();
        } else if changed.intersects(COMBINED_TRANSFORM_FIELDS_MASK) {
            self.trigger_combined_transform_dirty_by_size();
        }
        if changed.intersects(CLIP_SIZE_DIRTY_MASK) {
            self.trigger_clip_size_dirty();
        }

        // Not from upstream: the dirty rects of the root's own change go to the collector around
        // the cache, never into the cache, so without this the layer kept the old effect.
        if changed.intersects(CACHED_ROOT_FIELDS_MASK) {
            if let Some(cache) = self.cache() {
                cache.invalidate_properties();
            }
            self.invalidate_kept_surface();
        }

        if drawn.intersects(OWN_BOUNDS_UPDATE_FIELDS_MASK) {
            self.own_bounds_dirty.set(true);
            self.enqueue_own_properties_recompute();
        }

        if changed.intersects(READBACK_DIRTY_MASK) {
            self.enqueue_for_readback_update();
        }

        if changed.intersects(F::VISIBLE | F::VISIBLE_ANIMATED) {
            self.trigger_visible_dirty();
        }

        if changed.intersects((F::SIZE_ANIMATED | F::SIZE).union(WINUI_SIZE_FIELDS_MASK)) {
            self.content.size_changed(self);
            // The children whose offset or size follow it (WinUI).
            self.notify_children_of_size_change();
        }
    }

    pub(super) fn notify_animated_value_changed_core(&self, property: &'static CompositionProperty) {
        // base.NotifyAnimatedValueChanged: ValuesInvalidated() does nothing
        // for a visual.
        let is = |p: &CompositionProperty| p == property;
        let clip_to_bounds = is(P::id_of_clip_to_bounds_property().base());
        // The WinUI size adjustment changes the size as `Size` does.
        let size = is(P::id_of_size_property().base()) || is(P::id_of_relative_size_adjustment_property().base());

        let size_is_drawn = size && !self.is_drawn_the_same_at_any_size();

        let is_opacity = is(P::id_of_opacity_property().base());
        if clip_to_bounds || is_opacity || size_is_drawn {
            self.trigger_composition_fields_dirty();
        }
        if is_opacity && self.visible() {
            self.is_shown_or_hidden();
        }

        if size_is_drawn
            || is(P::id_of_anchor_point_property().base())
            || is(P::id_of_center_point_property().base())
            || is(P::id_of_adorned_visual_property().base())
            || is(P::id_of_transform_matrix_property().base())
            || is(P::id_of_scale_property().base())
            || is(P::id_of_rotation_angle_property().base())
            || is(P::id_of_orientation_property().base())
            || is(P::id_of_offset_property().base())
            || is(P::id_of_translation_property().base())
            || is(P::id_of_rotation_axis_property().base())
            || is(P::id_of_relative_offset_adjustment_property().base())
        {
            self.trigger_combined_transform_dirty();
        } else if size {
            self.trigger_combined_transform_dirty_by_size();
        }

        if clip_to_bounds || size {
            self.trigger_clip_size_dirty();
        }

        // The layout rect is part of the own content bounds of a layout-bounds backdrop visual.
        if size && self.has_layout_bounds_backdrop() {
            self.own_bounds_dirty.set(true);
            self.enqueue_own_properties_recompute();
        }

        if size {
            self.content.size_changed(self);
            self.notify_children_of_size_change();
        }

        if is(P::id_of_visible_property().base()) {
            self.is_shown_or_hidden();
            self.trigger_visible_dirty();
        }
    }

    pub(crate) fn trigger_composition_fields_dirty(&self) {
        self.composition_fields_dirty.set(true);
        self.enqueue_own_properties_recompute();
    }

    pub(crate) fn trigger_combined_transform_dirty(&self) {
        self.combined_transform_dirty.set(true);
        self.transform_dirty_by_size.set(false);
        self.enqueue_own_properties_recompute();
        self.enqueue_for_readback_update();
    }

    /// [`trigger_combined_transform_dirty`](Self::trigger_combined_transform_dirty) for a new
    /// size alone.
    fn trigger_combined_transform_dirty_by_size(&self) {
        let was_dirty = self.combined_transform_dirty.get();
        let by_size = !was_dirty || self.transform_dirty_by_size.get();
        self.trigger_combined_transform_dirty();
        self.transform_dirty_by_size.set(by_size);
    }

    pub(crate) fn trigger_clip_size_dirty(&self) {
        self.enqueue_own_properties_recompute();
        self.clip_size_dirty.set(true);
    }

    /// An animation may have shown the visual or hidden it, and all below it. Not where one above hides it whatever its own opacity is:
    /// an animation of that, which says this at each of its steps, would never rest there.
    fn is_shown_or_hidden(&self) {
        if let Some(compositor) = self.compositor().filter(|compositor| compositor.animations().has_resting()) {
            if !self.is_hidden_from_above() {
                compositor.animations().visibility_changed();
            }
        }
    }

    pub(crate) fn trigger_visible_dirty(&self) {
        self.enqueue_for_readback_update();
        self.enqueue_for_own_bounds_recompute();
    }

    pub(super) fn on_parent_changing_core(&self) {
        if let Some(parent) = self.parent() {
            // Not upstream, which leaves the bounds on the visual: they are in the space of the
            // parent the visual leaves, and that parent redraws them. Under its next parent, or
            // under the same one frames later, they are not where the visual is drawn, and the
            // update pass would redraw that place for nothing (docs/porting/
            // desktop-performance.md, section 9.32).
            if let Some(bounds) = self.transformed_sub_tree_bounds.take() {
                parent.add_extra_dirty_rect(bounds);
            }
        }
        self.att_helper_parent_changing();
        self.winui_members_parent_changing();
    }

    pub(super) fn on_parent_changed_core(&self) {
        if self.parent().is_some() {
            self.delay_propagate_flags.set(
                self.delay_propagate_flags.get()
                    | super::DELAY_PROPAGATE_NEEDS_BOUNDS_UPDATE
                    | super::DELAY_PROPAGATE_IS_DIRTY_FOR_RENDER,
            );
            self.enqueue_own_properties_recompute();
        }
        self.att_helper_parent_changed();
        self.winui_members_parent_changed();
    }

    /// The visual is painted before or after other child visuals or items of its parent than before, and need not have changed itself: it is drawn
    /// again with all that is under it (not from upstream, which draws nothing; docs/porting/desktop-performance.md, section 9.136).
    pub(crate) fn order_changed(&self) {
        self.delay_propagate_flags.set(self.delay_propagate_flags.get() | super::DELAY_PROPAGATE_IS_DIRTY_FOR_RENDER);
        self.enqueue_own_properties_recompute();
    }

    /// The two of each of `pairs`, by their numbers in `children`, are painted in the other order than before. The update pass, which knows where each is,
    /// adds what both of them cover to the dirty region.
    pub(crate) fn children_passed(&self, children: &[Rc<ServerCompositionVisual>], pairs: &[(u32, u32)]) {
        let Some(collection) = self.children().filter(|_| !pairs.is_empty()) else { return };
        collection.note_passed(pairs.iter().map(|(one, other)| (children[*one as usize].weak(), children[*other as usize].weak())));
        self.draw_item_flags.set(self.draw_item_flags.get() | CHILDREN_PASSED);
        self.something_below_changed();
    }

    /// Whether child visuals passed each other since the last call; the update pass asks.
    pub(super) fn take_children_passed(&self) -> bool {
        let flags = self.draw_item_flags.get();
        self.draw_item_flags.set(flags & !CHILDREN_PASSED);
        flags & CHILDREN_PASSED != 0
    }

    pub(crate) fn add_extra_dirty_rect(&self, rect: LtrbRect) {
        self.invalidate_kept_surface();
        // A rect of zero size is what a change of the drawing items left there: it has
        // nothing to unite with.
        let current = self.extra_dirty_rect.get();
        let has_extra = self.delay_propagate_flags.get() & super::DELAY_PROPAGATE_HAS_EXTRA_DIRTY_RECTS != 0;
        self.extra_dirty_rect.set(if has_extra && !current.is_zero_size() {
            current.union(rect)
        } else {
            rect
        });
        self.delay_propagate_flags
            .set(self.delay_propagate_flags.get() | super::DELAY_PROPAGATE_HAS_EXTRA_DIRTY_RECTS);
        self.enqueue_own_properties_recompute();
    }

    /// Whether the content has drawing items.
    #[inline]
    pub(crate) fn has_draw_items(&self) -> bool {
        self.draw_item_flags.get() & HAS_DRAW_ITEMS != 0
    }

    pub(crate) fn set_has_draw_items(&self, value: bool) {
        let flags = self.draw_item_flags.get();
        self.draw_item_flags.set(if value { flags | HAS_DRAW_ITEMS } else { flags & !HAS_DRAW_ITEMS });
    }

    /// Whether the drawing items changed since the last call; the update pass asks.
    pub(super) fn take_draw_items_dirty(&self) -> bool {
        let flags = self.draw_item_flags.get();
        self.draw_item_flags.set(flags & !DRAW_ITEMS_DIRTY);
        flags & DRAW_ITEMS_DIRTY != 0
    }

    pub(super) fn draw_items_dirty(&self) -> bool {
        self.draw_item_flags.get() & DRAW_ITEMS_DIRTY != 0
    }

    /// The drawing items of the content, when it has had any.
    pub(crate) fn draw_items(&self) -> Option<&super::ServerDrawItems> {
        self.content.draw_items()
    }

    /// Something of the drawing items of the content changed: the update pass adds where
    /// the changed items were and are to the dirty region, as the extra dirty rects of the
    /// visual, and the bounds of the content are computed again. The visual is not dirty for
    /// render: what else it shows is not drawn again for an item (section 9.42).
    pub(crate) fn content_items_changed(&self) {
        self.draw_item_flags.set(self.draw_item_flags.get() | DRAW_ITEMS_DIRTY);
        self.something_below_changed();
    }

    /// The update pass is to come here and to add rectangles that it finds itself, as extra dirty rects of the visual, which is not dirty for render.
    fn something_below_changed(&self) {
        self.invalidate_kept_surface();
        if self.delay_propagate_flags.get() & super::DELAY_PROPAGATE_HAS_EXTRA_DIRTY_RECTS == 0 {
            // A rect the update pass has not taken yet stays; one it took is not added again.
            if !self.needs_to_add_extra_dirty_rect_to_dirty_region.get() {
                self.extra_dirty_rect.set(LtrbRect::default());
            }
            self.delay_propagate_flags
                .set(self.delay_propagate_flags.get() | super::DELAY_PROPAGATE_HAS_EXTRA_DIRTY_RECTS);
        }
        self.enqueue_own_properties_recompute();
    }

    pub(crate) fn enqueue_for_own_bounds_recompute(&self) {
        self.own_bounds_dirty.set(true);
        self.enqueue_own_properties_recompute();
    }

    pub(crate) fn invalidate_content(&self) {
        self.invalidate_kept_surface();
        self.content_changed.set(true);
        self.enqueue_for_own_bounds_recompute();
    }

    /// Whether the visual moved since the last update pass, and the pass finds out whether its pixels can be moved.
    #[inline]
    pub(super) fn has_moved_only(&self) -> bool {
        self.draw_item_flags.get() & MOVED_ONLY != 0
    }

    #[inline]
    pub(super) fn set_has_moved_only(&self, value: bool) {
        let flags = self.draw_item_flags.get();
        self.draw_item_flags.set(if value { flags | MOVED_ONLY } else { flags & !MOVED_ONLY });
    }

    #[inline]
    pub(super) fn showed_nothing(&self) -> bool {
        self.draw_item_flags.get() & SHOWED_NOTHING != 0
    }

    #[inline]
    pub(super) fn set_showed_nothing(&self, value: bool) {
        let flags = self.draw_item_flags.get();
        self.draw_item_flags.set(if value { flags | SHOWED_NOTHING } else { flags & !SHOWED_NOTHING });
    }

    #[inline]
    pub(crate) fn is_kept_surface_tracked(&self) -> bool {
        self.draw_item_flags.get() & KEPT_SURFACE_TRACKED != 0
    }

    #[inline]
    pub(crate) fn set_kept_surface_tracked(&self) {
        self.draw_item_flags.set(self.draw_item_flags.get() | KEPT_SURFACE_TRACKED);
    }

    #[inline]
    pub(crate) fn is_kept_surface_dirty(&self) -> bool {
        self.draw_item_flags.get() & KEPT_SURFACE_DIRTY != 0
    }

    #[inline]
    pub(crate) fn clear_kept_surface_dirty(&self) {
        self.draw_item_flags.set(self.draw_item_flags.get() & !KEPT_SURFACE_DIRTY);
    }

    #[inline]
    pub(crate) fn clear_kept_surface_flags(&self) {
        self.draw_item_flags.set(self.draw_item_flags.get() & !(KEPT_SURFACE_TRACKED | KEPT_SURFACE_DIRTY));
    }

    /// Whether what is below the visual is looked at in parts, as the visual itself cannot be kept whole.
    #[inline]
    pub(crate) fn is_kept_surface_divided(&self) -> bool {
        self.draw_item_flags.get() & KEPT_SURFACE_DIVIDED != 0
    }

    #[inline]
    pub(crate) fn set_kept_surface_divided(&self, value: bool) {
        let flags = self.draw_item_flags.get();
        self.draw_item_flags.set(if value { flags | KEPT_SURFACE_DIVIDED } else { flags & !KEPT_SURFACE_DIVIDED });
    }

    /// Marks any automatic kept GPU surface for this visual dirty and drops its GPU layer (#821).
    #[inline]
    pub(crate) fn invalidate_kept_surface(&self) {
        let flags = self.draw_item_flags.get();
        if flags & KEPT_SURFACE_TRACKED == 0 {
            return;
        }
        self.draw_item_flags.set(flags | KEPT_SURFACE_DIRTY);
        if let Some(root) = self.root() {
            root.invalidate_kept_surface(self);
        }
    }

    fn enqueue_own_properties_recompute(&self) {
        if self.enqueued_for_own_properties_recompute.get() {
            return;
        }
        if let (Some(compositor), Some(this)) = (self.compositor(), self.rc()) {
            self.enqueued_for_own_properties_recompute.set(true);
            compositor.enqueue_visual_for_own_properties_update_pass(this);
        }
    }
}
