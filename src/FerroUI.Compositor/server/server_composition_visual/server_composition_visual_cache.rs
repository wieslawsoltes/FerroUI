use super::ServerCompositionVisual;
use crate::media::{Colors, RenderOptions, TextOptions};
use crate::platform::{IDrawingContextImpl, IDrawingContextLayerImpl, IPlatformRenderInterfaceContext, LtrbRect};
use crate::server::{
    IDirtyRectCollector, IDirtyRectTracker, ServerCompositionBitmapCache, SingleDirtyRectTracker,
};
use crate::server::shown_from_behind;
use crate::{Matrix, PixelSize, Rect, Vector};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The bitmap cache of a visual: an offscreen layer the subtree of the
/// visual is rendered into, redrawn only where it changed.
///
/// The cache is its own dirty rect collector (`DirtyRectCollector`
/// upstream).
pub struct ServerCompositionVisualCache {
    cache_mode: Rc<ServerCompositionBitmapCache>,
    target_visual: Weak<ServerCompositionVisual>,
    needs_full_re_render: Cell<bool>,
    layer: RefCell<Option<Rc<dyn IDrawingContextLayerImpl>>>,
    layer_created_with_context: RefCell<Option<Rc<dyn IPlatformRenderInterfaceContext>>>,
    layer_has_text_antialiasing: Cell<bool>,
    desired_layer_size: Cell<PixelSize>,
    scale_x: Cell<f64>,
    scale_y: Cell<f64>,
    draw_at_offset: Cell<Vector>,
    need_to_finalize_frame: Cell<bool>,
    dirty_rect_tracker: Rc<SingleDirtyRectTracker>,
}

impl ServerCompositionVisualCache {
    pub fn new(
        visual: Weak<ServerCompositionVisual>,
        cache_mode: Rc<ServerCompositionBitmapCache>,
    ) -> Rc<ServerCompositionVisualCache> {
        let cache = Rc::new(ServerCompositionVisualCache {
            cache_mode,
            target_visual: visual,
            needs_full_re_render: Cell::new(false),
            layer: RefCell::new(None),
            layer_created_with_context: RefCell::new(None),
            layer_has_text_antialiasing: Cell::new(false),
            desired_layer_size: Cell::new(PixelSize::default()),
            scale_x: Cell::new(0.0),
            scale_y: Cell::new(0.0),
            draw_at_offset: Cell::new(Vector::default()),
            need_to_finalize_frame: Cell::new(true),
            dirty_rect_tracker: Rc::new(SingleDirtyRectTracker::new()),
        });
        cache.mark_for_full_re_render();
        cache
    }

    pub fn is_dirty(&self) -> bool {
        !self.dirty_rect_tracker.is_empty()
    }

    pub fn target_visual(&self) -> Option<Rc<ServerCompositionVisual>> {
        self.target_visual.upgrade()
    }

    fn render_at_scale(&self) -> f64 {
        self.cache_mode.render_at_scale()
    }

    fn snaps_to_device_pixels(&self) -> bool {
        self.cache_mode.snaps_to_device_pixels()
    }

    fn enable_clear_type(&self) -> bool {
        self.cache_mode.enable_clear_type()
    }

    pub fn free_resources(&self) {
        if let Some(layer) = self.layer.borrow_mut().take() {
            layer.dispose();
        }
        *self.layer_created_with_context.borrow_mut() = None;
        self.mark_for_full_re_render();
    }

    pub fn invalidate_properties(&self) {
        self.mark_for_full_re_render();
    }

    fn reset_dirty_rects(&self) {
        self.need_to_finalize_frame.set(true);
        self.dirty_rect_tracker.initialize(LtrbRect::INFINITE);
    }

    fn mark_for_full_re_render(&self) {
        self.needs_full_re_render.set(true);
        self.reset_dirty_rects();
    }

    fn is_close_real(a: f64, b: f64) -> bool {
        // Underlying rendering platform is using floats anyway, so we use float epsilon here
        ((a - b) / (if b == 0.0 { 1.0 } else { b })).abs() < 10.0 * f32::EPSILON as f64
    }

    fn update_realization_dimensions(&self) -> bool {
        let Some(target_visual) = self.target_visual() else { return false };
        let (Some(root), Some(visual_bounds), Some(compositor)) =
            (target_visual.root(), target_visual.sub_tree_bounds(), target_visual.compositor())
        else {
            return false;
        };

        // Since the cache relies only on local space bounds, the DPI isn't taken into account (as it's the root
        // transform of the visual tree).  Scale for DPI if needed here.
        let scale = root.scaling() * self.render_at_scale();

        // Caches are not clipped to the window bounds, they use local space bounds,
        // so (especially in combination with RenderScale) a very large intermediate
        // surface could be requested.  Instead of failing in this case, we clamp the
        // surface to the max texture size, which can cause some pixelation but will
        // allow the app to render in hardware and still benefit from a cache.
        let max_size = compositor
            .render_interface()
            .value()
            .max_offscreen_render_target_pixel_size()
            .unwrap_or(PixelSize::new(16384, 16384));

        // We round our bounds up to integral values for consistency here, since we need to do so when creating the surface anyway.
        // This also ensures that our content will always be drawn in its entirety in the texture.
        let f_width = visual_bounds.width() * scale;
        let mut u_width = f_width as i32;
        // If our width was non-integer, round up.
        if !Self::is_close_real(f_width, u_width as f64) {
            u_width += 1;
        }

        let f_height = visual_bounds.height() * scale;
        let mut u_height = f_height as i32;
        // If our height was non-integer, round up.
        if !Self::is_close_real(f_height, u_height as f64) {
            u_height += 1;
        }

        self.scale_x.set(scale);
        self.scale_y.set(scale);
        if u_width > max_size.width {
            self.scale_x.set(self.scale_x.get() * max_size.width as f64 / u_width as f64);
            u_width = max_size.width;
        }

        if u_height > max_size.height {
            self.scale_y.set(self.scale_y.get() * max_size.height as f64 / u_height as f64);
            u_height = max_size.height;
        }

        self.draw_at_offset.set(Vector::new(-visual_bounds.left, -visual_bounds.top));
        self.desired_layer_size.set(PixelSize::new(u_width, u_height));
        true
    }

    /// Draws the cached subtree onto `outer_canvas`, re-rendering the dirty
    /// part of the cache first. Returns the numbers of visited and rendered
    /// visuals.
    pub fn draw(self: &Rc<Self>, outer_canvas: &mut dyn IDrawingContextImpl) -> (i32, i32) {
        let Some(target_visual) = self.target_visual() else { return (0, 0) };
        let Some(sub_tree_bounds) = target_visual.sub_tree_bounds() else { return (0, 0) };
        let Some(compositor) = target_visual.compositor() else { return (0, 0) };

        self.update_realization_dimensions();

        let render_context = compositor.render_interface().value();

        // Re-create layer if needed
        let recreate = {
            let layer = self.layer.borrow();
            match layer.as_ref() {
                None => true,
                Some(layer) => {
                    self.layer_has_text_antialiasing.get() != self.enable_clear_type()
                        || layer.pixel_size() != self.desired_layer_size.get()
                        || !self
                            .layer_created_with_context
                            .borrow()
                            .as_ref()
                            .is_some_and(|context| Rc::ptr_eq(context, &render_context))
                }
            }
        };
        if recreate {
            if let Some(layer) = self.layer.borrow_mut().take() {
                layer.dispose();
            }
            *self.layer_created_with_context.borrow_mut() = None;

            let desired = self.desired_layer_size.get();
            if desired.width < 1 || desired.height < 1 {
                self.reset_dirty_rects();
                return (0, 0);
            }

            *self.layer.borrow_mut() = Some(render_context.create_offscreen_render_target(
                desired,
                Vector::new(self.scale_x.get(), self.scale_y.get()),
                self.enable_clear_type(),
            ));
            self.layer_has_text_antialiasing.set(self.enable_clear_type());
            *self.layer_created_with_context.borrow_mut() = Some(render_context);
            self.needs_full_re_render.set(true);
        }
        let Some(layer) = self.layer.borrow().clone() else { return (0, 0) };
        let layer_size = layer.pixel_size();

        let full_frame_rect = LtrbRect::new(0.0, 0.0, layer_size.width as f64, layer_size.height as f64);

        // Extend the dirty rect area if needed
        if self.needs_full_re_render.get() {
            self.reset_dirty_rects();
            self.add_rect(LtrbRect::INFINITE);
        }

        // Compute the final dirty rect set that accounts for antialiasing effects
        if self.need_to_finalize_frame.get() {
            self.dirty_rect_tracker.finalize_frame(full_frame_rect);
            self.need_to_finalize_frame.set(false);
        }

        let visual_local_bounds = sub_tree_bounds.to_rect();
        let mut rv = (0, 0);
        // Render to layer if needed
        if !self.dirty_rect_tracker.is_empty() {
            let mut ctx = layer.create_drawing_context();
            let clipped = !self.needs_full_re_render.get();
            if clipped {
                self.dirty_rect_tracker.begin_draw(&mut *ctx);
            }
            ctx.clear(Colors::TRANSPARENT);
            let offset = self.draw_at_offset.get();
            ctx.set_transform(
                Matrix::create_translation(offset.x, offset.y)
                    * Matrix::create_scale(self.scale_x.get(), self.scale_y.get()),
            );
            let tracker: Rc<dyn IDirtyRectTracker> = self.dirty_rect_tracker.clone();
            rv = target_visual.render(
                &mut *ctx,
                self.dirty_rect_tracker.combined_rect(),
                Some(tracker),
                true,
                false,
                true,
            );
            if clipped {
                self.dirty_rect_tracker.end_draw(&mut *ctx);
            }
            ctx.dispose();
        }

        self.needs_full_re_render.set(false);

        let original_transform = outer_canvas.transform();
        if self.snaps_to_device_pixels() {
            let world_bounds = visual_local_bounds.transform_to_aabb(original_transform);
            let snap_offset_x = world_bounds.x - world_bounds.x.floor();
            let snap_offset_y = world_bounds.y - world_bounds.y.floor();
            outer_canvas.set_transform(original_transform * Matrix::create_translation(-snap_offset_x, -snap_offset_y));
        }

        //TODO: Maybe adjust for that extra pixel added due to rounding?
        outer_canvas.draw_bitmap(
            &*layer,
            1.0,
            Rect::new(0.0, 0.0, layer_size.width as f64, layer_size.height as f64),
            visual_local_bounds,
        );
        if self.snaps_to_device_pixels() {
            outer_canvas.set_transform(original_transform);
        }

        // Set empty dirty rects for next frame
        self.reset_dirty_rects();
        rv
    }
}

impl Drop for ServerCompositionVisualCache {
    fn drop(&mut self) {
        if let Some(layer) = self.layer.get_mut().take() {
            layer.dispose();
        }
        *self.layer_created_with_context.get_mut() = None;
    }
}

impl IDirtyRectCollector for ServerCompositionVisualCache {
    fn add_rect(&self, rect: LtrbRect) {
        self.need_to_finalize_frame.set(true);
        // scale according to our render transform, since those values come in local space of the visual
        let offset = self.draw_at_offset.get();
        let (scale_x, scale_y) = (self.scale_x.get(), self.scale_y.get());
        self.dirty_rect_tracker.add_rect(LtrbRect::new(
            (rect.left + offset.x) * scale_x,
            (rect.top + offset.y) * scale_y,
            (rect.right + offset.x) * scale_x,
            (rect.bottom + offset.y) * scale_y,
        ));
    }
}

/// Frames that replay a subtree unchanged before it earns a kept GPU surface (#821). A frame that draws little of it, as one
/// that moved its pixels, is not among them and does not begin the count again.
pub const KEPT_SETTLED_FRAMES: u32 = 8;
/// Minimum replayed drawings inside a subtree before an offscreen GPU surface pays off (#821).
pub(crate) const KEPT_MIN_SUBTREE_DRAWS: u32 = 32;
/// Minimum logical area (in logical px^2) of a visual eligible for an automatic kept surface.
pub(crate) const KEPT_MIN_LOGICAL_AREA: f64 = 1024.0;
/// Maximum width or height (in physical pixels) of a single automatic kept surface.
pub(crate) const KEPT_MAX_SURFACE_DIM: i32 = 2048;
/// Maximum GPU byte footprint (4 bytes/pixel) of a single automatic kept surface (4 MiB).
pub(crate) const KEPT_MAX_SINGLE_SURFACE_BYTES: usize = 4 * 1024 * 1024;
/// Total GPU VRAM budget across all automatic kept surfaces on a target (16 MiB).
pub(crate) const KEPT_MAX_TOTAL_VRAM_BYTES: usize = 16 * 1024 * 1024;
/// Frames without a draw after which a kept GPU surface is evicted and disposed.
pub const KEPT_IDLE_EVICT_FRAMES: u64 = 120;
/// Maximum number of candidate visuals tracked simultaneously by a target.
pub(crate) const KEPT_MAX_TRACKED_CANDIDATES: usize = 128;

/// What a subtree has to be for a kept surface.
#[derive(Clone, Copy)]
struct Worth {
    frames: u32,
    draws: u32,
    area: f64,
}

const WORTH: Worth = Worth { frames: KEPT_SETTLED_FRAMES, draws: KEPT_MIN_SUBTREE_DRAWS, area: KEPT_MIN_LOGICAL_AREA };

#[cfg(any(test, feature = "testing"))]
crate::ferro_thread_local! {
    static WORTH_OF_TEST: Cell<Worth> = const { Cell::new(WORTH) };
}

/// Has the visuals of this thread kept as soon as they are drawn unchanged a second time, worth it or not.
#[cfg(any(test, feature = "testing"))]
pub fn keep_all_visuals(all: bool) {
    WORTH_OF_TEST.with(|worth| worth.set(if all { Worth { frames: 1, draws: 1, area: 1.0 } } else { WORTH }));
}

fn worth() -> Worth {
    #[cfg(any(test, feature = "testing"))]
    return WORTH_OF_TEST.with(Cell::get);
    #[cfg(not(any(test, feature = "testing")))]
    WORTH
}

struct KeptSurfaceEntry {
    key: *const ServerCompositionVisual,
    visual: Weak<ServerCompositionVisual>,
    layer: Option<Rc<dyn IDrawingContextLayerImpl>>,
    layer_context: Option<Rc<dyn IPlatformRenderInterfaceContext>>,
    bounds: LtrbRect,
    scale: f64,
    render_options: RenderOptions,
    text_options: TextOptions,
    vram_bytes: usize,
    streak: u32,
    last_frame_draws: u32,
    cur_frame_draws: u32,
    last_seen_frame: u64,
    last_used_frame: u64,
}

impl KeptSurfaceEntry {
    fn drop_layer(&mut self) -> usize {
        if let Some(layer) = self.layer.take() {
            layer.dispose();
        }
        self.layer_context = None;
        std::mem::take(&mut self.vram_bytes)
    }
}

/// A visual that cannot be kept whole ([`KeptSurfacePool::divide`]).
struct DividedVisual {
    key: *const ServerCompositionVisual,
    visual: Weak<ServerCompositionVisual>,
    last_seen_frame: u64,
}

struct KeptSurfaceState {
    frame_id: u64,
    vram_bytes: usize,
    peak_vram_bytes: usize,
    promotions: u64,
    hits: u64,
    invalidations: u64,
    evictions: u64,
    entries: Vec<KeptSurfaceEntry>,
    divided: Vec<DividedVisual>,
}

impl KeptSurfaceState {
    fn find_mut(&mut self, key: *const ServerCompositionVisual) -> Option<&mut KeptSurfaceEntry> {
        self.entries.iter_mut().find(|e| e.key == key)
    }
}

/// Per-target pool of automatic kept GPU surfaces for expensive visual subtrees whose own content
/// stays unchanged across frames while being repeatedly replayed (e.g., sliding cards, scrolling
/// rows, or content under a moving overlay; #821).
pub struct KeptSurfacePool {
    enabled: bool,
    print_stats: bool,
    state: RefCell<KeptSurfaceState>,
}

impl KeptSurfacePool {
    pub fn new() -> Self {
        let env = std::env::var("FERROUI_KEPT_SURFACE").ok().map(|v| v.trim().to_ascii_lowercase());
        let disabled = env.as_deref().is_some_and(|v| matches!(v, "0" | "off" | "false"));
        let print_stats = env.as_deref().is_some_and(|v| v == "stats");
        let mut pool = Self::with_enabled(!disabled);
        pool.print_stats = print_stats;
        pool
    }

    pub(crate) fn with_enabled(enabled: bool) -> Self {
        Self {
            enabled,
            print_stats: false,
            state: RefCell::new(KeptSurfaceState {
                frame_id: 0,
                vram_bytes: 0,
                peak_vram_bytes: 0,
                promotions: 0,
                hits: 0,
                invalidations: 0,
                evictions: 0,
                entries: Vec::new(),
                divided: Vec::new(),
            }),
        }
    }

    #[inline]
    pub(crate) fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Advances the frame counter once per drawn frame and evicts idle or dropped visuals.
    #[inline(never)]
    pub(crate) fn begin_frame(&self) {
        if !self.enabled {
            return;
        }
        let mut state = self.state.borrow_mut();
        state.frame_id = state.frame_id.wrapping_add(1).max(1);
        let frame_id = state.frame_id;
        let mut freed = 0usize;
        state.entries.retain_mut(|entry| {
            let Some(visual) = entry.visual.upgrade() else {
                freed += entry.drop_layer();
                return false;
            };
            if frame_id.saturating_sub(entry.last_used_frame) > KEPT_IDLE_EVICT_FRAMES {
                freed += entry.drop_layer();
                visual.clear_kept_surface_flags();
                return false;
            }
            true
        });
        state.vram_bytes = state.vram_bytes.saturating_sub(freed);
        state.divided.retain(|divided| {
            let Some(visual) = divided.visual.upgrade() else { return false };
            let stays = frame_id.saturating_sub(divided.last_seen_frame) <= KEPT_IDLE_EVICT_FRAMES;
            if !stays {
                visual.set_kept_surface_divided(false);
            }
            stays
        });
    }

    /// `visual` cannot be kept whole: something below it is drawn from a kept surface of its own, or has to be drawn anew
    /// in each frame. Only the topmost unchanged visual is considered for a surface, and this one would stand in the way
    /// of all others below it. So it is passed over, until nothing of this kind was drawn below it for
    /// [`KEPT_IDLE_EVICT_FRAMES`] frames.
    #[inline(never)]
    pub(crate) fn divide(&self, visual: &Rc<ServerCompositionVisual>) {
        let key = Rc::as_ptr(visual);
        let mut state = self.state.borrow_mut();
        let last_seen_frame = state.frame_id;
        if visual.is_kept_surface_divided() {
            if let Some(divided) = state.divided.iter_mut().find(|divided| divided.key == key) {
                divided.last_seen_frame = last_seen_frame;
                return;
            }
        }
        if state.divided.len() < KEPT_MAX_TRACKED_CANDIDATES {
            visual.set_kept_surface_divided(true);
            state.divided.push(DividedVisual { key, visual: visual.weak(), last_seen_frame });
        }
    }

    /// Clears per-frame dirty flags on tracked visuals once all bands/passes of a frame finish.
    #[inline(never)]
    pub(crate) fn end_frame(&self) {
        if !self.enabled {
            return;
        }
        let state = self.state.borrow();
        for entry in &state.entries {
            if let Some(visual) = entry.visual.upgrade() {
                visual.clear_kept_surface_dirty();
            }
        }
    }

    /// Invalidates a visual's kept surface without removing its tracking slot (drops any old GPU
    /// layer immediately so in-flight pipelined reads retain their own immutable image snapshot).
    #[inline(never)]
    pub(crate) fn invalidate_visual(&self, visual: &ServerCompositionVisual) {
        let key = visual as *const ServerCompositionVisual;
        let mut state = self.state.borrow_mut();
        let freed = if let Some(entry) = state.find_mut(key) {
            entry.streak = 0;
            entry.cur_frame_draws = 0;
            entry.last_frame_draws = 0;
            let bytes = entry.drop_layer();
            if bytes > 0 {
                state.invalidations = state.invalidations.saturating_add(1);
            }
            bytes
        } else {
            0
        };
        state.vram_bytes = state.vram_bytes.saturating_sub(freed);
    }

    /// Removes a detached or disposed visual from the pool and disposes its GPU layer.
    #[inline(never)]
    pub(crate) fn remove_visual(&self, visual: &ServerCompositionVisual) {
        visual.clear_kept_surface_flags();
        let key = visual as *const ServerCompositionVisual;
        let mut state = self.state.borrow_mut();
        if let Some(idx) = state.entries.iter().position(|e| e.key == key) {
            let mut entry = state.entries.swap_remove(idx);
            let freed = entry.drop_layer();
            state.vram_bytes = state.vram_bytes.saturating_sub(freed);
        }
    }

    /// Disposes all kept GPU layers (device reset, target disposal, or memory trim).
    #[inline(never)]
    pub(crate) fn clear(&self) {
        let mut state = self.state.borrow_mut();
        if self.print_stats && (state.promotions > 0 || state.hits > 0 || !state.entries.is_empty()) {
            eprintln!(
                "KEPT_SURFACE_STATS frames={} tracked={} promotions={} hits={} invalidations={} evictions={} peak_vram_kb={}",
                state.frame_id,
                state.entries.len(),
                state.promotions,
                state.hits,
                state.invalidations,
                state.evictions,
                state.peak_vram_bytes / 1024,
            );
        }
        for mut entry in state.entries.drain(..) {
            entry.drop_layer();
            if let Some(visual) = entry.visual.upgrade() {
                visual.clear_kept_surface_flags();
            }
        }
        state.vram_bytes = 0;
        for divided in state.divided.drain(..) {
            if let Some(visual) = divided.visual.upgrade() {
                visual.set_kept_surface_divided(false);
            }
        }
    }

    /// Whether `visual` itself satisfies the static preconditions for an automatic kept surface.
    pub(crate) fn visual_eligible(visual: &ServerCompositionVisual, scale: f64, max_size: PixelSize) -> bool {
        if visual.cache().is_some()
            || visual.effect().is_some()
            || visual.opacity_mask_brush().is_some()
            || visual.backdrop_effect().is_some()
            || visual.adorned_visual().is_some()
            || visual.content.has_update_pass_content_bounds()
        {
            return false;
        }
        let Some(bounds) = visual.sub_tree_bounds.get() else {
            return false;
        };
        Self::surface_dimensions(bounds, scale, max_size).is_some()
    }

    /// Whether `world_transform` is a pure 1:1 device-pixel translation at `scale` (no rotation,
    /// skew, perspective, or non-DPI scaling that would resample or blur a kept surface).
    #[inline]
    pub(crate) fn transform_eligible(m: Matrix, scale: f64) -> bool {
        m.m12 == 0.0
            && m.m21 == 0.0
            && !m.contains_perspective()
            && (m.m11 - scale).abs() <= 1e-4
            && (m.m22 - scale).abs() <= 1e-4
    }

    /// Computes integer device-pixel origin, physical pixel size, and RGBA8 byte footprint if
    /// `bounds` fit the kept-surface caps. Snapping the surface origin to `floor(bounds * scale)`
    /// preserves the exact subpixel phase of fractional local bounds without resampling blur.
    pub(crate) fn surface_dimensions(
        bounds: LtrbRect,
        scale: f64,
        max_size: PixelSize,
    ) -> Option<(f64, f64, PixelSize, usize)> {
        let w = bounds.width();
        let h = bounds.height();
        if !(w.is_finite() && h.is_finite() && scale.is_finite() && w > 0.0 && h > 0.0 && scale > 0.0) {
            return None;
        }
        if w * h < worth().area {
            return None;
        }
        let ox = (bounds.left * scale).floor();
        let oy = (bounds.top * scale).floor();
        let ex = (bounds.right * scale).ceil();
        let ey = (bounds.bottom * scale).ceil();
        let pw_f = ex - ox;
        let ph_f = ey - oy;
        if !(pw_f.is_finite() && ph_f.is_finite() && pw_f >= 1.0 && ph_f >= 1.0) {
            return None;
        }
        let pw = pw_f as i32;
        let ph = ph_f as i32;
        let limit_w = max_size.width.min(KEPT_MAX_SURFACE_DIM);
        let limit_h = max_size.height.min(KEPT_MAX_SURFACE_DIM);
        if pw < 1 || ph < 1 || pw > limit_w || ph > limit_h {
            return None;
        }
        let bytes = (pw as usize).checked_mul(ph as usize)?.checked_mul(4)?;
        if bytes > KEPT_MAX_SINGLE_SURFACE_BYTES {
            return None;
        }
        Some((ox, oy, PixelSize::new(pw, ph), bytes))
    }

    /// Draws `visual` from its kept GPU surface (or rasterizes and promotes it once settled).
    /// Returns `Some((visited, rendered))` when handled, or `None` to draw the subtree normally.
    pub(crate) fn try_draw_or_promote(
        &self,
        visual: &Rc<ServerCompositionVisual>,
        outer_canvas: &mut dyn IDrawingContextImpl,
        world_transform: Matrix,
        scale: f64,
        max_size: PixelSize,
        render_context: &Rc<dyn IPlatformRenderInterfaceContext>,
    ) -> Option<(i32, i32)> {
        if !self.enabled
            || !visual.is_kept_surface_tracked()
            || visual.is_kept_surface_dirty()
            || visual.is_kept_surface_divided()
            || !Self::transform_eligible(world_transform, scale)
            || !Self::visual_eligible(visual, scale, max_size)
        {
            return None;
        }
        let shown = shown_from_behind();
        let bounds = visual.sub_tree_bounds.get()?;
        let render_options = visual.render_options();
        let text_options = visual.text_options();
        let key = Rc::as_ptr(visual);

        enum Action {
            Hit(Rc<dyn IDrawingContextLayerImpl>, f64, f64),
            Promote(f64, f64, PixelSize, usize),
            Miss,
        }

        let action = {
            let mut state = self.state.borrow_mut();
            let frame_id = state.frame_id;
            let mut freed = 0usize;
            let result = if let Some(entry) = state.find_mut(key) {
                entry.last_used_frame = frame_id;
                let layer_valid = entry.layer.as_ref().is_some_and(|layer| {
                    !layer.is_corrupted()
                        && entry.bounds == bounds
                        && (entry.scale - scale).abs() <= 1e-6
                        && entry.render_options == render_options
                        && entry.text_options == text_options
                        && entry
                            .layer_context
                            .as_ref()
                            .is_some_and(|ctx| Rc::ptr_eq(ctx, render_context))
                });
                if layer_valid {
                    let layer = entry.layer.clone().expect("validated");
                    let ox = (bounds.left * scale).floor();
                    let oy = (bounds.top * scale).floor();
                    state.hits = state.hits.saturating_add(1);
                    Action::Hit(layer, ox, oy)
                } else {
                    if entry.layer.is_some() {
                        freed += entry.drop_layer();
                    }
                    if entry.streak >= worth().frames && entry.last_frame_draws >= worth().draws {
                        match Self::surface_dimensions(bounds, scale, max_size) {
                            Some((ox, oy, desired, bytes)) => Action::Promote(ox, oy, desired, bytes),
                            None => Action::Miss,
                        }
                    } else {
                        Action::Miss
                    }
                }
            } else {
                Action::Miss
            };
            state.vram_bytes = state.vram_bytes.saturating_sub(freed);
            result
        };

        let (layer, ox, oy, rv) = match action {
            Action::Hit(layer, ox, oy) => (layer, ox, oy, (1, 1)),
            Action::Promote(ox, oy, desired, bytes) => {
                // Allocate and rasterize outside any `state` borrow.
                let layer = render_context.create_offscreen_render_target(desired, Vector::new(scale, scale), false);
                let rv = {
                    let mut ctx = layer.create_drawing_context();
                    ctx.clear(Colors::TRANSPARENT);
                    ctx.set_transform(
                        Matrix::create_scale(scale, scale) * Matrix::create_translation(-ox, -oy),
                    );
                    let full = LtrbRect::new(0.0, 0.0, desired.width as f64, desired.height as f64);
                    let rv = visual.render(&mut *ctx, full, None, true, false, true);
                    ctx.dispose();
                    rv
                };

                let mut state = self.state.borrow_mut();
                let frame_id = state.frame_id;
                // Evict least-recently-used surfaces until `vram_bytes + bytes <= KEPT_MAX_TOTAL_VRAM_BYTES`.
                while state.vram_bytes.saturating_add(bytes) > KEPT_MAX_TOTAL_VRAM_BYTES {
                    let mut victim_idx = None;
                    let mut victim_frame = u64::MAX;
                    for (idx, e) in state.entries.iter().enumerate() {
                        if e.key != key && e.layer.is_some() && e.last_used_frame <= victim_frame {
                            victim_frame = e.last_used_frame;
                            victim_idx = Some(idx);
                        }
                    }
                    let Some(victim_idx) = victim_idx else { break };
                    let freed = state.entries[victim_idx].drop_layer();
                    state.vram_bytes = state.vram_bytes.saturating_sub(freed);
                    state.evictions = state.evictions.saturating_add(1);
                }
                if state.vram_bytes.saturating_add(bytes) <= KEPT_MAX_TOTAL_VRAM_BYTES {
                    let KeptSurfaceState { vram_bytes, peak_vram_bytes, promotions, entries, .. } = &mut *state;
                    if let Some(entry) = entries.iter_mut().find(|e| e.key == key) {
                        let old = entry.drop_layer();
                        *vram_bytes = vram_bytes.saturating_sub(old);
                        entry.layer = Some(layer.clone());
                        entry.layer_context = Some(render_context.clone());
                        entry.bounds = bounds;
                        entry.scale = scale;
                        entry.render_options = render_options;
                        entry.text_options = text_options;
                        entry.vram_bytes = bytes;
                        entry.last_used_frame = frame_id;
                        *vram_bytes += bytes;
                        *peak_vram_bytes = (*peak_vram_bytes).max(*vram_bytes);
                        *promotions = promotions.saturating_add(1);
                    }
                } else {
                    // Single surface could not fit budget; draw once and dispose immediately.
                    drop(state);
                    Self::blit_exact(&*layer, outer_canvas, ox, oy, scale);
                    layer.dispose();
                    return Some(rv);
                }
                (layer, ox, oy, rv)
            }
            Action::Miss => return None,
        };

        if shown_from_behind() != shown {
            // The surface has nothing behind it for what shows that, which no frame came to before, as it was cut away.
            self.invalidate_visual(visual);
            self.divide(visual);
            return None;
        }

        crate::perf_count!(RenderCachedVisualsDrawn);
        Self::blit_exact(&*layer, outer_canvas, ox, oy, scale);
        Some(rv)
    }

    #[inline]
    fn blit_exact(
        layer: &dyn IDrawingContextLayerImpl,
        outer_canvas: &mut dyn IDrawingContextImpl,
        ox: f64,
        oy: f64,
        scale: f64,
    ) {
        let size = layer.pixel_size();
        let src = Rect::new(0.0, 0.0, size.width as f64, size.height as f64);
        let dst = Rect::new(ox / scale, oy / scale, size.width as f64 / scale, size.height as f64 / scale);
        outer_canvas.draw_bitmap(layer, 1.0, src, dst);
    }

    /// Observes a rendered subtree at `post_subgraph` to track consecutive unchanged frames.
    #[inline(never)]
    pub(crate) fn observe_rendered_subtree(
        &self,
        visual: &Rc<ServerCompositionVisual>,
        draws: u32,
        eligible: bool,
        scale: f64,
        max_size: PixelSize,
    ) {
        if !self.enabled {
            return;
        }
        let key = Rc::as_ptr(visual);
        let mut state = self.state.borrow_mut();
        let frame_id = state.frame_id;

        if !eligible || !Self::visual_eligible(visual, scale, max_size) {
            if visual.is_kept_surface_tracked() {
                let KeptSurfaceState { vram_bytes, entries, .. } = &mut *state;
                if let Some(entry) = entries.iter_mut().find(|e| e.key == key) {
                    let freed = entry.drop_layer();
                    *vram_bytes = vram_bytes.saturating_sub(freed);
                    entry.streak = 0;
                    entry.cur_frame_draws = 0;
                    entry.last_frame_draws = 0;
                }
            }
            return;
        }

        let bounds = visual.sub_tree_bounds.get().unwrap_or_default();
        {
            let KeptSurfaceState { vram_bytes, entries, .. } = &mut *state;
            if let Some(entry) = entries.iter_mut().find(|e| e.key == key) {
                entry.last_used_frame = frame_id;
                if visual.is_kept_surface_dirty() {
                    let freed = entry.drop_layer();
                    *vram_bytes = vram_bytes.saturating_sub(freed);
                    entry.streak = 0;
                    entry.last_frame_draws = 0;
                    entry.cur_frame_draws = 0;
                    entry.last_seen_frame = frame_id;
                    entry.bounds = bounds;
                } else if entry.last_seen_frame == frame_id {
                    // Multi-band or multi-rect pass within the same frame: accumulate draws once.
                    entry.cur_frame_draws = entry.cur_frame_draws.saturating_add(draws);
                } else {
                    let prev_draws = entry.cur_frame_draws;
                    entry.last_frame_draws = prev_draws;
                    entry.cur_frame_draws = draws;
                    entry.last_seen_frame = frame_id;
                    if entry.bounds != bounds {
                        entry.streak = 1;
                        entry.bounds = bounds;
                    } else if prev_draws >= worth().draws {
                        entry.streak = entry.streak.saturating_add(1);
                    } else {
                        entry.streak = entry.streak.max(1);
                    }
                }
                return;
            }
        }

        // Start tracking a new candidate once it replays a meaningful number of draws.
        if draws < worth().draws / 2 {
            return;
        }
        if state.entries.len() >= KEPT_MAX_TRACKED_CANDIDATES {
            let mut cold_idx = None;
            let mut cold_frame = u64::MAX;
            for (idx, e) in state.entries.iter().enumerate() {
                if e.layer.is_none() && e.last_used_frame <= cold_frame {
                    cold_frame = e.last_used_frame;
                    cold_idx = Some(idx);
                }
            }
            // One that was seen in this frame is no colder than this one.
            let Some(cold_idx) = cold_idx.filter(|_| cold_frame < frame_id) else { return };
            let entry = state.entries.swap_remove(cold_idx);
            if let Some(v) = entry.visual.upgrade() {
                v.clear_kept_surface_flags();
            }
        }
        visual.set_kept_surface_tracked();
        visual.clear_kept_surface_dirty();
        state.entries.push(KeptSurfaceEntry {
            key,
            visual: visual.weak(),
            layer: None,
            layer_context: None,
            bounds,
            scale,
            render_options: visual.render_options(),
            text_options: visual.text_options(),
            vram_bytes: 0,
            streak: 1,
            last_frame_draws: draws,
            cur_frame_draws: draws,
            last_seen_frame: frame_id,
            last_used_frame: frame_id,
        });
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn stats_for_tests(&self) -> (usize, usize, usize) {
        let state = self.state.borrow();
        let active = state.entries.iter().filter(|e| e.layer.is_some()).count();
        (state.entries.len(), active, state.vram_bytes)
    }
}

impl Default for KeptSurfacePool {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for KeptSurfacePool {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod kept_surface_tests {
    use super::*;

    #[test]
    fn surface_dimensions_enforces_area_dim_and_byte_caps() {
        let max_gpu = PixelSize::new(16384, 16384);
        // Too small (< 1024 logical px^2) -> rejected.
        assert!(KeptSurfacePool::surface_dimensions(LtrbRect::new(0.0, 0.0, 20.0, 20.0), 2.0, max_gpu).is_none());
        // Typical card (315 x 79 @ 2x = 630 x 158 = 398,160 B) -> accepted.
        let (ox, oy, size, bytes) =
            KeptSurfacePool::surface_dimensions(LtrbRect::new(0.0, 0.0, 315.0, 79.0), 2.0, max_gpu).unwrap();
        assert_eq!((ox, oy), (0.0, 0.0));
        assert_eq!(size, PixelSize::new(630, 158));
        assert_eq!(bytes, 630 * 158 * 4);
        // Fractional bounds snap outward to integer device-pixel edges to preserve subpixel phase.
        let (fox, foy, fsize, _) =
            KeptSurfacePool::surface_dimensions(LtrbRect::new(10.25, 20.75, 110.25, 120.75), 2.0, max_gpu).unwrap();
        assert_eq!((fox, foy), (20.0, 41.0));
        assert_eq!(fsize, PixelSize::new(201, 201));
        // Exceeds single-surface 4 MiB cap (1200 x 1200 @ 1x = 5.76 MiB) -> rejected.
        assert!(KeptSurfacePool::surface_dimensions(LtrbRect::new(0.0, 0.0, 1200.0, 1200.0), 1.0, max_gpu).is_none());
        // Exceeds 2048 dim cap -> rejected.
        assert!(KeptSurfacePool::surface_dimensions(LtrbRect::new(0.0, 0.0, 1100.0, 10.0), 2.0, max_gpu).is_none());
    }

    #[test]
    fn transform_eligibility_requires_pure_dpi_translation() {
        let dpi2 = Matrix::create_scale(2.0, 2.0);
        let translate = Matrix::create_translation(12.5, 44.25) * dpi2;
        assert!(KeptSurfacePool::transform_eligible(translate, 2.0));
        // Zoomed or rotated transforms must not reuse a 1:1 DPI surface.
        assert!(!KeptSurfacePool::transform_eligible(Matrix::create_scale(3.0, 3.0), 2.0));
        assert!(!KeptSurfacePool::transform_eligible(Matrix::create_rotation(0.25) * dpi2, 2.0));
    }
}
