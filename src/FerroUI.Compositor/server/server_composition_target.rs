use ferroui_system::collections::SharedSort;
use super::{
    impl_animated_server_object, CompositionTargetOverlays, DebugEventsDirtyRectCollectorProxy, IAnimatedServerObject,
    IDirtyRectCollector, IDirtyRectTracker, IServerObject, MultiDirtyRectTracker, RegionDirtyRectTracker,
    ServerCompositionVisual, ServerCompositor, ServerObject, SingleDirtyRectTracker,
};
use super::server_composition_visual::{KeptSurfacePool, Moves};
use crate::media::Colors;
use crate::platform::surfaces::IPlatformRenderSurface;
use crate::platform::{
    IDrawingContextImpl, IDrawingContextLayerImpl, IPartialPresentationFeature, IRenderTarget, LtrbRect,
    RenderTargetError, RenderTargetSceneInfo,
    SurfaceOrientation,
};
use crate::generated::{
    CompositionTargetChangedFields, ServerCompositionTargetHooks, ServerCompositionTargetProps,
};
use crate::transport::BatchStreamReader;
use crate::{CompositionTransparencyLevel, ICompositionTargetDebugEvents};
use crate::rendering::{LayoutPassTiming, RendererDebugOverlays};
use super::compositor_pools::Drawn;
use super::dirty_rects::{ChangedPlaces, InPlaces, PartialPresentationDirtyRectHistory, Places};
use crate::{Matrix, PixelRect, PixelSize, Size};
use rustc_hash::FxHashMap;
use std::any::{Any, TypeId};
use std::cell::{Cell, Ref, RefCell};
use std::sync::{Arc, OnceLock};
use std::rc::{Rc, Weak};
use std::time::Duration;

type EffectGraphPrewarmFn = fn(
    &Rc<ServerCompositor>,
    Arc<crate::effects::EffectGraph>,
    Option<Arc<crate::platform::SharedBitmapImpl>>,
    &mut dyn IDrawingContextImpl,
    crate::Rect,
);

static EFFECT_GRAPH_PREWARM_HOOK: OnceLock<EffectGraphPrewarmFn> = OnceLock::new();

pub(crate) fn install_effect_graph_prewarm_hook() {
    let _ = EFFECT_GRAPH_PREWARM_HOOK.set(crate::brushes::paint_effect_graph_for_prewarm);
}

/// Returns the current platform surfaces of a composition target.
///
/// The thread that renders calls it and uses what it returns: the function
/// and the surfaces are shared between the threads.
pub type RenderSurfaces = std::sync::Arc<dyn Fn() -> Vec<std::sync::Arc<dyn IPlatformRenderSurface>> + Send + Sync>;

/// What the walks of a frame came to, one for each rectangle it was drawn in or one for them all:
/// by it the next frame is cut into rectangles (section 9.150 of desktop-performance.md).
#[derive(Clone, Copy, Debug, Default)]
struct LastWalks {
    walks: u32,
    rects: u32,
    /// The pixels of the rectangles.
    pixels: f64,
    /// The visuals that were visited or passed over.
    visited: f64,
    drawn: Drawn,
    /// Whether one walk drew into several rectangles.
    in_places: bool,
    /// What a rectangle makes of the drawings it cuts, counted in drawings.
    cuts: f64,
    /// The most drawings on a pixel in the last frames, forgotten slowly.
    dense: f64,
}

/// What is left after a frame of what was known before it.
const KEPT: f64 = 1.0 - 1.0 / 64.0;

impl LastWalks {
    fn add(&mut self, rect: LtrbRect, visited: i32) {
        self.walks += 1;
        self.rects += 1;
        self.pixels += rect.width() * rect.height();
        self.visited += f64::from(visited);
    }

    /// One walk for all of `places` on `part` of the surface.
    fn add_places(&mut self, places: &Places, part: LtrbRect, visited: i32) {
        self.walks += 1;
        self.in_places = true;
        self.visited += f64::from(visited);
        for rect in places.rects().iter().map(|rect| rect.intersect_or_empty(part)).filter(|rect| !rect.is_zero_size()) {
            self.rects += 1;
            self.pixels += rect.width() * rect.height();
        }
    }

    /// The most rectangles, and the clean pixels to draw rather than one more
    /// (`IDirtyRectTracker::limit_rects`).
    ///
    /// Another rectangle is worth what it costs where drawing what it leaves out costs more. A
    /// rectangle is counted in drawings: two for its clip and its clear, what it cuts, and as many
    /// as a layer costs for each one it opens. So is a pixel: there are as many drawings on it as on
    /// those of the last frames ([`dense_after`](Self::dense_after)), and filling 16,384 of them is
    /// reckoned as one more, which counts where next to nothing is drawn. These weights are
    /// estimates.
    fn limits(self) -> (usize, f64) {
        const FILLED: f64 = 128.0 * 128.0;
        let layers = f64::from(self.drawn.layers) / f64::from(self.rects.max(1));
        let rect = 2.0 + self.cuts + 20.0 * layers;
        let pixel = self.dense + 1.0 / FILLED;
        (((512.0 / (1.0 + layers)) as usize).max(16), (rect / pixel).max(64.0))
    }

    /// The drawings on a pixel, by this frame and by `before`, what was known after the last one.
    ///
    /// What is between two changes is not what changed: a clock is one drawing on many pixels, and
    /// the wall below it is full of them. A frame that drew what is between two changes knows it.
    /// The next ones do not draw it, and would forget it at once, and every other frame would draw
    /// it. So the most of the last frames counts. A mistake costs little that way: a rectangle too
    /// many, and not all that is between two of them. What is less than a cell of 32 pixels says
    /// little of the pixels around it.
    fn dense_after(&self, before: f64) -> f64 {
        const CELL: f64 = 32.0 * 32.0;
        (f64::from(self.drawn.drawings.max(1)) / (self.pixels + CELL)).max(before * KEPT)
    }

    /// What a rectangle makes of the drawings it cuts, by this frame and by `before`, what was known
    /// after the last one: a drawing on the edge between two is drawn once more, and needs the clip
    /// of both.
    ///
    /// One walk for all of them counts it. A frame that is one rectangle says nothing of it. What
    /// is known is forgotten slowly then, so that a scene in which rectangles were once not worth
    /// what they cost is tried again, and not every other frame. With a walk for each rectangle nobody counts:
    /// the background is drawn again, at least, and passing over 400 children costs as much as a drawing.
    fn cuts_after(&self, before: f64, once: bool) -> f64 {
        let rects = f64::from(self.rects.max(1));
        if self.in_places {
            f64::from(self.drawn.cuts) / rects
        } else if once {
            before * KEPT
        } else {
            1.0 + self.visited / rects / 400.0
        }
    }
}

/// Server-side counterpart of the `CompositionTarget`. That's the place
/// where we update visual transforms, track dirty rects and actually do
/// rendering.
pub struct ServerCompositionTarget {
    this: Weak<ServerCompositionTarget>,
    object: ServerObject,
    compositor: Weak<ServerCompositor>,
    props: ServerCompositionTargetProps,
    surfaces: RenderSurfaces,
    overlays: CompositionTargetOverlays,
    render_target: RefCell<Option<Rc<dyn IRenderTarget>>>,
    layer_size: Cell<PixelSize>,
    layer: RefCell<Option<Rc<dyn IDrawingContextLayerImpl>>>,
    update_requested: Cell<bool>,
    redraw_requested: Cell<bool>,
    full_redraw_requested: Cell<bool>,
    /// The transform from the scene to the framebuffer of the target: the rotation of its
    /// properties (`required_rotation_for_orientation`), identity mostly.
    output_transform: Cell<Matrix>,
    /// The dirty rectangles of the frames before this one, while the target presents
    /// partially (upstream 070c3be990); `None` makes the next such frame start a history.
    partial_presentation_history: RefCell<Option<PartialPresentationDirtyRectHistory>>,
    disposed: Cell<bool>,
    attached_visuals: RefCell<FxHashMap<*const ServerCompositionVisual, Rc<ServerCompositionVisual>>>,
    dirty_rects: Rc<dyn IDirtyRectTracker>,
    /// Whether a frame is drawn one dirty rectangle at a time, each under a
    /// clip that is its rectangle, and not under one clip of them all: what
    /// the render target of the frame asks for
    /// (`IRenderTarget::clips_regions_per_draw`; section 9.56 of
    /// desktop-performance.md).
    draws_rects_apart: Cell<bool>,
    /// Whether one walk of the scene draws into all of them (section 9.150).
    walks_once: Cell<bool>,
    /// The rectangles of a frame that is drawn so.
    places: RefCell<Places>,
    /// The rectangles of such a frame (`IDirtyRectTracker::separate_rects`),
    /// kept for their memory.
    separate_rects: RefCell<Vec<LtrbRect>>,
    /// What the walks of the last frame came to.
    last_walks: Cell<LastWalks>,
    /// Whether the dirty area of the frame holds a backdrop: such a frame
    /// is drawn as one rectangle, since a backdrop reads what the frame
    /// drew behind it, also beside its own area.
    backdrop_in_dirty_area: Cell<bool>,
    id: i64,
    debug_events: RefCell<Option<Arc<dyn ICompositionTargetDebugEvents>>>,
    rendered_visuals: Cell<i32>,
    visited_visuals: Cell<i32>,
    is_waiting_for_ready_render_target: Cell<bool>,
    is_waiting_for_render_loop_wakeup: Cell<bool>,
    /// The times of the frames the target drew, when the environment asks
    /// for them (`FERROUI_FRAME_TIMES=1`): a summary is printed to the
    /// standard error when the target is disposed. Not from the reference: a
    /// diagnostic that measures render backends in a window on screen
    /// (docs/porting/vello-backend.md, section 14).
    frame_times: RefCell<Option<Vec<std::time::Duration>>>,
    /// The time in milliseconds from which a frame is printed to the
    /// standard error with its number and time, when the environment asks
    /// for it (`FERROUI_SLOW_FRAME_MS`): what finds the frame that stalls
    /// (docs/porting/gpu-rendering.md, "Pipelines made ahead of their first
    /// draw"). Not from the reference.
    slow_frame_ms: Option<f64>,
    /// The counters of the render thread at the last report of them
    /// (`report_render_counters`).
    render_counters_reported: RefCell<Option<crate::diagnostics::perf_counters::PerfCountersSnapshot>>,
    /// How many frames the target drew while it measures them.
    frames_drawn: Cell<u64>,
    /// The generation of the effect prewarm list
    /// (`effects::register_effect_prewarm`) the target prewarmed up to.
    prewarmed_effects: Cell<u64>,
    /// Whether the environment turns the prewarm of the effects off
    /// (`FERROUI_EFFECT_PREWARM=0`): what measures a frame without it.
    effect_prewarm_disabled: bool,
    /// Whether the render that is running drew a frame.
    drew_frame: Cell<bool>,
    /// Whether the render that is running drew no scene: all it did was to
    /// present the frame its layer held back.
    only_presented_held_frame: Cell<bool>,
    /// Whether the layer was drawn and not blitted onto the target since: a
    /// tick drew it ahead of the target (section 9.51 of
    /// desktop-performance.md) and had nothing new to present, or the
    /// target was not ready. The next tick presents it.
    layer_unpresented: Cell<bool>,
    /// Whether the target has completed presenting its first frame (#753).
    /// Before frame 1, `update()` uses a root-only dirty collector instead of accumulating
    /// thousands of per-visual dirty rects that `full_redraw` discards anyway.
    has_presented_first_frame: Cell<bool>,
    /// The backdrops drawn in the frames so far (winui-materials.md): the
    /// visual that painted each and its area in device pixels. A dirty
    /// rectangle that touches one makes all of it dirty.
    backdrop_regions: RefCell<Vec<(Weak<ServerCompositionVisual>, LtrbRect)>>,
    /// Automatic kept GPU surfaces for settled visual subtrees (#821).
    kept_surfaces: KeptSurfacePool,
    /// The visuals whose pixels the layer moves in place of having them drawn again (section 9.152
    /// of desktop-performance.md).
    moves: Moves,
    /// Demand-rooted overlay coordinator handle attached only when a
    /// `NativeControlHost` is active (+0 B in `samples/HelloWorld`, #2499).
    overlay_coordinator: RefCell<Option<Rc<dyn Any>>>,
    /// Optional GPU/native spatial hit-tester synchronized from this target's server visual tree.
    spatial_hit_tester: RefCell<Option<crate::hit_testing::GpuSpatialHitTester>>,
    /// Monotonic generation bumped whenever `update()` refreshes transforms or clip bounds.
    spatial_sync_generation: Cell<u64>,
}

/// Zero-allocation dirty rect collector used before the first frame is presented (#753).
struct RootOnlyDirtyRectCollector {
    any_dirty: Cell<bool>,
}

impl RootOnlyDirtyRectCollector {
    fn new() -> Self {
        Self { any_dirty: Cell::new(false) }
    }
}

impl IDirtyRectCollector for RootOnlyDirtyRectCollector {
    #[inline]
    fn add_rect(&self, rect: LtrbRect) {
        if !rect.is_zero_size() {
            self.any_dirty.set(true);
        }
    }
}

/// The side, in logical units, of the offscreen scene the effects are
/// prewarmed in; each is drawn over the middle half of it.
const EFFECT_PREWARM_SIZE: f64 = 128.0;

crate::ferro_thread_local! {
    /// The generation of the effect prewarm list each compositor of this
    /// thread prewarmed up to, by scaling (the programs of a blur depend on
    /// its radius in pixels).
    static PREWARMED_EFFECTS: RefCell<Vec<(Weak<ServerCompositor>, u64, u64)>> = const { RefCell::new(Vec::new()) };
}

fn compositor_prewarmed_effects(compositor: &Rc<ServerCompositor>, scaling: f64) -> u64 {
    PREWARMED_EFFECTS.with(|prewarmed| {
        let mut prewarmed = prewarmed.borrow_mut();
        prewarmed.retain(|(owner, ..)| owner.strong_count() > 0);
        prewarmed
            .iter()
            .find(|(owner, bits, _)| *bits == scaling.to_bits() && std::ptr::eq(owner.as_ptr(), Rc::as_ptr(compositor)))
            .map_or(0, |(.., generation)| *generation)
    })
}

fn set_compositor_prewarmed_effects(compositor: &Rc<ServerCompositor>, scaling: f64, generation: u64) {
    PREWARMED_EFFECTS.with(|prewarmed| {
        let mut prewarmed = prewarmed.borrow_mut();
        match prewarmed
            .iter_mut()
            .find(|(owner, bits, _)| *bits == scaling.to_bits() && std::ptr::eq(owner.as_ptr(), Rc::as_ptr(compositor)))
        {
            Some(entry) => entry.2 = entry.2.max(generation),
            None => prewarmed.push((Rc::downgrade(compositor), scaling.to_bits(), generation)),
        }
    });
}

impl ServerCompositionTarget {
    /// Whether the target has been disposed. A disposed target stays in
    /// the table of the compositor until its id is released.
    #[cfg(any(test, feature = "frame-capture"))]
    pub fn is_disposed(&self) -> bool {
        self.disposed.get()
    }

    /// `id` is the identity of the target, allocated by the UI thread so
    /// that it can match readback data against it.
    pub fn new(compositor: &Rc<ServerCompositor>, surfaces: RenderSurfaces, id: i64) -> Rc<ServerCompositionTarget> {
        let mut dirty_rects: Option<Rc<dyn IDirtyRectTracker>> = None;
        // Not the service locator: a target is created by the thread that
        // applies the batch. The render interface is lent for the call.
        compositor.render_interface().with_platform_render_interface(|platform_render| {
            if platform_render.supports_regions() && compositor.options().region_dirty_rect_clipping() {
                let options = compositor.options();
                dirty_rects = Some(match (options.max_dirty_rects, options.dirty_rect_merge_eagerness) {
                    // The places that changed (section 9.150 of desktop-performance.md).
                    (None, None) => Rc::new(ChangedPlaces::new(platform_render)),
                    (Some(..=0), _) => Rc::new(RegionDirtyRectTracker::new(platform_render)),
                    // WPF uses 50K, we want to be more conservative.
                    (most, eagerness) => Rc::new(MultiDirtyRectTracker::new(
                        platform_render,
                        most.unwrap_or(24),
                        eagerness.unwrap_or(1000.0),
                    )),
                });
            }
        });
        let dirty_rects = dirty_rects.unwrap_or_else(|| Rc::new(SingleDirtyRectTracker::new()));

        Rc::new_cyclic(|this: &Weak<ServerCompositionTarget>| {
            let owner: Weak<dyn IAnimatedServerObject> = this.clone();
            ServerCompositionTarget {
                this: this.clone(),
                object: ServerObject::new(compositor, owner),
                compositor: Rc::downgrade(compositor),
                props: ServerCompositionTargetProps::new(),
                surfaces,
                overlays: CompositionTargetOverlays::new(compositor),
                render_target: RefCell::new(None),
                layer_size: Cell::new(PixelSize::default()),
                layer: RefCell::new(None),
                update_requested: Cell::new(false),
                redraw_requested: Cell::new(false),
                full_redraw_requested: Cell::new(false),
                output_transform: Cell::new(Matrix::IDENTITY),
                partial_presentation_history: RefCell::new(None),
                disposed: Cell::new(false),
                attached_visuals: RefCell::new(FxHashMap::default()),
                dirty_rects,
                draws_rects_apart: Cell::new(false),
                walks_once: Cell::new(false),
                places: RefCell::default(),
                separate_rects: RefCell::new(Vec::new()),
                last_walks: Cell::default(),
                backdrop_in_dirty_area: Cell::new(false),
                id,
                debug_events: RefCell::new(None),
                rendered_visuals: Cell::new(0),
                visited_visuals: Cell::new(0),
                is_waiting_for_ready_render_target: Cell::new(false),
                is_waiting_for_render_loop_wakeup: Cell::new(false),
                frame_times: RefCell::new(
                    std::env::var("FERROUI_FRAME_TIMES").is_ok_and(|value| value == "1").then(Vec::new),
                ),
                render_counters_reported: RefCell::new(None),
                slow_frame_ms: std::env::var("FERROUI_SLOW_FRAME_MS")
                    .ok()
                    .and_then(|value| value.trim().parse::<f64>().ok())
                    .filter(|value| value.is_finite() && *value >= 0.0),
                frames_drawn: Cell::new(0),
                prewarmed_effects: Cell::new(0),
                effect_prewarm_disabled: std::env::var("FERROUI_EFFECT_PREWARM").is_ok_and(|value| value == "0"),
                drew_frame: Cell::new(false),
                only_presented_held_frame: Cell::new(false),
                layer_unpresented: Cell::new(false),
                has_presented_first_frame: Cell::new(false),
                backdrop_regions: RefCell::new(Vec::new()),
                kept_surfaces: KeptSurfacePool::new(),
                moves: Moves::default(),
                overlay_coordinator: RefCell::new(None),
                spatial_hit_tester: RefCell::new(None),
                spatial_sync_generation: Cell::new(0),
            }
        })
    }

    /// Makes dirty the whole of every backdrop the dirty area touches,
    /// until no more is added: a blurred backdrop drawn in part would mix the
    /// new pixels with the old ones (winui-materials.md, the backdrop). The
    /// dirty area is the final one, which is what the frame draws: a tracker
    /// answers `intersects` for nothing else, and the final area is larger
    /// than the rectangles that were added.
    fn expand_dirty_rects_over_backdrops(&self, render_bounds: LtrbRect) {
        self.backdrop_in_dirty_area.set(false);
        let mut regions = self.backdrop_regions.borrow_mut();
        regions.retain(|(visual, _)| visual.upgrade().is_some_and(|visual| visual.has_root()));
        if regions.is_empty() {
            return;
        }
        let mut added = vec![false; regions.len()];
        loop {
            let mut changed = false;
            for (index, (_, region)) in regions.iter().enumerate() {
                if !added[index] && self.dirty_rects.intersects(*region) {
                    self.dirty_rects.include(*region, render_bounds);
                    self.backdrop_in_dirty_area.set(true);
                    added[index] = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// Whether something in the target paints what is behind it.
    pub(super) fn has_backdrops(&self) -> bool {
        !self.backdrop_regions.borrow().is_empty()
    }

    /// Keeps the backdrops drawn in the frame that just ended, replacing the
    /// areas of the visuals that drew again.
    fn record_backdrop_regions(&self) {
        let drawn = super::take_backdrop_regions();
        if drawn.is_empty() {
            return;
        }
        let mut regions = self.backdrop_regions.borrow_mut();
        for (visual, region) in drawn {
            regions.retain(|(existing, _)| !existing.ptr_eq(&visual));
            regions.push((visual, region));
        }
    }

    pub fn compositor(&self) -> Option<Rc<ServerCompositor>> {
        self.compositor.upgrade()
    }

    pub fn dirty_rects(&self) -> &Rc<dyn IDirtyRectTracker> {
        &self.dirty_rects
    }

    pub fn id(&self) -> i64 {
        self.id
    }

    pub fn debug_events(&self) -> Option<Arc<dyn ICompositionTargetDebugEvents>> {
        self.debug_events.borrow().clone()
    }

    pub fn set_debug_events(&self, value: Option<Arc<dyn ICompositionTargetDebugEvents>>) {
        *self.debug_events.borrow_mut() = value;
    }

    /// Attaches (or detaches) a persistent GPU/native
    /// [`ISpatialHitTestTarget`](crate::platform::ISpatialHitTestTarget) to this server target.
    pub fn set_spatial_hit_test_target(
        &self,
        target: Option<Arc<dyn crate::platform::ISpatialHitTestTarget>>,
    ) {
        *self.spatial_hit_tester.borrow_mut() = target
            .map(|t| crate::hit_testing::GpuSpatialHitTester::new(Some(t)));
    }

    /// Returns the attached server-side spatial hit-test target, if any.
    pub fn spatial_hit_test_target(
        &self,
    ) -> Option<Arc<dyn crate::platform::ISpatialHitTestTarget>> {
        self.spatial_hit_tester
            .borrow()
            .as_ref()
            .and_then(|tester| tester.target().cloned())
    }

    /// Synchronizes the attached server-side [`GpuSpatialHitTester`](crate::hit_testing::GpuSpatialHitTester)
    /// from the live server visual tree. Static frames return `Ok(false)` in O(1).
    pub fn sync_spatial_hit_tester(&self) -> Result<bool, String> {
        let Some(root) = self.root() else {
            return Ok(false);
        };
        let mut slot = self.spatial_hit_tester.borrow_mut();
        let Some(tester) = slot.as_mut() else {
            return Ok(false);
        };
        let generation = self.spatial_sync_generation.get().max(1);
        let mut entities = Vec::new();
        let mut next_entity_id = 1u32;
        let mut next_z_order = 1u32;
        Self::collect_server_spatial_subtree(
            &root,
            Matrix::IDENTITY,
            1.0,
            None,
            &mut entities,
            &mut next_entity_id,
            &mut next_z_order,
        );
        tester.sync_entries(generation, &entities, &[], &[])
    }

    /// Executes an accelerated front-to-back point query against the attached server spatial index.
    pub fn hit_test_point_spatial(
        &self,
        point: crate::Point,
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<Matrix>,
        max_results: usize,
    ) -> Vec<crate::platform::SpatialHitMatch> {
        if self.spatial_hit_tester.borrow().is_none() {
            return Vec::new();
        }
        let _ = self.sync_spatial_hit_tester();
        self.spatial_hit_tester
            .borrow()
            .as_ref()
            .map_or_else(Vec::new, |tester| {
                tester.hit_test_point(point, tolerance, filter_mask, inv_camera, max_results)
            })
    }

    /// Executes an accelerated Window/Crossing marquee query against the attached server spatial index.
    pub fn hit_test_marquee_spatial(
        &self,
        rect: crate::Rect,
        mode: crate::platform::SpatialMarqueeMode,
        shape: crate::platform::SpatialMarqueeShape,
        filter_mask: u32,
        inv_camera: Option<Matrix>,
        max_results: usize,
    ) -> (Vec<crate::platform::SpatialHitMatch>, u32) {
        if self.spatial_hit_tester.borrow().is_none() {
            return (Vec::new(), 0);
        }
        let _ = self.sync_spatial_hit_tester();
        self.spatial_hit_tester
            .borrow()
            .as_ref()
            .map_or_else(|| (Vec::new(), 0), |tester| {
                tester.hit_test_marquee(rect, mode, shape, filter_mask, inv_camera, max_results)
            })
    }

    fn collect_server_spatial_subtree(
        visual: &Rc<ServerCompositionVisual>,
        parent_world: Matrix,
        parent_opacity: f32,
        parent_clip: Option<(f32, f32, f32, f32)>,
        entities: &mut Vec<crate::platform::SpatialEntityRecord>,
        next_entity_id: &mut u32,
        next_z_order: &mut u32,
    ) {
        let eff_opacity = parent_opacity * visual.opacity();
        if !visual.visible() || !visual.is_hit_test_visible() || eff_opacity <= 0.0 {
            return;
        }
        let world = visual.combined_transform_matrix() * parent_world;
        let size = visual.size();
        let rect_aabb = |r: crate::Rect| -> Option<(f32, f32, f32, f32)> {
            let pts = [
                world.transform(crate::Point::new(r.x, r.y)),
                world.transform(crate::Point::new(r.right(), r.y)),
                world.transform(crate::Point::new(r.right(), r.bottom())),
                world.transform(crate::Point::new(r.x, r.bottom())),
            ];
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for p in pts {
                if !p.x.is_finite() || !p.y.is_finite() {
                    return None;
                }
                min_x = min_x.min(p.x);
                min_y = min_y.min(p.y);
                max_x = max_x.max(p.x);
                max_y = max_y.max(p.y);
            }
            (max_x > min_x && max_y > min_y)
                .then_some((min_x as f32, min_y as f32, max_x as f32, max_y as f32))
        };
        let intersect = |a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)| -> Option<(f32, f32, f32, f32)> {
            let min_x = a.0.max(b.0);
            let min_y = a.1.max(b.1);
            let max_x = a.2.min(b.2);
            let max_y = a.3.min(b.3);
            (max_x > min_x && max_y > min_y).then_some((min_x, min_y, max_x, max_y))
        };

        let mut clip_aabb = parent_clip;
        if visual.clip_to_bounds() {
            let Some(bc) = rect_aabb(crate::Rect::new(0.0, 0.0, size.x.max(0.0), size.y.max(0.0))) else {
                return;
            };
            clip_aabb = match clip_aabb {
                Some(prev) => intersect(prev, bc),
                None => Some(bc),
            };
            if clip_aabb.is_none() {
                return;
            }
        }
        if let Some(geom) = visual.clip() {
            let Some(gc) = rect_aabb(geom.bounds()) else {
                return;
            };
            clip_aabb = match clip_aabb {
                Some(prev) => intersect(prev, gc),
                None => Some(gc),
            };
            if clip_aabb.is_none() {
                return;
            }
        }

        if size.x > 0.0 && size.y > 0.0 {
            if let Some(raw) = rect_aabb(crate::Rect::new(0.0, 0.0, size.x, size.y)) {
                let effective = match clip_aabb {
                    Some(c) => intersect(raw, c),
                    None => Some(raw),
                };
                if let Some((min_x, min_y, max_x, max_y)) = effective {
                    let entity_id = *next_entity_id;
                    *next_entity_id = next_entity_id.saturating_add(1);
                    let z_order = *next_z_order;
                    *next_z_order = next_z_order.saturating_add(1);
                    entities.push(crate::platform::SpatialEntityRecord::new(
                        min_x,
                        min_y,
                        max_x,
                        max_y,
                        entity_id,
                        Rc::as_ptr(visual) as usize as u32,
                        z_order,
                        crate::platform::SpatialEntityKind::Rect,
                        0,
                    ));
                }
            }
        }

        if let Some(children) = visual.children() {
            for child in children.list().iter() {
                Self::collect_server_spatial_subtree(
                    child,
                    world,
                    eff_opacity,
                    clip_aabb,
                    entities,
                    next_entity_id,
                    next_z_order,
                );
            }
        }
    }

    pub fn rendered_visuals(&self) -> i32 {
        self.rendered_visuals.get()
    }

    pub fn visited_visuals(&self) -> i32 {
        self.visited_visuals.get()
    }

    pub fn pixel_size(&self) -> PixelSize {
        PixelSize::from_size_ceiling(self.size(), self.scaling())
    }

    /// Returns true if the target is enabled and has pending work but its
    /// render target was not ready.
    pub fn is_waiting_for_ready_render_target(&self) -> bool {
        self.is_waiting_for_ready_render_target.get()
    }

    /// Returns true if the target's render target is waiting for a render
    /// loop wakeup (i.e. the platform will call Wakeup() when ready, no
    /// need to keep polling).
    pub fn is_waiting_for_render_loop_wakeup(&self) -> bool {
        self.is_waiting_for_render_loop_wakeup.get()
    }

    // --- generated properties -------------------------------------------------

    pub fn root(&self) -> Option<Rc<ServerCompositionVisual>> {
        self.props.root().and_then(|o| o.into_any_rc().downcast::<ServerCompositionVisual>().ok())
    }

    pub fn is_enabled(&self) -> bool {
        self.props.is_enabled()
    }

    pub fn debug_overlays(&self) -> RendererDebugOverlays {
        self.props.debug_overlays()
    }

    pub fn last_layout_pass_timing(&self) -> LayoutPassTiming {
        self.props.last_layout_pass_timing()
    }

    pub fn scaling(&self) -> f64 {
        self.props.scaling()
    }

    pub fn size(&self) -> Size {
        self.props.size()
    }

    pub fn transparency_level(&self) -> CompositionTransparencyLevel {
        self.props.transparency_level()
    }

    pub fn platform_specific_scene_info(&self) -> Option<std::sync::Arc<dyn Any + Send + Sync>> {
        self.props.platform_specific_scene_info()
    }

    // ---------------------------------------------------------------------------

    pub fn update(self: &Rc<Self>, diagnostics_compositor_global_update_elapsed_time: Duration) {
        let Some(compositor) = self.compositor() else { return };
        if self.disposed.get() {
            compositor.remove_composition_target(self);
            return;
        }

        let Some(root) = self.root() else { return };

        self.overlays.record_global_compositor_update_time(self, diagnostics_compositor_global_update_elapsed_time);
        self.overlays.mark_update_call_start(self);

        let scaling = self.scaling();
        let transform = Matrix::create_scale(scaling, scaling);
        let pixel_size = self.pixel_size();
        let root_bounds = LtrbRect::new(0.0, 0.0, pixel_size.width as f64, pixel_size.height as f64);
        if !self.has_presented_first_frame.get() && self.debug_events().is_none() {
            let root_collector = Rc::new(RootOnlyDirtyRectCollector::new());
            root.update_root(root_collector.clone(), transform, root_bounds);
            if root_collector.any_dirty.get() {
                self.full_redraw_requested.set(true);
                self.redraw_requested.set(true);
            }
        } else {
            let tracker: Rc<dyn IDirtyRectCollector> = self.dirty_rects.clone();
            let collector: Rc<dyn IDirtyRectCollector> = match self.debug_events() {
                Some(events) => Rc::new(DebugEventsDirtyRectCollectorProxy::new(tracker, events)),
                None => tracker,
            };
            if self.moves.has_noted() {
                root.update_root_with_moves(collector.clone(), transform, root_bounds, Some(&self.moves));
                let regions = self.backdrop_regions.borrow();
                self.moves.end_pass(&root, transform, &*collector, &|rect| {
                    regions.iter().any(|(_, region)| region.intersects(rect))
                });
            } else {
                root.update_root(collector, transform, root_bounds);
            }
        }
        self.spatial_sync_generation
            .set(self.spatial_sync_generation.get().saturating_add(1));
        if let Some(tester) = self.spatial_hit_tester.borrow_mut().as_mut() {
            tester.invalidate();
        }
        self.update_requested.set(false);
        self.overlays.mark_update_call_end(self);
    }

    /// The visuals that moved since the last frame.
    pub(super) fn moves(&self) -> &Moves {
        &self.moves
    }

    /// Whether the next frame may be drawn with pixels of the layer that the layer moves to another
    /// place: it has all of the last frame, nothing changed in it since that is not drawn yet, and
    /// only the layer has to be told what is moved.
    pub(super) fn can_move_pixels(&self) -> bool {
        self.has_presented_first_frame.get()
            && !self.full_redraw_requested.get()
            && self.dirty_rects.is_empty()
            && !self.moves.has_ready()
            && !self.dirty_rects.is_single_dirty_rect_tracker()
            && self.layer_size.get() == self.pixel_size()
            && self.layer.borrow().as_ref().is_some_and(|layer| layer.move_pixels(&[]) && !layer.is_corrupted())
            && self.render_target.borrow().as_ref().is_some_and(|target| !target.supports_partial_presentation())
            && !self.compositor().is_some_and(|compositor| compositor.has_registered_lights())
    }

    /// The whole target is drawn again.
    fn draw_all(&self, render_bounds: LtrbRect) {
        self.moves.forget();
        self.dirty_rects.initialize(render_bounds);
        self.dirty_rects.add_rect(render_bounds);
    }

    pub fn render(self: &Rc<Self>) {
        self.drew_frame.set(false);
        self.only_presented_held_frame.set(false);
        if self.frame_times.borrow().is_none() && self.slow_frame_ms.is_none() {
            return self.render_frame();
        }
        let start = std::time::Instant::now();
        self.render_frame();
        if self.drew_frame.get() {
            let elapsed = start.elapsed();
            if let Some(times) = self.frame_times.borrow_mut().as_mut() {
                times.push(elapsed);
            }
            let frame = self.frames_drawn.get();
            self.frames_drawn.set(frame + 1);
            let ms = elapsed.as_secs_f64() * 1000.0;
            if self.slow_frame_ms.is_some_and(|threshold| ms >= threshold) {
                eprintln!("slow frame of composition target {}: frame {frame} took {ms:.3} ms", self.id);
            }
        }
    }

    /// Whether the last [`render`](Self::render) got as far as drawing a
    /// frame.
    pub(crate) fn drew_frame(&self) -> bool {
        self.drew_frame.get()
    }

    /// Whether the last render drew no scene: all it did was to present the
    /// frame the layer held back.
    pub(crate) fn only_presented_held_frame(&self) -> bool {
        self.only_presented_held_frame.get()
    }

    /// Whether the layer of the target holds a frame back: what the target
    /// drew last is presented by its next frame
    /// ([`IDrawingContextLayerImpl::has_pending_frame`]).
    pub fn has_pending_frame(&self) -> bool {
        self.layer_unpresented.get() || self.layer.borrow().as_ref().is_some_and(|layer| layer.has_pending_frame())
    }

    /// The layer of the target, when this frame may be drawn into it before
    /// the target is asked for its drawing context: the target and the layer
    /// allow it, the batches miss display frames
    /// ([`ServerCompositor::draws_layers_ahead`]), the layer is the one the
    /// frame needs, and nothing is drawn over it on the target (section 9.51
    /// of desktop-performance.md).
    fn layer_to_draw_ahead(
        &self,
        compositor: &ServerCompositor,
        render_target: &Rc<dyn IRenderTarget>,
        scene_info: &RenderTargetSceneInfo,
    ) -> Option<Rc<dyn IDrawingContextLayerImpl>> {
        if !compositor.draws_layers_ahead()
            || self.overlays.require_layer()
            || !render_target.prepare_frame_ahead(scene_info)
        {
            return None;
        }
        let layer = self.layer.borrow().clone()?;
        (scene_info.size == self.layer_size.get() && !layer.is_corrupted() && layer.draws_ahead_of_target())
            .then_some(layer)
    }

    /// The beginning of a frame that draws the tree: the layer moves what
    /// only moved, the dirty rectangles are final, with the backdrops they
    /// touch, and the frame is counted.
    fn begin_scene(&self, render_bounds: LtrbRect, pixel_size: PixelSize, layer: Option<&dyn IDrawingContextLayerImpl>) {
        use crate::diagnostics::perf_counters::{add, PerfCounter};
        self.kept_surfaces.begin_frame(self.compositor().map_or(std::time::Duration::ZERO, |compositor| compositor.server_now()));
        super::take_backdrop_regions();
        if self.moves.has_ready() {
            let moves = self.moves.take_ready();
            if layer.is_some_and(|layer| layer.move_pixels(&moves)) {
                let pixels = moves.iter().map(|moved| moved.kept().map_or(0, |kept| kept.width() * kept.height()));
                add(PerfCounter::RenderPixelsMoved, pixels.sum::<i32>() as u64);
            } else {
                moves.iter().for_each(|moved| self.dirty_rects.add_rect(moved.area.to_ltrb_rect_unscaled()));
            }
        }
        self.dirty_rects.finalize_frame(render_bounds);
        self.expand_dirty_rects_over_backdrops(render_bounds);
        let dirty = self.dirty_rects.combined_rect().intersect_or_empty(render_bounds);
        add(PerfCounter::RenderFramesDrawn, 1);
        add(PerfCounter::RenderDirtyBoundsPixels, (dirty.width().max(0.0) * dirty.height().max(0.0)) as u64);
        add(PerfCounter::RenderTargetPixels, (pixel_size.width as u64) * (pixel_size.height as u64));
    }

    /// Puts the rectangles of a frame that is drawn one at a time into `separate_rects`: one that
    /// holds them all where a backdrop reads what the frame draws behind it.
    fn find_walk_rects(&self) {
        let mut rects = self.separate_rects.borrow_mut();
        self.dirty_rects.walk_rects(&mut rects);
        if rects.len() > 1 && self.backdrop_in_dirty_area.get() {
            let all = rects.iter().copied().reduce(|all, rect| all.union(rect)).unwrap_or_default();
            rects.clear();
            rects.push(all);
        }
    }

    /// The rectangles of `separate_rects` where one walk is to draw into all of them.
    fn places_of_walk(&self) -> Option<Ref<'_, Places>> {
        let rects = self.separate_rects.borrow();
        if !self.walks_once.get() || rects.len() < 2 {
            return None;
        }
        self.places.borrow_mut().set(&rects);
        Some(self.places.borrow())
    }

    /// Draws the scene into the part of `places` that is in `part` of the surface, with one walk
    /// that visits what is in `cull`.
    fn render_in_places(
        &self,
        context: &mut dyn IDrawingContextImpl,
        root: &Rc<ServerCompositionVisual>,
        places: &Places,
        (part, cull): (LtrbRect, LtrbRect),
        walks: &mut LastWalks,
    ) -> (i32, i32) {
        if !places.touches(part) {
            return (0, 0);
        }
        let in_places = InPlaces { places, part, transform: context.transform() };
        in_places.clear(context);
        let scaling = self.scaling();
        context.set_transform(Matrix::create_scale(scaling, scaling));
        let counts = root.render_in_places(context, cull, in_places);
        walks.add_places(places, part, counts.0);
        counts
    }

    /// Keeps what the walks of the frame came to, for the next one.
    fn note_walks(&self, compositor: &ServerCompositor, walks: LastWalks) {
        use crate::diagnostics::perf_counters::{add, PerfCounter};
        add(PerfCounter::RenderWalks, u64::from(walks.walks));
        add(PerfCounter::RenderWalkPixels, walks.pixels as u64);
        self.keep_walks(compositor, walks, self.walks_once.get());
    }

    fn keep_walks(&self, compositor: &ServerCompositor, walks: LastWalks, once: bool) {
        let walks = LastWalks { drawn: compositor.pools().take_drawn(), ..walks };
        let before = self.last_walks.get();
        let (cuts, dense) = (walks.cuts_after(before.cuts, once), walks.dense_after(before.dense));
        self.last_walks.set(LastWalks { cuts, dense, ..walks });
    }

    /// The end of a frame: nothing is dirty any more.
    fn end_frame(&self, render_bounds: LtrbRect) {
        self.kept_surfaces.end_frame();
        self.rendered_visuals.set(0);
        self.visited_visuals.set(0);
        self.redraw_requested.set(false);
        self.moves.forget();
        self.dirty_rects.initialize(render_bounds);
    }

    /// The times of the frames the target drew, as a line of text: their
    /// count, median, mean, 95th percentile and longest.
    fn frame_times_summary(&self) -> Option<String> {
        let mut times = self.frame_times.borrow().clone()?;
        if times.is_empty() {
            return None;
        }
        times.sort_shared_by(Ord::cmp);
        let ms = |duration: std::time::Duration| duration.as_secs_f64() * 1000.0;
        let mean = times.iter().map(|time| ms(*time)).sum::<f64>() / times.len() as f64;
        Some(format!(
            "frame times of composition target {}: {} frames; ms per frame: median {:.3}, mean {:.3}, p95 {:.3}, max {:.3}",
            self.id,
            times.len(),
            ms(times[times.len() / 2]),
            mean,
            ms(times[(times.len() * 95 / 100).min(times.len() - 1)]),
            ms(times[times.len() - 1]),
        ))
    }

    fn render_frame(self: &Rc<Self>) {
        self.is_waiting_for_ready_render_target.set(false);
        self.is_waiting_for_render_loop_wakeup.set(false);

        if self.disposed.get() {
            return;
        }

        let Some(root) = self.root() else { return };
        let Some(compositor) = self.compositor() else { return };

        let corrupted = self.render_target.borrow().as_ref().is_some_and(|t| t.platform_render_target_state().is_corrupted);
        if corrupted {
            if let Some(layer) = self.layer.borrow_mut().take() {
                layer.dispose();
            }
            self.layer_unpresented.set(false);
            if let Some(render_target) = self.render_target.borrow_mut().take() {
                render_target.dispose();
            }
            self.redraw_requested.set(true);
            self.full_redraw_requested.set(true);
            *self.partial_presentation_history.borrow_mut() = None;
        }

        if self.render_target.borrow().is_none() {
            let surfaces = (self.surfaces)();
            if !compositor.is_ready_to_create_render_target(&surfaces) {
                self.is_waiting_for_ready_render_target.set(self.is_enabled());
                return;
            }
            let render_target = compositor.create_render_target(&surfaces);
            *self.render_target.borrow_mut() = Some(render_target);
        }
        let Some(render_target) = self.render_target.borrow().clone() else { return };

        // A frame the layer holds back is presented by this tick, also when
        // the tick has nothing to draw (section 9.33 of
        // desktop-performance.md).
        let present_pending = self.has_pending_frame();
        if self.dirty_rects.is_empty()
            && !self.redraw_requested.get()
            && !self.update_requested.get()
            && !present_pending
        {
            return;
        }

        self.redraw_requested.set(self.redraw_requested.get() | !self.dirty_rects.is_empty());

        if !self.redraw_requested.get() && !present_pending {
            return;
        }

        let state = render_target.platform_render_target_state();
        if !state.is_ready {
            self.is_waiting_for_ready_render_target.set(self.is_enabled());
            self.is_waiting_for_render_loop_wakeup
                .set(self.is_enabled() && state.will_wake_up_render_loop_when_ready);
            return;
        }

        let properties = render_target.properties();
        // A target that applies a clip of several rectangles to each draw
        // is given the dirty rectangles one at a time (section 9.56 of
        // desktop-performance.md).
        self.draws_rects_apart.set(render_target.clips_regions_per_draw());
        let pixel_size = self.pixel_size();
        // A target in another orientation than the scene (upstream 9b3e9c881b): the scene is
        // drawn into the layer, and the layer and the overlays are drawn rotated. Exact quarter
        // turns keep the pixel edges aligned. A change of the rotation redraws everything.
        let output_transform = output_transform(render_target.required_rotation_for_orientation(), pixel_size);
        if self.output_transform.replace(output_transform) != output_transform {
            *self.partial_presentation_history.borrow_mut() = None;
            self.full_redraw_requested.set(true);
        }
        // A target that presents partially repaints, in the buffer a frame draws into, what
        // changed since that buffer was drawn (upstream 070c3be990); not with debug overlays.
        let use_partial_presentation =
            render_target.supports_partial_presentation() && self.debug_overlays() == RendererDebugOverlays::NONE;
        // What other renders drew is not of the frame that begins.
        compositor.pools().take_drawn();
        // A target that costs more than the walk for another rectangle has the area of before, and
        // so has one that tells the platform the rectangles.
        let free = self.draws_rects_apart.get() && render_target.draws_rects_freely() && !use_partial_presentation;
        let (most, clean) = if free { self.last_walks.get().limits() } else { (24, 1000.0) };
        self.dirty_rects.limit_rects(most, clean, free);
        // The light on a visual is drawn over a layer of all of it, and so is a frame in a layer of its own.
        self.walks_once.set(
            free && !compositor.has_registered_lights() && !compositor.options().use_save_layer_root_clip.unwrap_or(false),
        );
        // Export targets need the original draw commands. A non-retained target can explicitly
        // prefer direct full-frame drawing; the context properties below then invalidate the
        // complete viewport each redraw.
        let need_layer = !output_transform.is_identity()
            || self.overlays.require_layer() // Check if we don't need overlays
            // Check if render target can be rendered to directly and preserves the previous frame,
            // presents partially, or explicitly prefers direct full-frame drawing
            || !(properties.is_suitable_for_direct_rendering
                && (properties.retains_previous_frame_contents
                    || use_partial_presentation
                    || render_target.prefers_full_frame_rendering()));

        let scene_info = RenderTargetSceneInfo {
            size: pixel_size,
            scaling: self.scaling(),
            logical_size: self.size(),
            transparency_level: self.transparency_level(),
            platform_specific_scene_info: self.platform_specific_scene_info(),
        };
        self.drew_frame.set(true);
        let render_bounds = LtrbRect::new(0.0, 0.0, pixel_size.width as f64, pixel_size.height as f64);

        // Where the target and its layer allow it, the tree is drawn into
        // the layer before the target is asked for its drawing context
        // (section 9.51 of desktop-performance.md): the wait for the surface
        // of the target comes after the drawing, not before it.
        let mut drawn_ahead = false;
        let mut full_redraw_consumed_ahead = false;
        // Not while presenting partially: the history captures the frame with the feature of
        // the drawing context, before anything of the frame is drawn.
        let layer_ahead = (need_layer && !use_partial_presentation)
            .then(|| self.layer_to_draw_ahead(&compositor, &render_target, &scene_info))
            .flatten();
        if let Some(layer) = layer_ahead {
            let held_before = self.has_pending_frame();
            if self.full_redraw_requested.replace(false) {
                full_redraw_consumed_ahead = true;
                self.draw_all(render_bounds);
            }
            if !self.dirty_rects.is_empty() {
                self.begin_scene(render_bounds, pixel_size, Some(&*layer));
                let dirty = self.dirty_rects.combined_rect().intersect_or_empty(render_bounds);
                let rows = (dirty.top.floor() as i32 - 1, dirty.bottom.ceil() as i32 + 1);
                self.render_root_to_layer(&compositor, &*layer, &root, Some(rows));
                self.record_backdrop_regions();
                self.layer_unpresented.set(true);
                drawn_ahead = true;
                // The layer holds this frame back and held none before it:
                // what a blit shows is the frame the target presented last.
                // The tick presents nothing, and does not wait for a surface
                // of the target; the next tick presents this frame.
                if !held_before && layer.has_pending_frame() {
                    self.end_frame(render_bounds);
                    self.has_presented_first_frame.set(true);
                    self.report_render_counters();
                    return;
                }
            }
        }

        let (mut render_target_context, properties) = match render_target.try_create_drawing_context(&scene_info) {
            Ok(created) => created,
            Err(error) => {
                // A frame drawn ahead stays in the layer, and is presented
                // by the next tick that has the target. If a full redraw was
                // consumed before target creation failed without drawing ahead
                // (or the target is corrupted), restore the request so the
                // next ready tick repaints the full surface (#2325).
                if full_redraw_consumed_ahead && (!drawn_ahead || matches!(error, RenderTargetError::Corrupted(_))) {
                    self.full_redraw_requested.set(true);
                }
                if drawn_ahead {
                    self.end_frame(render_bounds);
                }
                if matches!(error, RenderTargetError::NotReady(_)) {
                    self.is_waiting_for_ready_render_target.set(self.is_enabled());
                }
                return;
            }
        };

        // Whether the platform refused the dirty rectangles of a partial frame: the frame is not
        // presented, and the next one starts again from a whole repaint.
        let mut refused = false;
        // The feature of the drawing context, taken only when the frame presents partially: a
        // context whose feature is not taken presents the whole buffer.
        let partial_presentation = use_partial_presentation
            .then(|| render_target_context.get_feature(TypeId::of::<dyn IPartialPresentationFeature>()))
            .flatten()
            .and_then(|feature| feature.downcast_ref::<Rc<dyn IPartialPresentationFeature>>().cloned());

        {
            // A target that announced partial presentation and has no feature is drawn whole
            // (upstream throws).
            let mut full_redraw = use_partial_presentation && partial_presentation.is_none();

            let layer_is_stale = {
                let layer = self.layer.borrow();
                pixel_size != self.layer_size.get() || layer.as_ref().is_none_or(|layer| layer.is_corrupted())
            };
            if need_layer && layer_is_stale {
                if let Some(layer) = self.layer.borrow_mut().take() {
                    layer.dispose();
                }
                *self.layer.borrow_mut() = Some(render_target_context.create_layer(pixel_size));
                self.layer_size.set(pixel_size);
                self.layer_unpresented.set(false);
                drawn_ahead = false;
                full_redraw = true;
            } else if !need_layer {
                if let Some(layer) = self.layer.borrow_mut().take() {
                    layer.dispose();
                }
                self.layer_unpresented.set(false);
                drawn_ahead = false;
            }

            if self.full_redraw_requested.get()
                || (!need_layer
                    && (render_target.prefers_full_frame_rendering()
                        || (partial_presentation.is_none() && !properties.previous_frame_is_retained)))
            {
                self.full_redraw_requested.set(false);
                full_redraw = true;
            }

            if full_redraw {
                self.draw_all(render_bounds);
            }

            let layer = self.layer.borrow().clone();
            // Whether the tick draws the tree now. A tick that does not
            // still presents the frame it drew ahead, the frame its layer
            // holds back, or a retained layer into a fresh non-retained
            // swapchain drawable (such as a synchronous repaint).
            let draws = !drawn_ahead && !self.dirty_rects.is_empty();
            let needs_blit = layer.is_some() && !properties.previous_frame_is_retained;
            if draws || self.has_pending_frame() || needs_blit {
                if draws {
                    self.begin_scene(render_bounds, pixel_size, layer.as_deref());
                }
                let mut history_slot = self.partial_presentation_history.borrow_mut();
                let history = partial_presentation.as_ref().map(|feature| {
                    let history = history_slot.get_or_insert_with(PartialPresentationDirtyRectHistory::new);
                    history.before_draw(feature.clone(), &*self.dirty_rects);
                    history
                });
                match layer {
                    Some(layer) => {
                        if draws {
                            // The rows the frame can change: those of the dirty area, a row more on each side for
                            // the antialiased edges at its border.
                            let dirty = self.dirty_rects.combined_rect().intersect_or_empty(render_bounds);
                            let rows = (dirty.top.floor() as i32 - 1, dirty.bottom.ceil() as i32 + 1);
                            self.render_root_to_layer(&compositor, &*layer, &root, Some(rows));
                        } else if !drawn_ahead && self.has_pending_frame() {
                            layer.complete_pending_frame();
                            self.only_presented_held_frame.set(true);
                        }
                        self.layer_unpresented.set(false);

                        let rect = PixelRect::from_size(pixel_size).to_rect(1.0);
                        match history {
                            // The layer is copied into the rectangles the buffer needs: the
                            // history replays the frames this buffer missed and declares them
                            // before the first draw to the buffer. A rectangle copy works on a
                            // framebuffer without a stencil, and a blit could ignore the clip.
                            Some(history) => {
                                refused =
                                    !history.before_target_draw(&*self.dirty_rects, render_bounds, output_transform);
                                for dirty_rect in history.buffer_dirty_rects().iter().filter(|_| !refused) {
                                    render_target_context.set_transform(Matrix::IDENTITY);
                                    render_target_context.push_clip(dirty_rect.to_rect(1.0));
                                    render_target_context.clear(Colors::TRANSPARENT);
                                    render_target_context.set_transform(output_transform);
                                    render_target_context.draw_bitmap(&*layer, 1.0, rect, rect);
                                    render_target_context.pop_clip();
                                }
                            }
                            None => {
                                render_target_context.set_transform(output_transform);
                                // A blit copies pixels as they are: a rotated target draws the
                                // layer. A layer that covers the target replaces its pixels,
                                // which are those of a clear to transparent and the layer over
                                // it: no clear, and no read of the target.
                                let blits = layer.can_blit() && output_transform.is_identity();
                                if !(blits && layer.blit_replacing(&mut *render_target_context)) {
                                    render_target_context.clear(Colors::TRANSPARENT);
                                    if blits {
                                        layer.blit(&mut *render_target_context);
                                    } else {
                                        render_target_context.draw_bitmap(&*layer, 1.0, rect, rect);
                                    }
                                }
                            }
                        }
                        if !refused {
                            self.overlays.draw_with_transform(
                                self,
                                &mut *render_target_context,
                                true,
                                output_transform,
                            );
                        }
                    }
                    // Without a layer no frame is held back: the tick draws.
                    None => {
                        // The tracker is extended with what the buffer missed before the draw.
                        if let Some(history) = history {
                            refused = !history.before_target_draw(&*self.dirty_rects, render_bounds, output_transform);
                        }
                        if !refused {
                            self.render_root_to_context_with_clip(&compositor, &mut *render_target_context, &root);
                            self.overlays.draw(self, &mut *render_target_context, false);
                        }
                    }
                }
                drop(history_slot);
                if draws {
                    self.record_backdrop_regions();
                }
            }

            self.end_frame(render_bounds);
            if self.drew_frame.get() {
                self.has_presented_first_frame.set(true);
            }
        }
        // The frame is complete, which the feature needs before the context is disposed, or the
        // disposal cancels the presentation.
        if let Some(feature) = partial_presentation.as_ref().filter(|_| !refused) {
            feature.succeeded();
        }
        render_target_context.dispose();
        if refused {
            *self.partial_presentation_history.borrow_mut() = None;
            self.full_redraw_requested.set(true);
            self.redraw_requested.set(true);
        } else if partial_presentation.is_some() {
            if let Some(history) = self.partial_presentation_history.borrow_mut().as_mut() {
                history.after_successful_draw();
            }
        }
        self.report_render_counters();

        self.prewarm_effects(&compositor, &render_target, &scene_info);
    }

    /// With the feature `perf-counters` and `FERROUI_FRAME_TIMES=1`: every 300 frames drawn,
    /// prints what the render thread counted since the last report, a frame. The counters are
    /// those of this thread, so with several targets a report covers the frames of all of them.
    fn report_render_counters(&self) {
        super::unchanged_drawings::frame_drawn();
        use crate::diagnostics::perf_counters::{self, PerfCounter};
        if !perf_counters::ENABLED || self.frame_times.borrow().is_none() {
            return;
        }
        let now = perf_counters::snapshot();
        let mut last = self.render_counters_reported.borrow_mut();
        let counted = match last.as_ref() {
            Some(last) => now.since(last),
            None => now.clone(),
        };
        let frames = counted.get(PerfCounter::RenderFramesDrawn);
        if frames < 300 {
            return;
        }
        eprintln!("render thread counters of composition target {}:\n{}", self.id, counted.report_per(frames, "frame"));
        *last = Some(now);
    }

    /// After a frame: has the render target make the GPU programs of the
    /// effects registered for the prewarm (`effects::register_effect_prewarm`,
    /// #437) that neither this target nor another target of the compositor
    /// at the same scaling prewarmed, by drawing each once offscreen, through
    /// the painting of the effect brushes, at the scaling of the scene. A
    /// target tries each generation of the list once: one that does not
    /// prewarm (a raster target) is not asked again. One that puts it off
    /// (`IRenderTarget::is_prewarm_put_off`) is asked again after the next
    /// frame, whenever that is.
    fn prewarm_effects(
        &self,
        compositor: &Rc<ServerCompositor>,
        render_target: &Rc<dyn IRenderTarget>,
        scene_info: &RenderTargetSceneInfo,
    ) {
        use crate::effects::{
            effect_prewarm_effects_since, effect_prewarm_generation, effect_prewarm_since,
        };

        let prewarmed = self.prewarmed_effects.get();
        if self.effect_prewarm_disabled || effect_prewarm_generation() <= prewarmed {
            return;
        }
        let scaling = scene_info.scaling;
        let floor = prewarmed.max(compositor_prewarmed_effects(compositor, scaling));
        let (generation, graphs) = effect_prewarm_since(floor);
        // The custom effects that are runtime shaders (#455, E4).
        let effects = effect_prewarm_effects_since(floor);
        self.prewarmed_effects.set(generation);
        if graphs.is_empty() && effects.is_empty() {
            return;
        }

        let started = std::time::Instant::now();
        let side = (EFFECT_PREWARM_SIZE * scaling).ceil().clamp(1.0, 4096.0) as i32;
        let prewarm_scene = RenderTargetSceneInfo {
            size: PixelSize::new(side, side),
            logical_size: Size::new(EFFECT_PREWARM_SIZE, EFFECT_PREWARM_SIZE),
            ..scene_info.clone()
        };
        let area = crate::Rect::new(
            EFFECT_PREWARM_SIZE / 4.0,
            EFFECT_PREWARM_SIZE / 4.0,
            EFFECT_PREWARM_SIZE / 2.0,
            EFFECT_PREWARM_SIZE / 2.0,
        );
        let mut stand_in: Option<Option<Arc<crate::platform::SharedBitmapImpl>>> = None;
        let drew = render_target.prewarm(&prewarm_scene, &mut |context: &mut dyn IDrawingContextImpl| {
            // The source parameters are drawn as the noise of the materials:
            // an image decoded as the images of the application are.
            let stand_in = stand_in
                .get_or_insert_with(|| {
                    compositor
                        .render_interface()
                        .with_platform_render_interface(|render_interface| {
                            render_interface.load_bitmap(&mut std::io::Cursor::new(crate::media::NOISE_ASSET_PNG)).ok()
                        })
                        .flatten()
                })
                .clone();
            context.set_transform(Matrix::create_scale(scaling, scaling));
            if let Some(paint_graph) = EFFECT_GRAPH_PREWARM_HOOK.get() {
                for graph in &graphs {
                    paint_graph(
                        compositor,
                        graph.clone(),
                        stand_in.clone(),
                        context,
                        area,
                    );
                }
            }
            for effect in &effects {
                crate::brushes::paint_custom_effect_for_prewarm(
                    effect,
                    stand_in.clone(),
                    context,
                    area,
                );
            }
        });
        if !drew {
            if render_target.is_prewarm_put_off() {
                self.prewarmed_effects.set(prewarmed);
            }
            return;
        }
        set_compositor_prewarmed_effects(compositor, scaling, generation);
        if self.frame_times.borrow().is_some() || self.slow_frame_ms.is_some() {
            eprintln!(
                "effect prewarm of composition target {}: {} effects drawn offscreen in {:.3} ms",
                self.id,
                graphs.len() + effects.len(),
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
    }

    fn render_root_to_layer(
        &self,
        compositor: &ServerCompositor,
        layer: &dyn IDrawingContextLayerImpl,
        root: &Rc<ServerCompositionVisual>,
        dirty_rows: Option<(i32, i32)>,
    ) {
        let use_layer_clip = compositor.options().use_save_layer_root_clip.unwrap_or(false);
        let scaling = self.scaling();
        let pixel_size = self.pixel_size();
        let bounds = LtrbRect::new(0.0, 0.0, pixel_size.width as f64, pixel_size.height as f64);
        let apart = self.draws_rects_apart.get() && !self.dirty_rects.is_single_dirty_rect_tracker();
        if apart {
            self.find_walk_rects();
        }
        let mut counts = (0i32, 0i32);
        let mut walks = LastWalks::default();
        let handled = {
            let separate = apart.then(|| self.separate_rects.borrow());
            let places = if apart { self.places_of_walk() } else { None };
            layer.record_in_bands(dirty_rows, &mut |band_bounds, context| {
                // Inflate the culling strip by 1 px vertically so antialiased fringes straddling a
                // horizontal band seam are always recorded into both adjacent bands while pixel
                // clips and clears stay bounded to `band_bounds`.
                let band_cull = LtrbRect::new(
                    band_bounds.left,
                    (band_bounds.top - 1.0).max(bounds.top),
                    band_bounds.right,
                    (band_bounds.bottom + 1.0).min(bounds.bottom),
                );
                if let Some(places) = places.as_deref() {
                    let cull = bounds.intersect_or_empty(band_cull);
                    let (visited, rendered) =
                        self.render_in_places(context, root, places, (band_bounds, cull), &mut walks);
                    counts = (counts.0 + visited, counts.1 + rendered);
                } else if let Some(rects) = separate.as_deref() {
                    let transform = context.transform();
                    for rect in rects.iter() {
                        let clipped = rect.intersect_or_empty(band_bounds);
                        if clipped.is_zero_size() {
                            continue;
                        }
                        context.set_transform(transform);
                        context.push_clip(clipped.to_rect());
                        context.clear(Colors::TRANSPARENT);
                        if use_layer_clip {
                            context.push_layer(clipped.to_rect());
                        }
                        context.set_transform(Matrix::create_scale(scaling, scaling));
                        let cull = bounds.intersect_or_empty(*rect).intersect_or_empty(band_cull);
                        let (visited, rendered) = root.render(context, cull, None, true, false, false);
                        counts = (counts.0 + visited, counts.1 + rendered);
                        walks.add(cull, visited);
                        if use_layer_clip {
                            context.pop_layer();
                        }
                        context.pop_clip();
                    }
                } else {
                    let clipped = self.dirty_rects.combined_rect().intersect_or_empty(band_bounds);
                    if clipped.is_zero_size() {
                        return;
                    }
                    context.push_clip(clipped.to_rect());
                    context.clear(Colors::TRANSPARENT);
                    if use_layer_clip {
                        context.push_layer(clipped.to_rect());
                    }
                    context.set_transform(Matrix::create_scale(scaling, scaling));
                    let cull = bounds.intersect_or_empty(band_cull);
                    let (visited, rendered) =
                        root.render(context, cull, Some(self.dirty_rects.clone()), true, false, false);
                    counts = (counts.0 + visited, counts.1 + rendered);
                    walks.add(clipped, visited);
                    if use_layer_clip {
                        context.pop_layer();
                    }
                    context.pop_clip();
                }
            })
        };
        if handled {
            self.note_walks(compositor, walks);
            self.visited_visuals.set(counts.0);
            self.rendered_visuals.set(counts.1);
            if let Some(events) = self.debug_events() {
                events.set_rendered_visuals(counts.1);
            }
            return;
        }
        layer.set_frame_dirty_rows(dirty_rows);
        let mut context = layer.create_drawing_context();
        self.render_root_to_context_with_clip(compositor, &mut *context, root);
        context.dispose();
    }

    fn render_root_to_context_with_clip(
        &self,
        compositor: &ServerCompositor,
        context: &mut dyn IDrawingContextImpl,
        root: &Rc<ServerCompositionVisual>,
    ) {
        let use_layer_clip = compositor.options().use_save_layer_root_clip.unwrap_or(false);
        let scaling = self.scaling();
        let pixel_size = self.pixel_size();
        let bounds = LtrbRect::new(0.0, 0.0, pixel_size.width as f64, pixel_size.height as f64);
        let (visited, rendered) = if self.draws_rects_apart.get() && !self.dirty_rects.is_single_dirty_rect_tracker() {
            // One pass for each dirty rectangle, under a clip that is the
            // rectangle: the backend of the target makes a mask for every
            // draw under a clip of several rectangles, and one rectangle
            // that holds them all draws what lies between them again.
            self.find_walk_rects();
            let places = self.places_of_walk();
            let rects = self.separate_rects.borrow();
            let transform = context.transform();
            let mut counts = (0, 0);
            let mut walks = LastWalks::default();
            if let Some(places) = places.as_deref() {
                counts = self.render_in_places(context, root, places, (bounds, bounds), &mut walks);
            }
            for rect in rects.iter().filter(|_| places.is_none()) {
                context.set_transform(transform);
                context.push_clip(rect.to_rect());
                context.clear(Colors::TRANSPARENT);
                if use_layer_clip {
                    context.push_layer(rect.to_rect());
                }
                context.set_transform(Matrix::create_scale(scaling, scaling));
                // A walk with no tracker draws what its clip holds, as one
                // with a tracker of one rectangle does.
                let (visited, rendered) =
                    root.render(context, bounds.intersect_or_empty(*rect), None, true, false, false);
                counts = (counts.0 + visited, counts.1 + rendered);
                walks.add(*rect, visited);
                if use_layer_clip {
                    context.pop_layer();
                }
                context.pop_clip();
            }
            self.note_walks(compositor, walks);
            counts
        } else {
            self.dirty_rects.begin_draw(context);
            context.clear(Colors::TRANSPARENT);
            if use_layer_clip {
                context.push_layer(self.dirty_rects.combined_rect().to_rect());
            }
            context.set_transform(Matrix::create_scale(scaling, scaling));
            let counts = root.render(context, bounds, Some(self.dirty_rects.clone()), true, false, false);
            if use_layer_clip {
                context.pop_layer();
            }
            self.dirty_rects.end_draw(context);
            // The first frame of a window is drawn here, before its target says how it draws: it tells
            // what there is on a pixel, and nothing of what rectangles cut.
            let mut walks = LastWalks::default();
            walks.add(self.dirty_rects.combined_rect().intersect_or_empty(bounds), counts.0);
            self.keep_walks(compositor, walks, true);
            counts
        };
        self.visited_visuals.set(visited);
        self.rendered_visuals.set(rendered);
        if let Some(events) = self.debug_events() {
            events.set_rendered_visuals(rendered);
            events.set_visited_visuals(visited);
        }
    }

    pub fn request_update(&self) {
        self.update_requested.set(true);
    }

    pub fn reset_render_target(&self) {
        *self.partial_presentation_history.borrow_mut() = None;
        self.full_redraw_requested.set(true);
        if self.layer.borrow().is_none() && self.render_target.borrow().is_none() {
            return;
        }
        let current = self.compositor().map(|compositor| compositor.render_interface().ensure_current());
        self.release_render_target();
        if let Some(current) = current {
            current.dispose();
        }
    }

    /// Releases the layer and the render target of the target, in the
    /// graphics context that is current: the caller has made the context of
    /// the compositor current, without asking for a backend context (see
    /// [`ServerCompositor::release_gpu_resources`]).
    pub(crate) fn release_render_target(&self) {
        self.kept_surfaces.clear();
        if let Some(layer) = self.layer.borrow_mut().take() {
            layer.dispose();
        }
        if let Some(render_target) = self.render_target.borrow_mut().take() {
            render_target.dispose();
        }
    }

    pub fn add_visual(&self, visual: &Rc<ServerCompositionVisual>) {
        let added = self.attached_visuals.borrow_mut().insert(Rc::as_ptr(visual), visual.clone()).is_none();
        if added && self.is_enabled() {
            visual.activate();
        }
    }

    pub fn remove_visual(&self, visual: &Rc<ServerCompositionVisual>) {
        if visual.is_kept_surface_tracked() {
            self.kept_surfaces.remove_visual(visual);
        }
        let removed = self.attached_visuals.borrow_mut().remove(&Rc::as_ptr(visual)).is_some();
        if removed && self.is_enabled() {
            visual.deactivate();
        }
    }

    pub fn kept_surfaces(&self) -> &KeptSurfacePool {
        &self.kept_surfaces
    }

    pub(crate) fn invalidate_kept_surface(&self, visual: &ServerCompositionVisual) {
        self.kept_surfaces.invalidate_visual(visual);
    }

    pub(crate) fn remove_kept_surface(&self, visual: &ServerCompositionVisual) {
        self.kept_surfaces.remove_visual(visual);
    }

    pub fn request_full_redraw(&self) {
        self.redraw_requested.set(true);
        self.full_redraw_requested.set(true);
    }

    /// Attaches a demand-rooted overlay coordinator (created only by
    /// `NativeControlHost`) so targets without native hosts pay +0 B (#2499).
    pub fn set_overlay_coordinator(&self, coordinator: Option<Rc<dyn Any>>) {
        *self.overlay_coordinator.borrow_mut() = coordinator;
    }

    /// Returns the attached demand-rooted overlay coordinator, if any.
    pub fn overlay_coordinator(&self) -> Option<Rc<dyn Any>> {
        self.overlay_coordinator.borrow().clone()
    }
}

impl ServerCompositionTargetHooks for ServerCompositionTarget {
    fn deserialize_changes_extra(&self, _reader: &mut BatchStreamReader<'_>) {
        self.redraw_requested.set(true);
        self.full_redraw_requested.set(true);
    }

    fn on_fields_deserialized(&self, _changed: CompositionTargetChangedFields) {}

    fn on_is_enabled_changed(&self) {
        let (Some(compositor), Some(this)) = (self.compositor(), self.this.upgrade()) else { return };
        let visuals: Vec<_> = self.attached_visuals.borrow().values().cloned().collect();
        if self.is_enabled() {
            compositor.add_composition_target(&this);
            for visual in visuals {
                visual.activate();
            }
        } else {
            compositor.remove_composition_target(&this);
            for visual in visuals {
                visual.deactivate();
            }
        }
    }

    fn on_debug_overlays_changed(&self) {
        self.full_redraw_requested.set(true);
        *self.partial_presentation_history.borrow_mut() = None;
        self.overlays.on_changed(self.debug_overlays());
    }

    fn on_last_layout_pass_timing_changed(&self) {
        self.overlays.on_last_layout_pass_timing_changed(self, self.last_layout_pass_timing());
    }
}

/// The frame capture of a target (`frame_capture.rs`, #2257), on the thread that renders.
#[cfg(any(test, feature = "frame-capture"))]
impl ServerCompositionTarget {
    /// The frame the target drew last, as a bitmap that can leave the thread that renders: the
    /// pixels of its layer, read back from the device that drew them, or, for a target without a
    /// layer, its tree drawn again by the same backend into an offscreen target (only on the device
    /// of a backend that has one). Run after the targets rendered, so the frame is that of the batch
    /// that carried the request.
    pub(crate) fn capture_frame(
        &self,
        compositor: &ServerCompositor,
    ) -> Result<Arc<crate::platform::SharedBitmapImpl>, crate::FrameCaptureError> {
        use crate::FrameCaptureError;

        if self.is_disposed() {
            return Err(FrameCaptureError::not_ready("the target is disposed"));
        }
        if !self.is_enabled() {
            return Err(FrameCaptureError::not_ready("the target is not enabled (a hidden or minimized window)"));
        }
        let Some(root) = self.root() else {
            return Err(FrameCaptureError::not_ready("the target has no tree"));
        };
        let pixel_size = self.pixel_size();
        if pixel_size.width <= 0 || pixel_size.height <= 0 {
            return Err(FrameCaptureError::not_ready("the target has no area"));
        }
        // A target that waits for its surface, or that has not created its render target yet, has
        // not drawn the batch of the request.
        if self.render_target.borrow().is_none() || self.is_waiting_for_ready_render_target() {
            return Err(FrameCaptureError::not_ready("the target has not drawn a frame"));
        }

        let render_interface = compositor.render_interface();
        let current = render_interface.ensure_current();
        let result = match self.layer.borrow().clone() {
            Some(layer) if self.layer_size.get() == pixel_size && !layer.is_corrupted() => Ok(shared_snapshot(&*layer)),
            Some(_) => Err(FrameCaptureError::not_ready("the target has not drawn its new size")),
            None => self.capture_frame_offscreen(compositor, &root, pixel_size),
        };
        current.dispose();
        result
    }

    /// Compares the frame the target drew last against `reference` (#2368): tries GPU comparison
    /// directly on the layer when `want_diff_image` is false so matching frames avoid a full-frame
    /// GPU readback, and falls back to exact in-memory framebuffer comparison without PNG encoding.
    pub(crate) fn compare_frame(
        &self,
        compositor: &ServerCompositor,
        reference: &Arc<crate::platform::SharedBitmapImpl>,
        tolerance: u8,
        want_diff_image: bool,
    ) -> Result<crate::FrameComparison, crate::FrameCaptureError> {
        use crate::{compare_framebuffers, FrameCaptureError, FrameComparison};

        if self.is_disposed() {
            return Err(FrameCaptureError::not_ready("the target is disposed"));
        }
        if !self.is_enabled() {
            return Err(FrameCaptureError::not_ready("the target is not enabled (a hidden or minimized window)"));
        }
        let Some(root) = self.root() else {
            return Err(FrameCaptureError::not_ready("the target has no tree"));
        };
        let pixel_size = self.pixel_size();
        if pixel_size.width <= 0 || pixel_size.height <= 0 {
            return Err(FrameCaptureError::not_ready("the target has no area"));
        }
        let ref_size = reference.pixel_size();
        if pixel_size != ref_size {
            return Err(FrameCaptureError::invalid_argument("the frame and reference images differ in size"));
        }
        if self.render_target.borrow().is_none() || self.is_waiting_for_ready_render_target() {
            return Err(FrameCaptureError::not_ready("the target has not drawn a frame"));
        }

        let render_interface = compositor.render_interface();
        let current = render_interface.ensure_current();
        let frame_or_match = match self.layer.borrow().clone() {
            Some(layer) if self.layer_size.get() == pixel_size && !layer.is_corrupted() => {
                if !want_diff_image && layer.compare_frame_matches_on_gpu(&**reference, tolerance) == Some(true) {
                    let total_pixels = (pixel_size.width.max(0) as u64).saturating_mul(pixel_size.height.max(0) as u64);
                    Ok(Ok(FrameComparison {
                        differing_pixels: 0,
                        total_pixels,
                        diff_bounds: crate::PixelRect::new(0, 0, 0, 0),
                        diff_image: None,
                    }))
                } else {
                    Ok(Err(shared_snapshot(&*layer)))
                }
            }
            Some(_) => Err(FrameCaptureError::not_ready("the target has not drawn its new size")),
            None => self.capture_frame_offscreen(compositor, &root, pixel_size).map(Err),
        };
        current.dispose();

        let frame = match frame_or_match? {
            Ok(matched) => return Ok(matched),
            Err(frame) => frame,
        };
        let Some(actual_readable) = frame.as_readable_bitmap() else {
            return Err(FrameCaptureError::not_supported("the captured frame pixels cannot be locked for reading"));
        };
        let Some(ref_readable) = reference.as_readable_bitmap() else {
            return Err(FrameCaptureError::not_supported("the reference bitmap pixels cannot be locked for reading"));
        };
        let actual_lock = actual_readable.lock();
        let ref_lock = ref_readable.lock();
        compare_framebuffers(&*actual_lock, &*ref_lock, tolerance, want_diff_image)
    }

    /// The frame of a target without a layer: its tree drawn by the same backend into an offscreen
    /// target. A backend with a graphics device does it only on that device: an offscreen target
    /// that is not bound to the device would be another renderer.
    fn capture_frame_offscreen(
        &self,
        compositor: &ServerCompositor,
        root: &Rc<ServerCompositionVisual>,
        pixel_size: PixelSize,
    ) -> Result<Arc<crate::platform::SharedBitmapImpl>, crate::FrameCaptureError> {
        use crate::FrameCaptureError;

        let render_interface = compositor.render_interface();
        let has_device = render_interface.gpu_context().is_some();
        let scaling = self.scaling();
        let target = render_interface.value().create_offscreen_render_target(
            pixel_size,
            crate::Vector::new(scaling, scaling),
            true,
        );
        if !offscreen_capture_allowed(has_device, &*target) {
            target.dispose();
            return Err(FrameCaptureError::not_supported(
                "the render backend draws this window on a graphics device and cannot read its frame back",
            ));
        }
        {
            let mut context = target.create_drawing_context();
            context.clear(Colors::TRANSPARENT);
            context.set_transform(Matrix::create_scale(scaling, scaling));
            let bounds = LtrbRect::new(0.0, 0.0, pixel_size.width as f64, pixel_size.height as f64);
            let _ = root.render(&mut *context, bounds, None, true, false, false);
            context.dispose();
        }
        let frame = shared_snapshot(&*target);
        target.dispose();
        Ok(frame)
    }
}

/// The pixels of a layer as a bitmap that can leave the thread that renders: a copy read back
/// from the device for a layer bound to one.
#[cfg(any(test, feature = "frame-capture"))]
fn shared_snapshot(layer: &dyn IDrawingContextLayerImpl) -> Arc<crate::platform::SharedBitmapImpl> {
    match layer.as_layer_with_render_context_affinity() {
        Some(affined) if affined.has_render_context_affinity() => affined.create_non_affined_snapshot(),
        _ => layer.create_shared_snapshot(),
    }
}

/// Whether the frame of a target without a layer may be drawn into the offscreen target `target`
/// of its backend: always without a graphics device (the window itself is drawn by the backend
/// in memory), and with one only when the offscreen target is bound to it.
#[cfg(any(test, feature = "frame-capture"))]
pub fn offscreen_capture_allowed(has_device: bool, target: &dyn IDrawingContextLayerImpl) -> bool {
    !has_device
        || target.as_layer_with_render_context_affinity().is_some_and(|affined| affined.has_render_context_affinity())
}

impl_animated_server_object!(ServerCompositionTarget, object);

impl IServerObject for ServerCompositionTarget {
    fn deserialize_changes_core(&self, reader: &mut BatchStreamReader<'_>, committed_at: Duration) {
        self.props.deserialize_changes_core(self, reader, committed_at);
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        if let Some(summary) = self.frame_times_summary() {
            eprintln!("{summary}");
        }
        self.kept_surfaces.clear();
        *self.spatial_hit_tester.borrow_mut() = None;
        self.reset_render_target();
        if let (Some(compositor), Some(this)) = (self.compositor(), self.this.upgrade()) {
            compositor.remove_composition_target(&this);
        }
        // The garbage collector reclaims the target and its tree upstream;
        // here the references that form cycles are dropped.
        self.attached_visuals.borrow_mut().clear();
        ServerCompositionTargetProps::id_of_root_property().set_field(self, None);
    }

    fn get_props(&self, type_id: TypeId) -> Option<&dyn Any> {
        self.props.find_props(type_id)
    }

    fn as_animated(self: Rc<Self>) -> Option<Rc<dyn IAnimatedServerObject>> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn into_any_rc(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}

/// The transform that draws a scene of `scene_size` pixels into the framebuffer of a target
/// that needs `rotation` (clockwise): the framebuffer of a quarter turn is `scene_size`
/// transposed.
pub(crate) fn output_transform(rotation: SurfaceOrientation, scene_size: PixelSize) -> Matrix {
    let (width, height) = (scene_size.width as f64, scene_size.height as f64);
    match rotation {
        SurfaceOrientation::Rotation0 => Matrix::IDENTITY,
        SurfaceOrientation::Rotation90 => Matrix::new(0.0, 1.0, -1.0, 0.0, height, 0.0),
        SurfaceOrientation::Rotation180 => Matrix::new(-1.0, 0.0, 0.0, -1.0, width, height),
        SurfaceOrientation::Rotation270 => Matrix::new(0.0, -1.0, 1.0, 0.0, 0.0, width),
    }
}

#[cfg(test)]
mod output_transform_tests {
    use super::output_transform;
    use crate::platform::SurfaceOrientation;
    use crate::{Matrix, PixelSize, Point};

    /// The corners of a 200 x 100 scene in the framebuffer of each quarter turn (clockwise): the
    /// scene fills the framebuffer, which is 100 x 200 for a quarter turn.
    #[test]
    fn each_quarter_turn_maps_the_scene_onto_the_framebuffer() {
        let size = PixelSize::new(200, 100);
        let corners = |rotation| {
            let transform = output_transform(rotation, size);
            [Point::new(0.0, 0.0), Point::new(200.0, 0.0), Point::new(200.0, 100.0), Point::new(0.0, 100.0)]
                .map(|corner| transform.transform(corner))
        };
        assert_eq!(output_transform(SurfaceOrientation::Rotation0, size), Matrix::IDENTITY);
        assert_eq!(
            corners(SurfaceOrientation::Rotation90),
            [Point::new(100.0, 0.0), Point::new(100.0, 200.0), Point::new(0.0, 200.0), Point::new(0.0, 0.0)]
        );
        assert_eq!(
            corners(SurfaceOrientation::Rotation180),
            [Point::new(200.0, 100.0), Point::new(0.0, 100.0), Point::new(0.0, 0.0), Point::new(200.0, 0.0)]
        );
        assert_eq!(
            corners(SurfaceOrientation::Rotation270),
            [Point::new(0.0, 200.0), Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(100.0, 200.0)]
        );
    }
}

#[cfg(test)]
mod walk_cost_tests {
    use super::{Drawn, LastWalks};

    fn next(frame: LastWalks, before: LastWalks) -> LastWalks {
        LastWalks { cuts: frame.cuts_after(before.cuts, true), dense: frame.dense_after(before.dense), ..frame }
    }

    /// A frame that is drawn as one rectangle says nothing of what rectangles cut. If it counted as one that cuts nothing, the next frame would
    /// be drawn in rectangles that are not worth it, the one after that whole, and so on.
    #[test]
    fn what_rectangles_cut_is_known_after_frames_that_are_one() {
        let cut = LastWalks {
            walks: 1,
            rects: 40,
            pixels: 400_000.0,
            in_places: true,
            drawn: Drawn { drawings: 400, layers: 0, cuts: 1200 },
            ..LastWalks::default()
        };
        let whole = LastWalks {
            walks: 1,
            rects: 1,
            pixels: 500_000.0,
            drawn: Drawn { drawings: 500, layers: 0, cuts: 0 },
            ..LastWalks::default()
        };
        // Two for the clip and the clear, and thirty that are cut, of a thousand pixels each.
        let after_cut = next(cut, LastWalks::default());
        assert_eq!(30.0, after_cut.cuts);
        let (most, clean) = after_cut.limits();
        assert_eq!(512, most);
        assert!((29_000.0..32_000.0).contains(&clean), "{clean}");

        let after_whole = next(whole, after_cut);
        assert!(after_whole.limits().1 > 0.95 * clean, "{after_whole:?}");
        // It is tried again some time later, as the scene may be another one by then.
        let later = (0..200).fold(after_whole, |before, _| next(whole, before));
        assert!(later.limits().1 < 0.2 * clean, "{later:?}");
    }

    /// What changes is not what is between the changes: next to a clock, one drawing on many pixels, the pixels of a full window are not cheap,
    /// and a frame that drew them is remembered by those that do not.
    #[test]
    fn what_is_between_two_changes_is_known_for_a_while() {
        let drawn = |drawings: u32, pixels: f64, before: LastWalks| {
            next(LastWalks { walks: 1, rects: 1, pixels, drawn: Drawn { drawings, ..Drawn::default() }, ..LastWalks::default() }, before)
        };
        let clean = |walks: LastWalks| walks.limits().1;
        let row = drawn(160, 8_192.0, LastWalks::default());
        let clock = drawn(16, 5_888.0, row);
        assert!((100.0..130.0).contains(&clean(row)) && clean(clock) < 1.02 * clean(row), "{row:?} {clock:?}");
        assert!(clean(drawn(16, 5_888.0, LastWalks::default())) > 800.0);
        // Not for ever: what was dense once is tried again.
        let later = (0..160).fold(clock, |before, _| drawn(16, 5_888.0, before));
        assert!(clean(later) > 800.0, "{later:?}");
        // A caret is a few drawings on next to no pixels, and says nothing of the window.
        assert!(clean(drawn(4, 160.0, LastWalks::default())) > 500.0);
    }

    /// Where next to nothing is drawn, the pixels that are filled count: small changes in two corners are not the window between them.
    #[test]
    fn an_empty_window_is_not_filled_for_two_small_changes() {
        let frame = LastWalks {
            walks: 1,
            rects: 1,
            pixels: 4_000_000.0,
            drawn: Drawn { drawings: 1, layers: 0, cuts: 0 },
            ..LastWalks::default()
        };
        let (_, clean) = next(frame, LastWalks::default()).limits();
        assert!((16_384.0..65_536.0).contains(&clean), "{clean}");
    }
}
