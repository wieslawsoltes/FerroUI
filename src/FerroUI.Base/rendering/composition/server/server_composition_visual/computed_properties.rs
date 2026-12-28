use super::ServerCompositionVisual;
use crate::platform::LtrbRect;
use crate::Matrix;
use std::rc::Rc;

impl ServerCompositionVisual {
    pub fn own_transform(&self) -> Option<Matrix> {
        self.own_transform.get()
    }

    pub fn sub_tree_bounds(&self) -> Option<LtrbRect> {
        self.sub_tree_bounds.get()
    }

    pub fn transformed_sub_tree_bounds(&self) -> Option<LtrbRect> {
        self.transformed_sub_tree_bounds.get()
    }

    pub fn compute_own_content_bounds(&self) -> Option<LtrbRect> {
        let bounds = self.content.compute_own_content_bounds(self);
        // The backdrop effect is drawn in the layout rect, also when the visual has no content
        // there.
        if self.has_layout_bounds_backdrop() {
            let size = self.size();
            if size.x > 0.0 && size.y > 0.0 {
                return LtrbRect::full_union(bounds, Some(LtrbRect::new(0.0, 0.0, size.x, size.y)));
            }
        }
        bounds
    }

    pub fn combined_transform_matrix(&self) -> Matrix {
        self.combined_transform_matrix.get()
    }

    /// Whether the visual or a visual of its subtree changed since the last
    /// update pass of its target: what a visual surface showing the subtree
    /// follows (not from upstream).
    pub fn has_pending_render_changes(&self) -> bool {
        self.is_dirty_for_render.get()
            || self.is_dirty_for_render_in_subgraph.get()
            || self.needs_bounding_box_update.get()
            || self.needs_to_add_extra_dirty_rect_to_dirty_region.get()
    }

    // WPF's cheatsheet
    //-----------------------------------------------------------------------------
    //  Node Operation   | NeedsToBe     | NeedsBBoxUpdate | HasNodeThat    | Visit
    //                   | AddedToDirty  | (parent chain)  | NeedsToBeAdded | child
    //                   | Region        |                 | ToDirtyRegion  |
    //                   |               |                 | (parent chain) |
    //=============================================================================
    //  Set transform    |   Y           |   Y             |   Y(N)
    //  -----------------+---------------+-----------------+-----------------------
    //  Set opacity      |   Y           |   N             |   Y(N)
    //  -----------------+---------------+-----------------+-----------------------
    //  Set clip         |   Y           |   Y             |   Y(N)
    //  -----------------+---------------+-----------------+-----------------------
    //  AttachRenderData |   Y           |   Y             |   Y(N)
    //  -----------------+---------------+-----------------+-----------------------
    //  FreeRenderData   |   Y           |   Y             |   Y(N)
    //  -----------------+---------------+-----------------+-----------------------
    //  InsertChild      |   N           |   Y             |   Y
    //                   |   Y(child)    |   N             |   Y(N)
    //  -----------------+---------------+-----------------+-----------------------
    //  InsertChildAt    |   N           |   Y             |   Y
    //                   |   Y(child)    |   N             |   Y(N)
    //  -----------------+---------------+-----------------+-----------------------
    //  ZOrderChild      |   N           |   N             |   Y
    //                   |   Y(child)    |   N             |   Y(N)
    //  -----------------+---------------+-----------------+-----------------------
    //  ReplaceChild     |   Y           |   Y             |   Y(N)
    //  -----------------+---------------+-----------------+-----------------------
    //  RemoveChild      |   Y           |   Y             |   Y(N)
    pub(super) fn propagate_flags(
        &self,
        needs_bounding_box_update: bool,
        dirty_for_render: bool,
        additional_dirty_region: bool,
    ) {
        self.with_root(|root| root.request_update());
        // A loop: a tree may be deeper than the stack of the render thread. Mostly the parent knows, and is only asked.
        let is_dirty_for_render_in_subgraph = additional_dirty_region || dirty_for_render;
        let mut told = self.tell_parent(needs_bounding_box_update, is_dirty_for_render_in_subgraph);
        while let Some(visual) = told {
            told = visual.tell_parent(needs_bounding_box_update, is_dirty_for_render_in_subgraph);
        }

        self.needs_bounding_box_update.set(self.needs_bounding_box_update.get() | needs_bounding_box_update);
        self.is_dirty_for_render.set(self.is_dirty_for_render.get() | dirty_for_render);

        // If node itself is dirty for render, we don't need to keep track of extra dirty rects
        let has_extra_dirty_rect = self.needs_to_add_extra_dirty_rect_to_dirty_region.get() || additional_dirty_region;
        self.needs_to_add_extra_dirty_rect_to_dirty_region.set(!dirty_for_render && has_extra_dirty_rect);
        // The layer of a root needs them all the same: what is dirty is the place the layer is drawn at.
        if dirty_for_render && has_extra_dirty_rect {
            self.invalidate_own_layer();
        }
    }

    /// Tells the parent that something below it changed. Returns it where that is new to it: its own parent is to be told, too.
    fn tell_parent(
        &self,
        needs_bounding_box_update: bool,
        is_dirty_for_render_in_subgraph: bool,
    ) -> Option<Rc<ServerCompositionVisual>> {
        self.with_parent(|parent| {
            // The table of the parent's children says which of them the update pass comes to (not
            // from upstream; section 9.48): this one, and every visual above that gets a flag here.
            parent.child_is_dirty(self);
            let is_new = (needs_bounding_box_update && !parent.needs_bounding_box_update.get())
                || (is_dirty_for_render_in_subgraph && !parent.is_dirty_for_render_in_subgraph.get());
            if !is_new {
                return None;
            }
            parent.needs_bounding_box_update.set(parent.needs_bounding_box_update.get() | needs_bounding_box_update);
            parent
                .is_dirty_for_render_in_subgraph
                .set(parent.is_dirty_for_render_in_subgraph.get() | is_dirty_for_render_in_subgraph);
            parent.rc()
        })
        .flatten()
    }

    /// What the visual shows itself changed, and where it was is not known any more: the layer that a bitmap cache keeps of it is drawn
    /// again. The update pass adds a root that is dirty for render to the region around its cache alone.
    fn invalidate_own_layer(&self) {
        if let Some(cache) = self.cache() {
            cache.invalidate_properties();
        }
    }

    pub fn recompute_own_properties(&self) {
        let delay_flags = self.delay_propagate_flags.get();
        let mut set_dirty_bounds =
            self.content_changed.get() || (delay_flags & super::DELAY_PROPAGATE_NEEDS_BOUNDS_UPDATE != 0);
        let mut set_dirty_for_render =
            self.content_changed.get() || (delay_flags & super::DELAY_PROPAGATE_IS_DIRTY_FOR_RENDER != 0);
        let set_has_extra_dirty_rect = delay_flags & super::DELAY_PROPAGATE_HAS_EXTRA_DIRTY_RECTS != 0;

        // As upstream: the bounds-update flag is not part of this reset.
        self.delay_propagate_flags.set(
            delay_flags
                & !(super::DELAY_PROPAGATE_IS_DIRTY_FOR_RENDER | super::DELAY_PROPAGATE_HAS_EXTRA_DIRTY_RECTS),
        );

        self.enqueued_for_own_properties_recompute.set(false);
        if self.own_bounds_dirty.get() {
            self.invalidate_own_layer();
            self.own_content_bounds
                .set(self.compute_own_content_bounds().and_then(LtrbRect::null_if_zero_size));
            set_dirty_for_render = true;
            set_dirty_bounds = true;
        } else if self.draw_items_dirty() {
            // The drawing items changed and nothing else of the content: the bounds follow
            // them, and the visual is not drawn again for it (section 9.42).
            let bounds = self.compute_own_content_bounds().and_then(LtrbRect::null_if_zero_size);
            if bounds != self.own_content_bounds.get() {
                self.own_content_bounds.set(bounds);
                set_dirty_bounds = true;
            }
        }

        if self.clip_size_dirty.get() {
            let mut clip = self.props.base().with_clip(|clip| clip.map(|clip| LtrbRect::from_rect(clip.bounds())));
            if self.clip_to_bounds() {
                let size = self.size();
                let bounds = LtrbRect::new(0.0, 0.0, size.x, size.y);
                clip = Some(match clip {
                    Some(clip) => clip.intersect_or_empty(bounds),
                    None => bounds,
                });
            }
            // The WinUI clip object (not from upstream): the bounds of the
            // area it leaves visible.
            if let Some(shape) = self.composition_clip_shape() {
                let bounds = shape.bounds();
                clip = Some(match clip {
                    Some(clip) => clip.intersect_or_empty(bounds),
                    None => bounds,
                });
            }

            if self.own_clip_rect.get() != clip {
                self.own_clip_rect.set(clip);
                set_dirty_for_render = true;
                set_dirty_bounds = true;
            }
        }

        let mut has_moved = false;
        if self.combined_transform_dirty.get() {
            // With the WinUI members (the relative adjustments, the rotation
            // axis, pixel snapping) applied; a visual with a
            // `ParentForTransform` is completed by the adorner pass, and so is
            // an adorner, whose own transform is not where what it follows is.
            let transform = self.compute_own_transform_from_properties(self.transform_matrix());
            let before = self.own_transform.get();
            let is_same = self.transform_dirty_by_size.replace(false) && before == transform;
            self.set_own_transform(transform);
            if self.has_parent_for_transform() || self.has_adorned_visual() {
                self.adorner_helper_enqueue_for_adorner_update();
            }

            if !is_same {
                // Not upstream: what it shows may be moved in the layer (section 9.152).
                has_moved = self.transform_changed(before, set_dirty_for_render || self.composition_fields_dirty.get());
                set_dirty_for_render |= !has_moved;
                set_dirty_bounds = true;
            }
        }
        if self.combined_transform_dirty.get() || self.clip_size_dirty.get() {
            // Told for a new size and another clip, too: an adorner is cut by what cuts the visual it is for.
            self.att_helper_combined_transform_changed();
        }

        set_dirty_for_render |= self.composition_fields_dirty.get();

        self.own_bounds_dirty.set(false);
        self.clip_size_dirty.set(false);
        self.combined_transform_dirty.set(false);
        self.composition_fields_dirty.set(false);
        if has_moved {
            return self.propagate_move(set_has_extra_dirty_rect);
        }
        self.propagate_flags(set_dirty_bounds, set_dirty_for_render, set_has_extra_dirty_rect);
    }
}
