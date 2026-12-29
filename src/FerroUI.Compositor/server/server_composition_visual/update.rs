use super::moves::{Move, Moves};
use super::walker::{walk, IServerTreeVisitor, TreeWalkContext};
use super::ServerCompositionVisual;
use crate::platform::LtrbRect;
use crate::server::{CompositorPools, IDirtyRectCollector};
use crate::Matrix;
use std::rc::Rc;

#[cfg(any(test, feature = "testing"))]
crate::ferro_thread_local! {
    /// How many trees the update pass walked.
    static UPDATE_WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many trees the update pass walked since the last call.
#[cfg(any(test, feature = "testing"))]
pub fn take_update_walks() -> usize {
    UPDATE_WALKS.with(|walks| walks.replace(0))
}

struct UpdateContext<'a> {
    context: TreeWalkContext,
    dirty_region: Rc<dyn IDirtyRectCollector>,
    dirty_region_disable_count: i32,
    dirty_region_disable_count_stack: Vec<i32>,
    dirty_region_collector_stack: Vec<Rc<dyn IDirtyRectCollector>>,
    /// The visuals whose pixels may be moved (not from upstream; section 9.152), and the one the
    /// walk is in.
    moves: Option<&'a Moves>,
    moving: Option<Move>,
}

impl<'a> UpdateContext<'a> {
    fn new(
        pools: &CompositorPools,
        dirty_rects: Rc<dyn IDirtyRectCollector>,
        transform: Matrix,
        clip: LtrbRect,
        moves: Option<&'a Moves>,
    ) -> Self {
        Self {
            dirty_region: dirty_rects,
            context: TreeWalkContext::new(pools, transform, clip),
            dirty_region_disable_count: 0,
            dirty_region_disable_count_stack: pools.int_stack_pool.rent(),
            dirty_region_collector_stack: pools.dirty_rect_collector_stack_pool.rent(),
            moves,
            moving: None,
        }
    }

    /// The walk comes to `node`, which moved: whether its pixels may be moved. Not when it is drawn
    /// again for something above it, in a cache, or as a part of another one that is moved.
    fn begin_move(&mut self, node: &Rc<ServerCompositionVisual>) -> bool {
        if self.moving.is_some() || self.are_dirty_regions_disabled() || !self.dirty_region_collector_stack.is_empty() {
            return false;
        }
        self.moving = self.moves.and_then(|moves| moves.begin(node, self.context.transform, self.context.clip));
        self.moving.is_some()
    }

    fn add_rect(&self, rect: LtrbRect) {
        crate::perf_count!(RenderDirtyRectsAdded);
        if let Some(moves) = self.moves.filter(|_| self.dirty_region_collector_stack.is_empty()) {
            moves.changed(rect, self.moving.as_ref());
        }
        self.dirty_region.add_rect(rect);
    }

    fn are_dirty_regions_disabled(&self) -> bool {
        self.dirty_region_disable_count != 0
    }

    fn push_cache_if_needed(&mut self, visual: &ServerCompositionVisual) {
        if let Some(cache) = visual.cache() {
            let collector: Rc<dyn IDirtyRectCollector> = cache;
            self.dirty_region_collector_stack.push(std::mem::replace(&mut self.dirty_region, collector));
            self.dirty_region_disable_count_stack.push(self.dirty_region_disable_count);
            self.dirty_region_disable_count = 0;
            self.context.push_set_transform(Matrix::IDENTITY);
            self.context.reset_clip(LtrbRect::INFINITE);
        }
    }

    fn pop_cache_if_needed(&mut self, visual: &ServerCompositionVisual) {
        if let Some(cache) = visual.cache() {
            self.context.pop_clip();
            self.context.pop_transform();
            self.dirty_region = self.dirty_region_collector_stack.pop().expect("a collector was pushed");
            self.dirty_region_disable_count = self.dirty_region_disable_count_stack.pop().expect("a count was pushed");
            if cache.is_dirty() {
                self.add_to_dirty_region(visual.sub_tree_bounds.get());
            }
        }
    }

    /// Whether `node` is drawn again as a whole. One of which nothing was seen before and nothing is now has no place that is drawn again,
    /// neither itself nor below it (not from upstream, which draws it; section 9.190).
    fn is_drawn_whole(node: &ServerCompositionVisual) -> bool {
        if node.shows_nothing() {
            return node.is_dirty_for_render.get() && !node.showed_nothing();
        }
        // The content says whether it has an effect (the default is that of the visual).
        node.is_dirty_for_render.get() || (node.is_dirty_for_render_in_subgraph.get() && node.content.has_effect(node))
    }

    fn need_to_push_bounds_affecting_properties(node: &ServerCompositionVisual) -> bool {
        node.is_dirty_for_render_in_subgraph.get()
            || node.needs_to_add_extra_dirty_rect_to_dirty_region.get()
            || node.content_changed.get()
    }

    fn finalize_subtree_bounds(node: &ServerCompositionVisual) {
        // WPF simply removes drawing commands from every visual in invisible subtree (on UI thread).
        // We set the bounds to null when computing subtree bounds for invisible nodes.
        if !node.visible() {
            node.sub_tree_bounds.set(None);
        }

        if let Some(mut bounds) = node.sub_tree_bounds.get() {
            if let Some(padding) = node.effect_padding() {
                bounds = bounds.inflate(padding);
                node.sub_tree_bounds.set(Some(bounds));
            }
            // What the content adds around its subtree (not from upstream).
            if let Some(padding) = node.content.sub_tree_bounds_padding(node) {
                bounds = bounds.inflate(padding);
                node.sub_tree_bounds.set(Some(bounds));
            }

            if let Some(clip) = node.own_clip_rect.get() {
                node.sub_tree_bounds.set(bounds.intersect_or_null(clip));
            }
        }

        match (node.sub_tree_bounds.get(), node.own_transform.get()) {
            (None, _) => node.transformed_sub_tree_bounds.set(None),
            (Some(bounds), Some(transform)) => {
                node.transformed_sub_tree_bounds.set(Some(bounds.transform_to_aabb(transform)))
            }
            (Some(bounds), None) => node.transformed_sub_tree_bounds.set(Some(bounds)),
        }

        // The bounds are final: the readback takes them from here.
        node.snapshot_for_readback_update();
    }

    fn add_to_dirty_region(&self, bounds: Option<LtrbRect>) {
        let Some(bounds) = bounds else { return };
        if self.dirty_region_disable_count != 0 {
            return;
        }

        let transformed_raw = bounds.transform_to_aabb(self.context.transform);
        if !transformed_raw.is_well_ordered() {
            self.add_rect(transformed_raw);
            return;
        }
        let transformed = transformed_raw.intersect_or_empty(self.context.clip);
        if transformed.is_zero_size() {
            return;
        }

        self.add_rect(transformed);
    }

    fn push_bounds_affecting_properties(&mut self, node: &ServerCompositionVisual) {
        if let Some(transform) = node.own_transform.get() {
            self.context.push_transform(transform);
        }

        if let Some(clip) = node.own_clip_rect.get() {
            self.context.push_clip(clip.transform_to_aabb(self.context.transform));
        }
    }

    fn pop_bounds_affecting_properties(&mut self, node: &ServerCompositionVisual) {
        if node.own_transform.get().is_some() {
            self.context.pop_transform();
        }
        if node.own_clip_rect.get().is_some() {
            self.context.pop_clip();
        }
    }

    fn dispose(self, pools: &CompositorPools) {
        pools.int_stack_pool.return_stack(self.dirty_region_disable_count_stack);
        pools.dirty_rect_collector_stack_pool.return_stack(self.dirty_region_collector_stack);
        self.context.dispose(pools);
    }
}

impl IServerTreeVisitor for UpdateContext<'_> {
    fn pre_subgraph(&mut self, node: &Rc<ServerCompositionVisual>) -> bool {
        crate::perf_count!(RenderUpdateVisualsVisited);
        if node.is_dirty_for_render.get() {
            crate::perf_count!(RenderVisualsDirty);
        }
        let visit_children = node.is_dirty_for_render_in_subgraph.get() || node.needs_bounding_box_update.get();

        // One that only moved (not from upstream; section 9.152): what changed below it is added at
        // its new place, and it is not drawn again itself.
        if node.has_moved_only() {
            node.set_has_moved_only(false);
            if !node.is_dirty_for_render.get() && !node.shows_nothing() && !self.begin_move(node) {
                node.is_dirty_for_render.set(true);
            }
        }

        // Any inner subtree or content change invalidates an automatic kept GPU surface (#821);
        // own-transform/offset/opacity/clip changes leave these flags false so the surface stays hot.
        if node.is_kept_surface_tracked()
            && (node.is_dirty_for_render_in_subgraph.get()
                || node.content_changed.get()
                || node.draw_items_dirty()
                || node.needs_to_add_extra_dirty_rect_to_dirty_region.get())
        {
            node.invalidate_kept_surface();
        }

        // If this node has an alpha mask an we caused its inner bounds to change
        // then treat the node as if _isDirtyForRender was set.
        if node.needs_bounding_box_update.get() && node.has_opacity_mask() {
            node.is_dirty_for_render.set(true);
        }

        // Special handling for effects: just add the entire node's old subtree bounds as a dirty region
        // WPF does this because they had legacy effects with non-affine transforms, we do this because
        // it's something to be done in the future (maybe)
        if Self::is_drawn_whole(node) {
            // If bounds haven't actually changed, there is no point in adding them now since they will be added
            // again in PostSubgraph.
            if node.needs_bounding_box_update.get() && !self.are_dirty_regions_disabled() {
                // We add this node's bbox to the dirty region. Alternatively we could walk the sub-graph and add the
                // bbox of each node's content to the dirty region. Note that this is much harder to do because if the
                // transform changes we don't know anymore the old transform. We would have to use to a two phased dirty
                // region algorithm.
                self.add_to_dirty_region(node.transformed_sub_tree_bounds.get());
            }

            // If we added a node in the parent chain to the bbox we don't need to add anything below this node
            // to the dirty region.
            self.dirty_region_disable_count += 1;
        }
        if node.shows_nothing() {
            self.dirty_region_disable_count += 1;
        }

        // If a node in the sub-graph of this node is dirty for render and we haven't collected the bbox of one of pNode's
        // ascendants as dirty region, then we need to maintain the transform and clip stack so that we have a world transform
        // when we need to collect the bbox of the descendant node that is dirty for render.  If something has changed
        // in the contents or subgraph, we need to update the cache on this node.
        if Self::need_to_push_bounds_affecting_properties(node) {
            // Dirty regions will be enabled if we haven't collected an ancestor's bbox or if they were re-enabled
            // by an ancestor's cache.
            if !self.are_dirty_regions_disabled() {
                self.push_bounds_affecting_properties(node);
            }

            self.push_cache_if_needed(node);
        }

        if node.needs_bounding_box_update.get() {
            // This node's bbox needs to be updated. We start out by setting his bbox to the bbox of its content. All its
            // children will union their bbox into their parent's bbox. PostSubgraph will clip the bbox and transform it
            // to outer space.
            // Bounds that depend on other visuals are taken now (not from
            // upstream: a redirect visual covers its source).
            if node.content.has_update_pass_content_bounds() {
                node.own_content_bounds
                    .set(node.compute_own_content_bounds().and_then(LtrbRect::null_if_zero_size));
            }
            node.sub_tree_bounds.set(node.own_content_bounds.get());
        }

        visit_children
    }

    fn next_child(&mut self, container: &Rc<ServerCompositionVisual>, from: usize, _count: usize) -> usize {
        // A child without a flag has nothing for the pass: neither it nor the pass changes by a
        // visit, but for the bounds of the child united into those of the container, which
        // `post_subgraph` of the container takes from the table.
        container.children().map_or(from, |children| children.next_dirty_child(from))
    }

    fn post_subgraph(&mut self, node: &Rc<ServerCompositionVisual>, container: Option<&Rc<ServerCompositionVisual>>) {
        let bounds_updated = node.needs_bounding_box_update.get();
        if bounds_updated {
            // The children the table left out (not from upstream; section 9.48): their bounds
            // are united as those of the visited ones were.
            if let Some(bounds) = node.children().and_then(|children| children.bounds_of_children()) {
                node.sub_tree_bounds.set(LtrbRect::full_union(node.sub_tree_bounds.get(), bounds));
            }
            //
            // If pNode's bbox got recomputed it is at this point still in inner
            // space. We need to apply the clip and transform.
            //
            Self::finalize_subtree_bounds(node);
        }

        //
        // Update state on the parent node if we have a parent. Only that of the root of the walk is read from it.
        debug_assert!(container.is_none_or(|container| node.with_parent(|parent| std::ptr::eq(parent, &**container)) == Some(true)));
        let above_root = if container.is_none() { node.parent() } else { None };
        if let Some(parent) = container.or(above_root.as_ref()) {
            // Update the bounding box on the parent.
            if parent.needs_bounding_box_update.get() {
                parent
                    .sub_tree_bounds
                    .set(LtrbRect::full_union(parent.sub_tree_bounds.get(), node.transformed_sub_tree_bounds.get()));
            }
            // The table of the parent's children: the pass was here, and the bounds are these.
            if let Some(children) = parent.children() {
                children.child_is_updated(node, bounds_updated.then(|| node.transformed_sub_tree_bounds.get()));
            }
        }

        //
        // If there are additional dirty regions, pick them up. (Additional dirty regions are
        // specified before the tranform, i.e. in inner space, hence we have to pick them
        // up before we pop the transform from the transform stack.
        //
        if node.needs_to_add_extra_dirty_rect_to_dirty_region.get() {
            self.add_to_dirty_region(Some(node.extra_dirty_rect.get()));
        }

        // The drawing items that changed (not from upstream; section 9.42): where each was
        // and is, in the space of the node as the extra dirty rect. A node that is dirty for
        // render has its bounds in the region already; its items only forget their changes.
        if node.take_draw_items_dirty() {
            if let Some(items) = node.content.draw_items() {
                let add = node.needs_to_add_extra_dirty_rect_to_dirty_region.get()
                    && !self.are_dirty_regions_disabled();
                let child_bounds = |child: usize| {
                    let bounds = node.children()?.list().get(child)?.transformed_sub_tree_bounds()?;
                    // One that paints what is behind it reads that beyond its bounds.
                    Some(if node.is_among_backdrops() { LtrbRect::INFINITE } else { bounds })
                };
                items.drain_dirty_rects(&child_bounds, &mut |rect| {
                    if add {
                        self.add_to_dirty_region(Some(rect));
                    }
                });
            }
        }

        // The child visuals that passed each other (not from upstream; section 9.189): what both of the two cover.
        if node.take_children_passed() {
            let is_everywhere = node.is_among_backdrops();
            // Where one of two came or moved it is drawn again itself, and one that left has no bounds here.
            let (children, passed) = node.children().map(|children| (children.list(), children.take_passed())).unwrap_or_default();
            let bounds = |child: u32| children[child as usize].transformed_sub_tree_bounds();
            for pairs in passed.chunk_by(|a, b| a.0 == b.0) {
                let Some(one) = bounds(pairs[0].0) else { continue };
                for other in pairs.iter().filter_map(|pair| bounds(pair.1)) {
                    // One that paints what is behind it reads that beyond its bounds.
                    self.add_to_dirty_region(if is_everywhere { Some(one.union(other)) } else { one.intersect_or_null(other) });
                }
            }
        }

        // If we pushed transforms here, we need to pop them again.  If we're handling a cache we need
        // to finish handling it here as well.
        if Self::need_to_push_bounds_affecting_properties(node) {
            self.pop_cache_if_needed(node);

            if !self.are_dirty_regions_disabled() {
                self.pop_bounds_affecting_properties(node);
            }
        }

        // Special handling for effects: just add the entire node's old subtree bounds as a dirty region
        // WPF does this because they had legacy effects with non-affine transforms, we do this because
        // it's something to be done in the future (maybe)
        // As in PreSubgraph, so the counts stay balanced.
        if node.shows_nothing() {
            self.dirty_region_disable_count -= 1;
        }
        if Self::is_drawn_whole(node) {
            self.dirty_region_disable_count -= 1;
            self.add_to_dirty_region(node.transformed_sub_tree_bounds.get());
        }

        if self.moving.as_ref().is_some_and(|moving| Rc::ptr_eq(&moving.visual, node)) {
            if let (Some(moves), Some(moved)) = (self.moves, self.moving.take()) {
                moves.end(moved, self.context.transform);
            }
        }

        node.set_showed_nothing(node.shows_nothing());
        node.is_dirty_for_render.set(false);
        node.is_dirty_for_render_in_subgraph.set(false);
        node.needs_bounding_box_update.set(false);
        node.needs_to_add_extra_dirty_rect_to_dirty_region.set(false);
        node.content_changed.set(false);
    }
}

impl ServerCompositionVisual {
    pub fn update_root(self: &Rc<Self>, tracker: Rc<dyn IDirtyRectCollector>, transform: Matrix, clip: LtrbRect) {
        // As at a child of a table: where nothing changed in the visual or below it, a visit changes nothing. That is most ticks.
        if self.update_pass_comes_here() {
            self.update_root_with_moves(tracker, transform, clip, None);
        }
    }

    /// The update pass, which finds the visuals whose pixels can be moved among those of `moves`.
    pub(in crate::server) fn update_root_with_moves(
        self: &Rc<Self>,
        tracker: Rc<dyn IDirtyRectCollector>,
        transform: Matrix,
        clip: LtrbRect,
        moves: Option<&Moves>,
    ) {
        let Some(compositor) = self.compositor() else { return };
        #[cfg(any(test, feature = "testing"))]
        UPDATE_WALKS.with(|walks| walks.set(walks.get() + 1));
        let pools = compositor.pools();
        if let Some(moves) = moves {
            moves.begin_pass(clip);
        }
        let mut context = UpdateContext::new(pools, tracker, transform, clip, moves);
        walk(&mut context, self, pools);
        context.dispose(pools);
    }
}
