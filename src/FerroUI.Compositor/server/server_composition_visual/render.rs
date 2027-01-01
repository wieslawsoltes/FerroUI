use super::server_composition_visual_cache::{KeptPicture, KeptSurfacePool};
use super::places_below::{open_below_group, open_below_opacity};
use super::walker::{walk, IServerTreeVisitor, TreeWalkContext};
use super::{OwnDrawing, ServerCompositionVisual};
use crate::media::{EffectExtensions, RenderOptions, TextOptions};
use crate::platform::{IDrawingContextImpl, IPlatformRenderInterfaceContext, LtrbRect};
use crate::effects::{try_pop_custom_effect_graph_with, try_push_custom_effect_graph_with};
use crate::server::dirty_rects::InPlaces;
use crate::server::opaque_occlusion::{
    compute_opaque_occlusion_plan, OpaqueOcclusionPlan,
};
use crate::server::{
    render_scope, CompositorPools, IDirtyRectTracker, LitContent, ServerCompositionTarget, ServerDrawItems,
    ServerVisualRenderContext,
};
use crate::{Matrix, PixelRegion, PixelSize, Vector};
use smallvec::SmallVec;
use std::rc::Rc;

/// An opacity up to which nothing is drawn.
const UNSEEN_OPACITY: f64 = 0.003;

struct KeptTrackFrame {
    start_draws: u32,
    clean_ancestor: bool,
    ineligible_subtree: bool,
    child_cached: bool,
    /// What `render_scope::shown_from_behind` was when the walk came to the visual.
    shown_from_behind: u64,
}

pub(super) struct RenderContext<'a> {
    pub(super) canvas: &'a mut dyn IDrawingContextImpl,
    dirty_rects: Option<Rc<dyn IDirtyRectTracker>>,
    /// The rectangles the walk draws into, each drawing under a clip of its own; none for a walk that draws
    /// all that is in its clip (desktop-performance.md, section 9.150).
    places: Option<InPlaces<'a>>,
    /// What they made of the drawings they cut (`InPlaces::draw`).
    cuts: u32,
    /// Individual finalized dirty rectangles in world space (empty when using single clip).
    dirty_world_rects: SmallVec<[LtrbRect; 16]>,
    /// Cached walk-space dirty rects & origin for `(cached_walk_transform, cached_walk_clip)`
    /// so `next_child` transforms the rects once per container instead of once per child hit.
    cached_walk_valid: bool,
    cached_walk_straight: bool,
    cached_walk_transform: Matrix,
    cached_walk_clip: LtrbRect,
    cached_walk_rects: SmallVec<[LtrbRect; 16]>,
    cached_walk_origin: LtrbRect,
    pub(super) pools: &'a CompositorPools,
    render_children: bool,
    walk_context: TreeWalkContext,
    opacity_stack: Vec<f64>,
    opacity: f64,
    full_skip: bool,
    used_cache: bool,
    rendered_visuals: i32,
    visited_visuals: i32,
    pub(super) root_visual: Rc<ServerCompositionVisual>,
    skip_next_visual_transform: bool,
    rendering_to_bitmap_cache: bool,
    pub(super) adorner_pushed_clip_stack: Option<Vec<i32>>,
    pub(super) current_adorner_layer: Option<Rc<ServerCompositionVisual>>,
    /// The visual the render stops at (a backdrop render): it and
    /// everything after it in paint order are not drawn.
    stop_at: Option<*const ServerCompositionVisual>,
    /// Whether the render reached `stop_at`.
    stopped: bool,
    /// Whether the compositor has lights at all, asked once for the walk
    /// (not from upstream): without lights no visual looks for its light map.
    lights_registered: bool,
    /// Pooled spatial batch accumulator rented when `canvas.prefers_primitive_batches()` is true
    /// (Modernization Track 4).
    batch_accumulator: Option<crate::server::PrimitiveBatchAccumulator>,
    /// Horizontal Y-strip pixel bands when the canvas records per-band streams (#1364).
    band_y_bounds: SmallVec<[(i32, i32); 8]>,
    /// Stack of active 8-bit band masks saved/restored across visual subgraphs (#1364).
    band_mask_stack: SmallVec<[u8; 16]>,
    active_band_mask: u8,
    /// Target + GPU render context for automatic kept surfaces (#821); `None` when
    /// disabled, rendering into a cache, doing a backdrop replay, or on non-GPU backends.
    kept_target: Option<Rc<ServerCompositionTarget>>,
    kept_render_context: Option<Rc<dyn IPlatformRenderInterfaceContext>>,
    kept_scale: f64,
    kept_max_size: PixelSize,
    draws_replayed: u32,
    kept_stack: Vec<KeptTrackFrame>,
    /// The surface the visual the walk is at is drawn from.
    kept_picture: Option<KeptPicture>,
    /// The clip of that visual to its bounds is in the surface, and was not pushed.
    clip_is_in_surface: bool,
    /// Render-thread front-to-back opaque occlusion culling plan (#2497).
    occlusion_plan: Option<OpaqueOcclusionPlan>,
}

impl<'a> RenderContext<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        root_visual: Rc<ServerCompositionVisual>,
        canvas: &'a mut dyn IDrawingContextImpl,
        mut dirty_rects: Option<Rc<dyn IDirtyRectTracker>>,
        places: Option<InPlaces<'a>>,
        pools: &'a CompositorPools,
        matrix: Matrix,
        mut clip: LtrbRect,
        render_children: bool,
        skip_root_visual_transform: bool,
        rendering_to_bitmap_cache: bool,
        stop_at: Option<*const ServerCompositionVisual>,
    ) -> Self {
        let mut dirty_world_rects = SmallVec::new();
        if let Some(tracker) = &dirty_rects {
            let dirty_clip = tracker.combined_rect();
            let is_single = tracker.is_single_dirty_rect_tracker();
            if is_single {
                dirty_rects = None;
            } else {
                tracker.collect_dirty_rects(&mut dirty_world_rects);
                dirty_world_rects.retain(|r| !r.is_zero_size());
                if dirty_world_rects.len() <= 1 {
                    dirty_world_rects.clear();
                }
            }
            clip = clip.intersect_or_empty(dirty_clip);
        }

        let lights_registered = root_visual.compositor().is_some_and(|compositor| compositor.has_registered_lights());
        let batch_accumulator = canvas.prefers_primitive_batches().then(|| pools.rent_batch_accumulator());
        let mut band_y_bounds: SmallVec<[(i32, i32); 8]> = SmallVec::new();
        if let Some(bands) = canvas.band_y_bounds() {
            band_y_bounds.extend_from_slice(&bands[..bands.len().min(8)]);
        }
        let all_bands_mask = if band_y_bounds.is_empty() {
            0xFF
        } else {
            ((1u16 << band_y_bounds.len()) - 1) as u8
        };
        let (kept_target, kept_render_context, kept_scale, kept_max_size) =
            if !rendering_to_bitmap_cache && !lights_registered {
                root_visual
                    .root()
                    .filter(|t| t.kept_surfaces().is_enabled())
                    .and_then(|target| {
                        let compositor = root_visual.compositor()?;
                        let mgr = compositor.render_interface();
                        let ctx = mgr.value();
                        let max_size = match ctx.max_offscreen_render_target_pixel_size() {
                            Some(size) => size,
                            None if mgr.gpu_context().is_some() || mgr.platform_graphics().is_some() => {
                                PixelSize::new(16384, 16384)
                            }
                            None => return None,
                        };
                        let scale = target.scaling();
                        Some((Some(target), Some(ctx), scale, max_size))
                    })
                    .unwrap_or((None, None, 1.0, PixelSize::default()))
            } else {
                (None, None, 1.0, PixelSize::default())
            };

        let occlusion_plan = if stop_at.is_none()
            && !rendering_to_bitmap_cache
            && render_children
            && root_visual.children().is_some_and(|c| c.count() > 0)
            && root_visual
                .compositor()
                .is_some_and(|c| c.options().opaque_occlusion_culling() && c.has_opaque_occluder_visuals())
        {
            let pixels = |rect: LtrbRect| {
                let (left, top) = (rect.left.floor() as i32, rect.top.floor() as i32);
                crate::platform::LtrbPixelRect::new(left, top, rect.right.ceil() as i32, rect.bottom.ceil() as i32)
            };
            let initial_dirty = if let Some(tracker) = &dirty_rects {
                tracker.dirty_pixel_region()
            } else if let Some(in_places) = &places {
                // One walk draws into all of them, so what is covered in every one is covered.
                let drawn: SmallVec<[_; 16]> = in_places.places.rects().iter().map(|rect| pixels(*rect)).collect();
                PixelRegion::from_ltrb_rects(&drawn)
            } else {
                PixelRegion::from_ltrb(pixels(clip))
            };
            let plan = compute_opaque_occlusion_plan(
                &root_visual,
                matrix,
                clip,
                &initial_dirty,
                skip_root_visual_transform,
            );
            plan.has_culled_visuals().then_some(plan)
        } else {
            None
        };

        Self {
            canvas,
            dirty_rects,
            places,
            cuts: 0,
            dirty_world_rects,
            cached_walk_valid: false,
            cached_walk_straight: false,
            cached_walk_transform: Matrix::IDENTITY,
            cached_walk_clip: LtrbRect::default(),
            cached_walk_rects: SmallVec::new(),
            cached_walk_origin: LtrbRect::default(),
            pools,
            render_children,
            root_visual,
            lights_registered,
            batch_accumulator,
            band_y_bounds,
            band_mask_stack: SmallVec::new(),
            active_band_mask: all_bands_mask,
            kept_target,
            kept_render_context,
            kept_scale,
            kept_max_size,
            draws_replayed: 0,
            kept_stack: Vec::new(),
            kept_picture: None,
            clip_is_in_surface: false,
            occlusion_plan,
            walk_context: TreeWalkContext::new(pools, matrix, clip),
            opacity: 1.0,
            opacity_stack: pools.double_stack_pool.rent(),
            full_skip: false,
            used_cache: false,
            rendered_visuals: 0,
            visited_visuals: 0,
            skip_next_visual_transform: skip_root_visual_transform,
            rendering_to_bitmap_cache,
            adorner_pushed_clip_stack: None,
            current_adorner_layer: None,
            stop_at,
            stopped: false,
        }
    }

    fn handle_pre_graph_transform_clip_opacity(&mut self, visual: &Rc<ServerCompositionVisual>) -> bool {
        debug_assert!(self.kept_picture.is_none() && !self.clip_is_in_surface, "what is kept is of the visual before");
        if self.occlusion_plan.as_ref().is_some_and(|plan| plan.is_occluded(visual)) {
            return false;
        }
        let Some(transformed_sub_tree_bounds) = visual.transformed_sub_tree_bounds.get() else { return false };
        if !visual.visible() {
            return false;
        }
        let visual_opacity = visual.opacity() as f64;
        let effective_opacity = visual_opacity * self.opacity;
        if effective_opacity <= UNSEEN_OPACITY {
            return false;
        }

        let mut effective_new_transform = self.walk_context.transform;
        if let Some(own_transform) = visual.own_transform.get() {
            if !self.skip_next_visual_transform {
                effective_new_transform = own_transform * self.walk_context.transform;
            }
        }
        self.skip_next_visual_transform = false;

        let mut effective_clip = self.walk_context.clip;
        if let Some(own_clip) = visual.own_clip_rect.get() {
            effective_clip = effective_clip.intersect_or_empty(own_clip.transform_to_aabb(effective_new_transform));
        }

        let world_bounds = transformed_sub_tree_bounds.transform_to_aabb(self.walk_context.transform);
        if !effective_clip.intersects(world_bounds)
            || self.dirty_rects.as_ref().is_some_and(|d| !d.intersects(world_bounds))
            || self.places.is_some_and(|places| !places.places.touches(world_bounds))
        {
            return false;
        }

        if !self.band_y_bounds.is_empty() {
            let clipped_world = world_bounds.intersect_or_empty(effective_clip);
            let mask = crate::server::compute_band_mask(clipped_world, &self.band_y_bounds)
                & self.active_band_mask;
            visual.set_band_mask(mask);
            if mask == 0 {
                return false;
            }
            self.band_mask_stack.push(self.active_band_mask);
            if mask != self.active_band_mask {
                self.active_band_mask = mask;
                self.canvas.set_active_band_mask(mask);
            }
        }

        self.rendered_visuals += 1;

        // We are still in parent's coordinate space here

        if visual_opacity != 1.0 {
            self.opacity_stack.push(self.opacity);
            self.opacity = effective_opacity;
            crate::perf_count!(RenderVisualOpacitiesPushed);
            self.pools.note_drawn(0, 1);
            open_below_opacity(visual, self.canvas, effective_new_transform);
            self.canvas.push_opacity(visual_opacity, Some(transformed_sub_tree_bounds.to_rect()));
        }

        // Switch coordinate space to this visual's space

        if visual.own_transform.get().is_some() {
            self.walk_context.push_set_transform(effective_new_transform); // Reuse one computed before
            crate::perf_count!(RenderVisualTransformsSet);
            if effective_new_transform.contains_perspective() {
                if let Some(bounds) = visual.sub_tree_bounds.get() {
                    render_scope::with_perspective_bounds_hint(bounds.to_rect(), || {
                        self.canvas.set_transform(effective_new_transform);
                    });
                } else {
                    self.canvas.set_transform(effective_new_transform);
                }
            } else {
                self.canvas.set_transform(effective_new_transform);
            }
        }

        if visual.own_clip_rect.get().is_some() {
            self.walk_context.push_clip(effective_clip);
        }

        // Automatic kept GPU surface for settled expensive subtrees (#821).
        if visual.is_kept_surface_tracked() {
            self.kept_picture = self.kept_picture_of(visual);
        }

        if visual.clip_to_bounds() {
            if self.kept_picture.is_some() {
                self.clip_is_in_surface = true;
            } else {
                crate::perf_count!(RenderVisualClipsPushed);
                visual.content.push_clip_to_bounds(visual, self.canvas);
            }
        }

        if let Some(clip) = visual.clip() {
            self.canvas.push_geometry_clip(&*clip);
        }

        // The WinUI clip object (not from upstream), in the space of the
        // visual.
        if let Some(shape) = visual.composition_clip_shape() {
            shape.push(self.canvas);
        }

        true
    }

    /// The surface `visual` is drawn from, whose transform the walk has now.
    fn kept_picture_of(&self, visual: &Rc<ServerCompositionVisual>) -> Option<KeptPicture> {
        if self.stop_at.is_some() || Rc::ptr_eq(visual, &self.root_visual) {
            return None;
        }
        let (target, context) = (self.kept_target.as_ref()?, self.kept_render_context.as_ref()?);
        let (transform, clip) = (self.walk_context.transform, self.walk_context.clip);
        target.kept_surfaces().surface_of(visual, transform, clip, self.kept_scale, self.kept_max_size, context)
    }

    /// Draws the drawing items `range` of `holder`, in its space (section 9.42).
    fn render_draw_items(
        &mut self,
        holder: &Rc<ServerCompositionVisual>,
        items: &ServerDrawItems,
        range: std::ops::Range<usize>,
    ) {
        if range.is_empty() {
            return;
        }
        // The clip in the space of the holder, where the bounds of the items are: what is outside of it is left without a look at where it
        // is in the world, which most of a list is where a frame is drawn in many small rectangles.
        let near = match self.ensure_walk_space_clips() {
            true if self.cached_walk_rects.len() == 1 => Some(self.cached_walk_rects[0]),
            _ => None,
        };
        let transform = self.walk_context.transform;
        let clip = self.walk_context.clip;
        // The lights that reach the content reach its items.
        let lit = if self.lights_registered { LitContent::try_begin(holder, self.canvas) } else { None };
        let canvas = &mut *self.canvas;
        let dirty_rects = self.dirty_rects.as_deref();
        let places = self.places;
        let batch_acc = if lit.is_none() { self.batch_accumulator.as_mut() } else { None };
        let (moved, drawn, cuts) = render_scope::with_painting_visual(holder, || {
            items.render(range, canvas, transform, (clip, near), dirty_rects, places, batch_acc)
        });
        self.draws_replayed = self.draws_replayed.saturating_add(drawn);
        self.cuts = self.cuts.saturating_add(cuts);
        if moved {
            crate::perf_count!(RenderVisualTransformsSet);
            self.canvas.set_transform(transform);
        }
        if let Some(lit) = lit {
            lit.try_end(self.canvas);
        }
    }

    /// Whether the subtree of `visual` is drawn as a whole: into a layer, from a surface that is kept, or by what does not say what
    /// it draws. One walk of it for each rectangle of the frame draws it then.
    fn is_drawn_whole(&self, visual: &ServerCompositionVisual) -> bool {
        visual.opacity() != 1.0
            || visual.content.own_drawing() == OwnDrawing::Unknown
            || visual.has_effect()
            || visual.has_backdrop_effect()
            || visual.has_opacity_mask()
            || visual.has_adorned_visual()
            || visual.has_cache()
            || visual.is_kept_surface_tracked()
                && !visual.is_kept_surface_dirty()
                && !visual.is_kept_surface_divided()
            || visual.own_transform.get().is_some_and(|transform| transform.contains_perspective())
            || self.walk_context.transform.contains_perspective()
    }

    /// Draws the subtree of `visual` in one walk for each of the rectangles it touches.
    fn walk_in_each(&mut self, visual: &Rc<ServerCompositionVisual>, in_places: InPlaces<'a>) {
        let Some(bounds) = visual.transformed_sub_tree_bounds.get() else { return };
        let (transform, skips_transform) = (self.walk_context.transform, self.skip_next_visual_transform);
        let mut touched: SmallVec<[LtrbRect; 16]> = SmallVec::new();
        in_places.places.each(bounds.transform_to_aabb(transform), |place| touched.push(place));
        self.places = None;
        for place in touched {
            let clip = place.intersect_or_empty(in_places.part);
            if clip.is_zero_size() {
                continue;
            }
            self.canvas.set_transform(in_places.transform);
            self.canvas.push_clip(clip.to_rect());
            self.canvas.set_transform(transform);
            self.walk_context.push_clip(place);
            self.skip_next_visual_transform = skips_transform;
            walk(self, visual, self.pools);
            self.walk_context.pop_clip();
            self.canvas.pop_clip();
        }
        self.canvas.set_transform(transform);
        self.skip_next_visual_transform = false;
        self.places = Some(in_places);
    }

    /// Draws what the content of `visual` draws itself.
    fn draw_own(&mut self, visual: &Rc<ServerCompositionVisual>) {
        let clip = self.walk_context.clip;
        let Some(places) = self.places else {
            // The brushes the content paints learn which visual paints them (backdrops, scene lighting).
            let canvas = &mut *self.canvas;
            return render_scope::with_painting_visual(visual, || {
                visual.render_core(&mut ServerVisualRenderContext::new(canvas), clip);
            });
        };
        let OwnDrawing::Within(bounds) = visual.content.own_drawing() else { return };
        let transform = self.walk_context.transform;
        let world = bounds.transform_to_aabb(transform).intersect_or_empty(clip);
        let canvas = &mut *self.canvas;
        let cuts = render_scope::with_painting_visual(visual, || {
            places.draw(canvas, world, |canvas| {
                canvas.set_transform(transform);
                visual.render_core(&mut ServerVisualRenderContext::new(canvas), clip);
            })
        });
        self.canvas.set_transform(transform);
        self.cuts = self.cuts.saturating_add(cuts);
    }

    fn dispose(mut self) {
        let pools = self.pools;
        if let Some(acc) = self.batch_accumulator.take() {
            pools.return_batch_accumulator(acc);
        }
        self.adorner_helper_dispose();
        pools.double_stack_pool.return_stack(self.opacity_stack);
        self.walk_context.dispose(pools);
    }
}

/// The part `from..to` of the world on one axis in the space of a walk whose transform has `scale`
/// and `offset` on that axis, wider by more than the arithmetic of the two directions can differ.
/// `None` for one that is no part of the axis.
fn span_in_walk_space(from: f64, to: f64, scale: f64, offset: f64) -> Option<(f64, f64)> {
    let end = |value: f64| -> Option<(f64, f64)> {
        let at = (value - offset) / scale;
        if at.is_nan() {
            return None;
        }
        if at.is_infinite() {
            return Some((at, at));
        }
        let off = ((value.abs() + offset.abs() + 1.0) / scale.abs() * 1e-9).max(at.abs() * 1e-12);
        Some((at - off, at + off))
    };
    let (from, to) = (end(from)?, end(to)?);
    Some((from.0.min(to.0), from.1.max(to.1)))
}

impl RenderContext<'_> {
    /// Refreshes the cached walk-space dirty clip rectangles and world origin for the current
    /// `(walk_context.transform, walk_context.clip)`. Returns `false` when the transform turns
    /// or skews so bounds in walk space cannot be checked directly.
    fn ensure_walk_space_clips(&mut self) -> bool {
        let m = self.walk_context.transform;
        let clip = self.walk_context.clip;
        if self.cached_walk_valid && self.cached_walk_transform == m && self.cached_walk_clip == clip {
            return self.cached_walk_straight;
        }
        self.cached_walk_valid = true;
        self.cached_walk_transform = m;
        self.cached_walk_clip = clip;
        self.cached_walk_rects.clear();
        let straight = m.m12 == 0.0 && m.m21 == 0.0 && !m.contains_perspective();
        if !straight || m.m11 == 0.0 || m.m22 == 0.0 || !(m.m11 + m.m22 + m.m31 + m.m32).is_finite() {
            self.cached_walk_straight = false;
            return false;
        }
        let Some((origin_left, origin_right)) = span_in_walk_space(0.0, 0.0, m.m11, m.m31) else {
            self.cached_walk_straight = false;
            return false;
        };
        let Some((origin_top, origin_bottom)) = span_in_walk_space(0.0, 0.0, m.m22, m.m32) else {
            self.cached_walk_straight = false;
            return false;
        };
        self.cached_walk_origin = LtrbRect::new(origin_left, origin_top, origin_right, origin_bottom);

        if self.dirty_world_rects.is_empty() {
            let Some((left, right)) = span_in_walk_space(clip.left, clip.right, m.m11, m.m31) else {
                self.cached_walk_straight = false;
                return false;
            };
            let Some((top, bottom)) = span_in_walk_space(clip.top, clip.bottom, m.m22, m.m32) else {
                self.cached_walk_straight = false;
                return false;
            };
            self.cached_walk_rects.push(LtrbRect::new(left, top, right, bottom));
        } else {
            for dirty in &self.dirty_world_rects {
                let clipped = clip.intersect_or_empty(*dirty);
                if clipped.is_zero_size() {
                    continue;
                }
                let Some((left, right)) = span_in_walk_space(clipped.left, clipped.right, m.m11, m.m31) else {
                    self.cached_walk_straight = false;
                    return false;
                };
                let Some((top, bottom)) = span_in_walk_space(clipped.top, clipped.bottom, m.m22, m.m32) else {
                    self.cached_walk_straight = false;
                    return false;
                };
                self.cached_walk_rects.push(LtrbRect::new(left, top, right, bottom));
            }
        }
        self.cached_walk_straight = true;
        true
    }

    /// Draws the backdrop effect of `visual` in its backdrop bounds, which are in the visual's
    /// own space (the current space of the canvas, so the clip follows its transform): the
    /// tree behind the visual, drawn again by the backdrop replay
    /// ([`render_scope::draw_backdrop`]) into the effect layer of the backend, as the WinUI
    /// backdrop brush draws it. The replay reads the backdrop beyond the bounds by the
    /// sampling radius of the effect, so a blur does not fade at the edges of the bounds, and
    /// the result is cut to the bounds. Nothing is read back from the target: a backend with
    /// effects draws it on its GPU (Skia, Vello), and a context without effects draws none.
    /// The dirty area of a later frame grows over the whole backdrop that it touches
    /// (`expand_dirty_rects_over_backdrops`).
    fn draw_backdrop_effect(&mut self, visual: &Rc<ServerCompositionVisual>) {
        let Some(effect) = visual.backdrop_effect() else { return };
        let Some(bounds) = visual.backdrop_effect_bounds() else { return };
        let bounds = bounds.to_rect();
        let input = bounds.inflate(EffectExtensions::get_backdrop_sampling_radius(Some(&*effect)));
        // A custom effect that is an effect graph (#455) is drawn as its graph, as the
        // visual's own effect is.
        let custom = effect.as_custom_effect();
        self.canvas.push_clip(bounds);
        let graph = custom.is_some_and(|custom| {
            try_push_custom_effect_graph_with(self.canvas, custom, input, visual.compositor())
        });
        if !graph {
            let Some(effects) = self.canvas.as_drawing_context_impl_with_effects() else {
                self.canvas.pop_clip();
                return;
            };
            effects.push_effect(Some(input), &*effect);
        }
        let canvas = &mut *self.canvas;
        render_scope::with_painting_visual(visual, || {
            render_scope::draw_backdrop(canvas, input);
        });
        if graph {
            if let Some(custom) = custom {
                try_pop_custom_effect_graph_with(self.canvas, custom, input, visual.compositor());
            }
        } else if let Some(effects) = self.canvas.as_drawing_context_impl_with_effects() {
            effects.pop_effect();
        }
        self.canvas.pop_clip();
    }
}

impl IServerTreeVisitor for RenderContext<'_> {
    fn next_child(&mut self, container: &Rc<ServerCompositionVisual>, from: usize, _count: usize) -> usize {
        // A child whose bounds in the world do not meet any active dirty clip of the walk is
        // counted and left (`handle_pre_graph_transform_clip_opacity`): the clip of the child is
        // within the clip of the walk, or it is the empty rectangle at the origin of the world,
        // which only bounds around that origin meet. The table has the bounds of every child, and
        // tells the children that are left without a look at them. A render that stops at a visual,
        // or whose next visual is drawn without its transform, looks at every visual.
        if self.stop_at.is_some() || self.skip_next_visual_transform {
            return from;
        }
        let Some(children) = container.children() else { return from };
        let next = if let Some(places) = self.places {
            // The bounds of several children hold those of each only without a perspective.
            let (transform, clip) = (self.walk_context.transform, self.walk_context.clip);
            if transform.contains_perspective() {
                return from;
            }
            children.next_child_that(from, |bounds| {
                let world = bounds.transform_to_aabb(transform);
                clip.intersects(world) && places.places.touches(world)
            })
        } else {
            if !self.ensure_walk_space_clips() {
                return from;
            }
            children.next_child_in_rects(from, &self.cached_walk_rects, self.cached_walk_origin)
        };
        if next > from {
            self.visited_visuals += (next - from) as i32;
            // The drawing items before the children that are left: nothing is drawn between them, so they are one range, however many
            // children there are (section 9.231).
            if let Some(items) = container.content.draw_items().filter(|_| container.has_draw_items()) {
                self.render_draw_items(container, items, items.range_before_children(from..next));
            }
        }
        next
    }

    fn before_child(&mut self, container: &Rc<ServerCompositionVisual>, index: usize) {
        if !container.has_draw_items() || self.stopped {
            return;
        }
        if let Some(items) = container.content.draw_items() {
            self.render_draw_items(container, items, items.range_before_child(index));
        }
    }

    fn pre_subgraph(&mut self, visual: &Rc<ServerCompositionVisual>) -> bool {
        // A backdrop render stops at the visual that paints the backdrop
        // (winui-materials.md).
        if let Some(stop_at) = self.stop_at {
            if self.stopped || std::ptr::eq(Rc::as_ptr(visual), stop_at) {
                self.stopped = true;
                self.full_skip = true;
                return false;
            }
        }
        self.visited_visuals += 1;
        if let Some(places) = self.places {
            if self.is_drawn_whole(visual) {
                self.walk_in_each(visual, places);
                self.full_skip = true;
                return false;
            }
        }
        let bitmap_cache_root = self.rendering_to_bitmap_cache && Rc::ptr_eq(visual, &self.root_visual);
        if !bitmap_cache_root {
            // Skip those for the root visual if we are rendering to bitmap cache
            // Push transform, clip, opacity and check if those make the visual effectively invisible
            if !self.handle_pre_graph_transform_clip_opacity(visual) {
                self.full_skip = true;
                return false;
            }

            // Push adorner clip
            if visual.has_adorned_visual() {
                self.adorner_helper_render_pre_graph_push_adorner_clip(visual);
            }

            // Before the visual's own content and children. Not reached for the root of a
            // bitmap cache render: its backdrop effect belongs to the outer layer, and the
            // outer render walk drew it.
            if visual.has_backdrop_effect() {
                self.draw_backdrop_effect(visual);
            }

            // If caching is enabled, draw from cache and skip rendering
            if let Some(cache) = visual.cache() {
                crate::perf_count!(RenderCachedVisualsDrawn);
                open_below_group(visual, self.canvas);
                let (visited, rendered) = cache.draw(self.canvas);
                self.visited_visuals += visited;
                self.rendered_visuals += rendered;
                self.used_cache = true;
                if let Some(parent) = self.kept_stack.last_mut() {
                    parent.child_cached = true;
                }
                return false;
            }

            if let Some(picture) = self.kept_picture.take() {
                picture.draw(self.canvas, self.kept_scale);
                self.visited_visuals += picture.counts.0;
                self.rendered_visuals += picture.counts.1;
                self.used_cache = true;
                if let Some(parent) = self.kept_stack.last_mut() {
                    parent.child_cached = true;
                }
                return false;
            }
        }

        if self.stop_at.is_none() && self.kept_target.is_some() {
            let parent_clean = self.kept_stack.last().is_some_and(|f| f.clean_ancestor);
            let self_ineligible = visual.has_backdrop_effect()
                || visual.has_adorned_visual()
                || visual.content.has_update_pass_content_bounds();
            let self_clean_eligible = !Rc::ptr_eq(visual, &self.root_visual)
                && !self_ineligible
                && !visual.is_kept_surface_dirty()
                && !visual.is_kept_surface_divided()
                && KeptSurfacePool::transform_eligible(self.walk_context.transform, self.kept_scale)
                && KeptSurfacePool::visual_eligible(visual, self.kept_scale, self.kept_max_size);
            self.kept_stack.push(KeptTrackFrame {
                start_draws: self.draws_replayed,
                clean_ancestor: parent_clean || self_clean_eligible,
                ineligible_subtree: self_ineligible,
                child_cached: false,
                shown_from_behind: render_scope::shown_from_behind(),
            });
        }

        if visual.render_options() != RenderOptions::default() {
            self.canvas.push_render_options(visual.render_options());
        }

        if visual.text_options() != TextOptions::default() {
            self.canvas.push_text_options(visual.text_options());
        }

        if let (Some(mask), Some(bounds)) = (visual.opacity_mask_brush(), visual.sub_tree_bounds.get()) {
            self.pools.note_drawn(0, 2);
            open_below_group(visual, self.canvas);
            self.canvas.push_opacity_mask(&*mask, bounds.to_rect());
        }

        if let (Some(effect), Some(bounds)) = (visual.effect(), visual.sub_tree_bounds.get()) {
            // The layer, and the passes over its pixels.
            self.pools.note_drawn(0, 10);
            open_below_group(visual, self.canvas);
            // A custom effect that is an effect graph (#455) is drawn as its
            // graph around the content, as a layer visual draws its effect
            // brush around its children; any other effect is an effect of
            // the drawing context, a runtime shader effect (E4) among them,
            // which the backend draws with its program.
            let graph = effect.as_custom_effect().is_some_and(|custom| {
                try_push_custom_effect_graph_with(self.canvas, custom, bounds.to_rect(), visual.compositor())
            });
            if !graph {
                if let Some(effects) = self.canvas.as_drawing_context_impl_with_effects() {
                    effects.push_effect(Some(bounds.to_rect()), &*effect);
                }
            }
        }

        // The WinUI lights that reach the content (not from upstream): the
        // content is drawn into a layer and the light map over it.
        let lit = if self.lights_registered { LitContent::try_begin(visual, self.canvas) } else { None };
        self.draw_own(visual);
        if visual.own_content_bounds.get().is_some() {
            self.draws_replayed = self.draws_replayed.saturating_add(1);
        }
        if let Some(lit) = lit {
            lit.try_end(self.canvas);
        }

        self.render_children
    }

    fn post_subgraph(&mut self, visual: &Rc<ServerCompositionVisual>, _container: Option<&Rc<ServerCompositionVisual>>) {
        if self.full_skip {
            self.full_skip = false;
            return;
        }

        let bitmap_cache_root = self.rendering_to_bitmap_cache && Rc::ptr_eq(visual, &self.root_visual);

        // If we've used cache, those never got pushed in PreSubgraph
        if !self.used_cache {
            // The drawing items after the last child (not from upstream; section 9.42): all
            // of them for a visual without children. A render without the children leaves
            // them out, as what is below the visual; one that stopped has drawn what it shows.
            if visual.has_draw_items() && self.render_children && !self.stopped {
                if let Some(items) = visual.content.draw_items() {
                    let children = visual.children().map_or(0, |children| children.count());
                    self.render_draw_items(visual, items, items.range_after_children(children));
                }
            }

            // What the content pushed for its children (not from upstream).
            let canvas = &mut *self.canvas;
            render_scope::with_painting_visual(visual, || {
                visual.content.render_after_children(visual, &mut ServerVisualRenderContext::new(canvas));
            });

            if let (Some(effect), Some(bounds)) = (visual.effect(), visual.sub_tree_bounds.get()) {
                let graph = effect.as_custom_effect().is_some_and(|custom| {
                    try_pop_custom_effect_graph_with(self.canvas, custom, bounds.to_rect(), visual.compositor())
                });
                if !graph {
                    if let Some(effects) = self.canvas.as_drawing_context_impl_with_effects() {
                        effects.pop_effect();
                    }
                }
            }

            if visual.has_opacity_mask() && visual.sub_tree_bounds.get().is_some() {
                self.canvas.pop_opacity_mask();
            }

            if visual.text_options() != TextOptions::default() {
                self.canvas.pop_text_options();
            }

            if visual.render_options() != RenderOptions::default() {
                self.canvas.pop_render_options();
            }

            if self.stop_at.is_none() && self.kept_target.is_some() {
                if let Some(mut frame) = self.kept_stack.pop() {
                    // Something of the visual, or below it, shows what is behind it: a brush, a pen, a mask or a shadow.
                    frame.ineligible_subtree |= frame.shown_from_behind != render_scope::shown_from_behind();
                    let parent_was_clean = self.kept_stack.last().is_some_and(|p| p.clean_ancestor);
                    if let Some(parent) = self.kept_stack.last_mut() {
                        parent.ineligible_subtree |= frame.ineligible_subtree;
                        parent.child_cached |= frame.child_cached;
                    }
                    if (frame.child_cached || frame.ineligible_subtree)
                        && (frame.clean_ancestor || visual.is_kept_surface_divided())
                    {
                        if let Some(target) = &self.kept_target {
                            target.kept_surfaces().divide(visual);
                        }
                    }
                    if !Rc::ptr_eq(visual, &self.root_visual) && !parent_was_clean {
                        if let Some(target) = &self.kept_target {
                            let draws = self.draws_replayed.saturating_sub(frame.start_draws);
                            let eligible = !frame.ineligible_subtree
                                && !frame.child_cached
                                && !visual.is_kept_surface_divided()
                                && KeptSurfacePool::transform_eligible(self.walk_context.transform, self.kept_scale);
                            target.kept_surfaces().observe_rendered_subtree(
                                visual,
                                draws,
                                eligible,
                                self.kept_scale,
                                self.kept_max_size,
                            );
                        }
                    }
                }
            }
        }

        // A cached visual is always a leaf in the walk (children are skipped), so its
        // PreSubgraph/PostSubgraph are adjacent. Reset here so the flag never leaks into a
        // later sibling and causes its effect/mask/options pushes to be left unpopped.
        self.used_cache = false;

        // If we are rendering to bitmap cache, PreSubgraph skipped those for the root visual
        if !bitmap_cache_root {
            if visual.has_adorned_visual() {
                self.adorner_helper_render_post_graph_push_adorner_clip(visual);
            }

            if let Some(shape) = visual.composition_clip_shape() {
                shape.pop(self.canvas);
            }

            if visual.has_clip() {
                self.canvas.pop_geometry_clip();
            }

            if visual.clip_to_bounds() && !std::mem::take(&mut self.clip_is_in_surface) {
                self.canvas.pop_clip();
            }

            if visual.own_clip_rect.get().is_some() {
                self.walk_context.pop_clip();
            }

            if visual.own_transform.get().is_some() {
                self.walk_context.pop_transform();
                crate::perf_count!(RenderVisualTransformsSet);
                self.canvas.set_transform(self.walk_context.transform);
            }

            if visual.opacity() != 1.0 {
                self.canvas.pop_opacity();
                self.opacity = self.opacity_stack.pop().expect("an opacity was pushed");
            }

            if !self.band_y_bounds.is_empty() {
                if let Some(prev_mask) = self.band_mask_stack.pop() {
                    if prev_mask != self.active_band_mask {
                        self.active_band_mask = prev_mask;
                        self.canvas.set_active_band_mask(prev_mask);
                    }
                }
            }
        }
    }
}

impl ServerCompositionVisual {
    /// Whether nothing of the visual and below it is drawn, whatever it is, since the visual is hidden or has next to no opacity.
    #[inline]
    pub(super) fn shows_nothing(&self) -> bool {
        !self.visible() || f64::from(self.opacity()) <= UNSEEN_OPACITY
    }

    /// Renders the visual and, with `render_children`, its subtree onto
    /// `canvas`. Returns the numbers of visited and rendered visuals.
    pub fn render(
        self: &Rc<Self>,
        canvas: &mut dyn IDrawingContextImpl,
        clip: LtrbRect,
        dirty_rects: Option<Rc<dyn IDirtyRectTracker>>,
        render_children: bool,
        skip_root_visual_transform: bool,
        rendering_to_bitmap_cache: bool,
    ) -> (i32, i32) {
        self.render_with_stop(
            canvas,
            clip,
            dirty_rects,
            None,
            render_children,
            skip_root_visual_transform,
            rendering_to_bitmap_cache,
            None,
            Vector::ZERO,
        )
    }

    /// Renders the visual and its subtree with one walk into all rectangles of `places`, whose
    /// pixels are cleared (desktop-performance.md, section 9.150).
    pub(crate) fn render_in_places(
        self: &Rc<Self>,
        canvas: &mut dyn IDrawingContextImpl,
        clip: LtrbRect,
        places: InPlaces<'_>,
    ) -> (i32, i32) {
        self.render_with_stop(canvas, clip, None, Some(places), true, false, false, None, Vector::ZERO)
    }

    /// Renders the subtree of the visual onto `canvas` up to `stop_at`: the
    /// visuals before it in paint order, not it and not those after it
    /// (the backdrop of `stop_at`, winui-materials.md). The transform of the
    /// canvas is that of the render the backdrop belongs to.
    pub(crate) fn render_up_to(
        self: &Rc<Self>,
        canvas: &mut dyn IDrawingContextImpl,
        clip: LtrbRect,
        stop_at: &Rc<ServerCompositionVisual>,
        skip_root_visual_transform: bool,
        rendering_to_bitmap_cache: bool,
        device_origin: Vector,
    ) {
        self.render_with_stop(
            canvas,
            clip,
            None,
            None,
            true,
            skip_root_visual_transform,
            rendering_to_bitmap_cache,
            Some(Rc::as_ptr(stop_at)),
            device_origin,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn render_with_stop(
        self: &Rc<Self>,
        canvas: &mut dyn IDrawingContextImpl,
        clip: LtrbRect,
        dirty_rects: Option<Rc<dyn IDirtyRectTracker>>,
        places: Option<InPlaces<'_>>,
        render_children: bool,
        skip_root_visual_transform: bool,
        rendering_to_bitmap_cache: bool,
        stop_at: Option<*const ServerCompositionVisual>,
        device_origin: Vector,
    ) -> (i32, i32) {
        let Some(compositor) = self.compositor() else { return (0, 0) };
        let pools = compositor.pools();
        let transform = canvas.transform();
        let root = render_scope::RenderRoot {
            visual: self.clone(),
            transform,
            clip,
            device_origin,
            skip_root_visual_transform,
            rendering_to_bitmap_cache,
        };
        render_scope::with_render_root(root, || {
            let mut render_context = RenderContext::new(
                self.clone(),
                canvas,
                dirty_rects,
                places,
                pools,
                transform,
                clip,
                render_children,
                skip_root_visual_transform,
                rendering_to_bitmap_cache,
                stop_at,
            );
            walk(&mut render_context, self, pools);
            let result = (render_context.visited_visuals, render_context.rendered_visuals);
            pools.note_drawn(render_context.draws_replayed, 0);
            pools.note_cuts(render_context.cuts);
            {
                use crate::diagnostics::perf_counters::{add, PerfCounter};
                add(PerfCounter::RenderVisualsVisited, result.0.max(0) as u64);
                add(PerfCounter::RenderVisualsRendered, result.1.max(0) as u64);
            }
            render_context.dispose();
            result
        })
    }
}
