use super::ServerCompositionVisual;
use crate::media::{Colors, RenderOptions, TextOptions};
use crate::platform::{IDrawingContextImpl, IDrawingContextLayerImpl, IPlatformRenderInterfaceContext, LtrbRect};
use crate::rendering::composition::drawing::has_application_drawings;
use crate::rendering::composition::server::{
    IDirtyRectCollector, IDirtyRectTracker, ServerCompositionBitmapCache, ServerCompositionContainerVisual,
    ServerCompositionDrawListVisual, ServerCompositionSolidColorVisual, SingleDirtyRectTracker,
};
use crate::rendering::composition::server::shown_from_behind;
use crate::{Matrix, PixelSize, Rect, Vector};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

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

        // What the layer has is of the scale and the origin it was drawn with, and the layer has the scale as its own. Another pair
        // may need as many pixels as the last one did.
        let (scale, origin) = ((self.scale_x.get(), self.scale_y.get()), self.draw_at_offset.get());
        self.update_realization_dimensions();
        let is_of_the_scale = scale == (self.scale_x.get(), self.scale_y.get());
        if origin != self.draw_at_offset.get() {
            self.needs_full_re_render.set(true);
        }

        let render_context = compositor.render_interface().value();

        // Re-create layer if needed
        let recreate = {
            let layer = self.layer.borrow();
            match layer.as_ref() {
                None => true,
                Some(layer) => {
                    !is_of_the_scale
                        || self.layer_has_text_antialiasing.get() != self.enable_clear_type()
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

/// Frames that replay the smallest subtree worth a kept GPU surface before it earns one (#821). What counts are the drawings
/// that were replayed, so a larger subtree earns its surface after fewer frames ([`KeptSurfaceEntry::needed`]).
pub(crate) const KEPT_SETTLED_FRAMES: u32 = 8;
/// Minimum drawings of a subtree before an offscreen GPU surface pays off (#821).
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
pub(crate) const KEPT_IDLE_EVICT_FRAMES: u64 = 120;
/// Maximum number of candidate visuals tracked simultaneously by a target.
pub(crate) const KEPT_MAX_TRACKED_CANDIDATES: usize = 128;
/// After this time at one place a visual rests, and is drawn from a surface of that place alone.
pub(crate) const KEPT_MOVES_FOR: Duration = Duration::from_millis(100);

/// What a subtree has to be for a kept surface.
#[derive(Clone, Copy)]
struct Worth {
    /// The drawings that were replayed at least.
    replayed: u32,
    /// How often the subtree was drawn whole at least, and how many times that doubles for one whose surfaces go before they are drawn
    /// from ([`KeptSurfaceEntry::needed`]).
    times: u32,
    patience: u32,
    /// The drawings of the subtree at least.
    draws: u32,
    area: f64,
}

const WORTH: Worth = Worth {
    replayed: KEPT_SETTLED_FRAMES * KEPT_MIN_SUBTREE_DRAWS,
    times: 2,
    patience: 5,
    draws: KEPT_MIN_SUBTREE_DRAWS,
    area: KEPT_MIN_LOGICAL_AREA,
};

#[cfg(test)]
crate::ferro_thread_local! {
    static WORTH_OF_TEST: Cell<Worth> = const { Cell::new(WORTH) };
    static APPLICATIONS_OF_TEST: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Runs `test` as in a process in which an application draws by itself, or in which none does, whatever other tests of this one did.
#[cfg(test)]
pub(crate) fn with_application_drawings(draw: bool, test: impl FnOnce()) {
    APPLICATIONS_OF_TEST.with(|applications| applications.set(Some(draw)));
    test();
    APPLICATIONS_OF_TEST.with(|applications| applications.set(None));
}

/// Whether an application may draw by itself in this process.
fn may_applications_draw() -> bool {
    #[cfg(test)]
    if let Some(draw) = APPLICATIONS_OF_TEST.with(Cell::get) {
        return draw;
    }
    has_application_drawings()
}

/// Has the visuals of this thread kept as soon as they are drawn unchanged a second time, worth it or not.
#[cfg(test)]
pub(crate) fn keep_all_visuals(all: bool) {
    let any = Worth { replayed: 1, times: 0, patience: 0, draws: 1, area: 1.0 };
    WORTH_OF_TEST.with(|worth| worth.set(if all { any } else { WORTH }));
}

fn worth() -> Worth {
    #[cfg(test)]
    return WORTH_OF_TEST.with(Cell::get);
    #[cfg(not(test))]
    WORTH
}

struct KeptSurfaceEntry {
    key: *const ServerCompositionVisual,
    visual: Weak<ServerCompositionVisual>,
    layer: Option<Rc<dyn IDrawingContextLayerImpl>>,
    layer_context: Option<Rc<dyn IPlatformRenderInterfaceContext>>,
    bounds: LtrbRect,
    scale: f64,
    /// The place of the visual in the last frame, and how long it has been there.
    place: Vector,
    came_at: Duration,
    /// Where the visual was when the surface was made, whose first pixel is at `origin` from there: together a whole pixel. The surface
    /// shows the visual exactly at each place that is whole pixels from this one, and between the pixels anywhere else.
    made_at: Vector,
    origin: Vector,
    /// The clip of the visual that is in the surface ([`clip_in_surface`]).
    clip: LtrbRect,
    /// The visual was drawn between the pixels in the last frame.
    is_between_pixels: bool,
    /// The visual rests where it is, and is drawn exactly.
    rests: bool,
    render_options: RenderOptions,
    text_options: TextOptions,
    vram_bytes: usize,
    /// The drawings of the visual that were drawn since it changed, each as often as it was.
    drawn: u32,
    /// How many of these there have to be for another look at whether a surface is worth it.
    look_at: u32,
    /// The drawings of the visual. 0 until somebody had to know.
    draws: u32,
    /// Whether the surface was drawn from, and how many in a row were not before something changed in them.
    is_paid: bool,
    patience: u32,
    last_used_frame: u64,
}

impl KeptSurfaceEntry {
    fn new(visual: &Rc<ServerCompositionVisual>, bounds: LtrbRect, scale: f64, drawn: u32, frame: u64) -> Self {
        KeptSurfaceEntry {
            key: Rc::as_ptr(visual),
            visual: visual.weak(),
            layer: None,
            layer_context: None,
            bounds,
            scale,
            place: Vector::new(f64::NAN, f64::NAN),
            came_at: Duration::ZERO,
            made_at: Vector::default(),
            origin: Vector::default(),
            clip: LtrbRect::INFINITE,
            is_between_pixels: false,
            rests: false,
            render_options: visual.render_options(),
            text_options: visual.text_options(),
            vram_bytes: 0,
            drawn,
            look_at: worth().replayed,
            draws: 0,
            is_paid: false,
            patience: 0,
            last_used_frame: frame,
        }
    }

    fn drop_layer(&mut self) -> usize {
        if let Some(layer) = self.layer.take() {
            layer.dispose();
        }
        self.layer_context = None;
        self.is_paid = false;
        self.is_between_pixels = false;
        std::mem::take(&mut self.vram_bytes)
    }

    /// The visual is another drawing now: all begins again. Returns what the surface took.
    fn changed(&mut self) -> usize {
        if self.layer.is_some() {
            self.patience = if self.is_paid { 0 } else { (self.patience + 1).min(worth().patience) };
        }
        (self.drawn, self.draws) = (0, 0);
        self.look_at = worth().replayed;
        self.drop_layer()
    }

    /// How many drawings there have to be before a surface is made. It costs as much as one drawing of all, so it is made when as
    /// much as that was drawn a second time: whatever comes then, no more than twice of what had to be was drawn. More is asked of
    /// a visual whose surfaces were dropped before they were drawn from.
    fn needed(&self) -> u32 {
        let times = worth().times + (1 << self.patience) - 1;
        self.draws.saturating_mul(times).max(worth().replayed)
    }

    /// The visual is drawn at `place`. Whether the surface shows it there: exactly, or between the pixels while it moves. Text and edges
    /// are not sharp then, which nobody sees in something that is elsewhere in the next frame.
    fn shows_at(&mut self, place: Vector, now: Duration) -> bool {
        if self.place != place {
            (self.place, self.came_at, self.rests) = (place, now, false);
        }
        let is_whole = |distance: f64| (distance - distance.round()).abs() <= 1e-3;
        let is_exact = is_whole(place.x - self.made_at.x) && is_whole(place.y - self.made_at.y);
        self.is_between_pixels = self.layer.is_some() && !is_exact && !self.rests;
        is_exact || !self.rests
    }

    /// Whether the surface is of the visual as it is drawn now.
    fn is_valid(&self, visual: &ServerCompositionVisual, scale: f64, context: &Rc<dyn IPlatformRenderInterfaceContext>) -> bool {
        self.layer.as_ref().is_some_and(|layer| !layer.is_corrupted())
            && visual.sub_tree_bounds.get() == Some(self.bounds)
            && (self.scale - scale).abs() <= 1e-6
            && self.clip == clip_in_surface(visual, self.bounds, scale)
            && self.render_options == visual.render_options()
            && self.text_options == visual.text_options()
            && self.layer_context.as_ref().is_some_and(|made| Rc::ptr_eq(made, context))
    }
}

/// The sides of the rectangle `visual` is clipped to that cut what it shows, which is in `bounds`: those less than a pixel from there.
/// Another size that is seen on no other side is nothing to the surface.
fn clip_in_surface(visual: &ServerCompositionVisual, bounds: LtrbRect, scale: f64) -> LtrbRect {
    if !visual.clip_to_bounds() {
        return LtrbRect::INFINITE;
    }
    let (size, pixel) = (visual.size(), 1.0 / scale);
    LtrbRect {
        left: if bounds.left < pixel { 0.0 } else { LtrbRect::INFINITE.left },
        top: if bounds.top < pixel { 0.0 } else { LtrbRect::INFINITE.top },
        right: if bounds.right > size.x - pixel { size.x } else { LtrbRect::INFINITE.right },
        bottom: if bounds.bottom > size.y - pixel { size.y } else { LtrbRect::INFINITE.bottom },
    }
}

/// How many drawings `visual` and what is below it make, counted up to `most`. `None` where a surface of its own cannot show them:
/// something is drawn from a cache already, has to be drawn anew in each frame, or is drawn by an application, which may draw
/// another picture in each frame and at each place, and nobody says so.
fn drawings_below(visual: &ServerCompositionVisual, most: u32) -> Option<u32> {
    /// Whether all of it can be kept, as far as it was looked at.
    fn count(visual: &ServerCompositionVisual, applications: bool, left: &mut u32) -> bool {
        if visual.backdrop_effect().is_some() || visual.adorned_visual().is_some() || visual.content.has_update_pass_content_bounds() {
            return false;
        }
        let content = visual.content.as_any();
        *left = left.saturating_sub(u32::from(visual.own_content_bounds.get().is_some()));
        if let Some(list) = content.downcast_ref::<ServerCompositionDrawListVisual>() {
            if applications && list.has_application_drawing() {
                return false;
            }
            *left = left.saturating_sub(list.draw_items().map_or(0, |items| items.count() as u32));
        } else if applications
            && !content.is::<ServerCompositionContainerVisual>()
            && !content.is::<ServerCompositionSolidColorVisual>()
        {
            return false;
        }
        let Some(children) = visual.children() else { return true };
        let children = children.list();
        let mut drawn = children.iter().filter(|child| child.visible() && child.transformed_sub_tree_bounds.get().is_some());
        drawn.all(|child| *left == 0 || child.cache().is_none() && count(child, applications, left))
    }
    let mut left = most;
    count(visual, may_applications_draw(), &mut left).then_some(most - left)
}

/// A visual that cannot be kept whole ([`KeptSurfacePool::divide`]).
struct DividedVisual {
    key: *const ServerCompositionVisual,
    visual: Weak<ServerCompositionVisual>,
    last_seen_frame: u64,
}

struct KeptSurfaceState {
    frame_id: u64,
    /// The time of the frame.
    now: Duration,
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

    /// Makes room for a surface of `bytes` for the visual `key`: those go that were drawn from the longest ago. One that is in use
    /// does not, or each would be made again in each frame where there is not room for all. Whether there is room.
    fn make_room(&mut self, key: *const ServerCompositionVisual, bytes: usize) -> bool {
        while self.vram_bytes.saturating_add(bytes) > KEPT_MAX_TOTAL_VRAM_BYTES {
            let in_use = self.frame_id.saturating_sub(1);
            let unused = self.entries.iter_mut().filter(|e| e.key != key && e.layer.is_some() && e.last_used_frame < in_use);
            let Some(unused) = unused.min_by_key(|entry| entry.last_used_frame) else { return false };
            let freed = unused.drop_layer();
            self.vram_bytes = self.vram_bytes.saturating_sub(freed);
            self.evictions = self.evictions.saturating_add(1);
        }
        true
    }

    /// `layer` is the surface of `visual`, with its first pixel at `origin` from the place of the visual.
    fn hold(
        &mut self,
        visual: &Rc<ServerCompositionVisual>,
        layer: &Rc<dyn IDrawingContextLayerImpl>,
        context: &Rc<dyn IPlatformRenderInterfaceContext>,
        origin: Vector,
        scale: f64,
        bytes: usize,
    ) {
        let Some(entry) = self.find_mut(Rc::as_ptr(visual)) else { return };
        entry.layer = Some(layer.clone());
        entry.layer_context = Some(context.clone());
        entry.bounds = visual.sub_tree_bounds.get().unwrap_or_default();
        entry.scale = scale;
        entry.clip = clip_in_surface(visual, entry.bounds, scale);
        (entry.made_at, entry.origin) = (entry.place, origin);
        entry.render_options = visual.render_options();
        entry.text_options = visual.text_options();
        entry.vram_bytes = bytes;
        self.vram_bytes += bytes;
        self.peak_vram_bytes = self.peak_vram_bytes.max(self.vram_bytes);
        self.promotions = self.promotions.saturating_add(1);
    }
}

/// The kept surface of a visual, for one drawing of it.
pub(super) struct KeptPicture {
    layer: Rc<dyn IDrawingContextLayerImpl>,
    /// Where its first pixel is from the place of the visual, in pixels.
    origin: Vector,
    /// How many visuals were visited and rendered for it.
    pub(super) counts: (i32, i32),
}

impl KeptPicture {
    /// Draws it in the space of the visual.
    pub(super) fn draw(&self, canvas: &mut dyn IDrawingContextImpl, scale: f64) {
        crate::perf_count!(RenderCachedVisualsDrawn);
        let size = self.layer.pixel_size();
        let src = Rect::new(0.0, 0.0, size.width as f64, size.height as f64);
        let dst = Rect::new(self.origin.x / scale, self.origin.y / scale, size.width as f64 / scale, size.height as f64 / scale);
        canvas.draw_bitmap(&*self.layer, 1.0, src, dst);
    }
}

/// Per-target pool of automatic kept GPU surfaces for expensive visual subtrees whose own content
/// stays unchanged across frames while being repeatedly replayed (e.g., sliding cards, scrolling
/// rows, or content under a moving overlay; #821).
pub struct KeptSurfacePool {
    enabled: bool,
    print_stats: bool,
    /// Something was drawn between the pixels, and is drawn exactly when it rests.
    has_between_pixels: Cell<bool>,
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
            has_between_pixels: Cell::new(false),
            state: RefCell::new(KeptSurfaceState {
                frame_id: 0,
                now: Duration::ZERO,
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
    pub(crate) fn begin_frame(&self, now: Duration) {
        if !self.enabled {
            return;
        }
        let mut state = self.state.borrow_mut();
        state.now = now;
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

    /// `visual` cannot be kept whole: something below it is drawn from a kept surface of its own, has to be drawn anew
    /// in each frame, or is drawn by an application itself. Only the topmost unchanged visual is considered for a surface, and
    /// this one would stand in the way of all others below it. So it is passed over, until nothing of this kind was drawn below it for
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

    /// What was drawn between the pixels and moves no more is dirty for render, and is drawn exactly in the next tick. Whether a tick is
    /// needed for it or for what may still move.
    #[inline]
    pub(crate) fn sharpen_what_rests(&self, now: Duration) -> bool {
        self.has_between_pixels.get() && self.sharpen(now)
    }

    #[inline(never)]
    fn sharpen(&self, now: Duration) -> bool {
        let mut resting = Vec::new();
        let mut is_needed = false;
        for entry in self.state.borrow_mut().entries.iter_mut().filter(|entry| entry.is_between_pixels) {
            is_needed = true;
            if now.saturating_sub(entry.came_at) >= KEPT_MOVES_FOR {
                (entry.is_between_pixels, entry.rests) = (false, true);
                resting.extend(entry.visual.upgrade());
            }
        }
        for visual in resting {
            visual.trigger_composition_fields_dirty();
        }
        self.has_between_pixels.set(is_needed);
        is_needed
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

    /// Whether the drawings of `visual` are counted, no more than `most` then. One that cannot be kept whole is divided.
    fn is_counted(&self, visual: &Rc<ServerCompositionVisual>, most: u32) -> bool {
        let key = Rc::as_ptr(visual);
        if self.state.borrow_mut().find_mut(key).is_some_and(|entry| entry.draws != 0) {
            return true;
        }
        let Some(draws) = drawings_below(visual, most.saturating_add(1)) else {
            self.divide(visual);
            return false;
        };
        if draws > most {
            return false;
        }
        if let Some(entry) = self.state.borrow_mut().find_mut(key) {
            entry.draws = draws.max(1);
        }
        true
    }

    /// Whether as much of `visual` was drawn unchanged as its surface costs.
    fn is_earned(&self, visual: &Rc<ServerCompositionVisual>) -> bool {
        let key = Rc::as_ptr(visual);
        let Some(drawn) = self.state.borrow_mut().find_mut(key).map(|entry| entry.drawn) else { return false };
        let is_counted = self.is_counted(visual, drawn);
        let mut state = self.state.borrow_mut();
        let Some(entry) = state.find_mut(key) else { return false };
        // The next look is after as much again was drawn, so all looks together cost less than what was drawn.
        entry.look_at = match entry.draws {
            _ if !is_counted => drawn.saturating_mul(2),
            draws if draws < worth().draws => u32::MAX,
            _ => entry.needed(),
        };
        entry.look_at <= drawn
    }

    /// Invalidates a visual's kept surface without removing its tracking slot (drops any old GPU
    /// layer immediately so in-flight pipelined reads retain their own immutable image snapshot).
    #[inline(never)]
    pub(crate) fn invalidate_visual(&self, visual: &ServerCompositionVisual) {
        let key = visual as *const ServerCompositionVisual;
        let mut state = self.state.borrow_mut();
        let freed = if let Some(entry) = state.find_mut(key) {
            let bytes = entry.changed();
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
    /// `bounds` fit the kept-surface caps.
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

    /// The kept GPU surface of `visual`, rasterized once it is worth it; `None` to draw the subtree normally. What the visual shows is
    /// clipped to its bounds in the surface as it is without one, since a clip between two pixels cuts another shape in another way: the
    /// surface is drawn without that clip.
    pub(super) fn surface_of(
        &self,
        visual: &Rc<ServerCompositionVisual>,
        world_transform: Matrix,
        scale: f64,
        max_size: PixelSize,
        render_context: &Rc<dyn IPlatformRenderInterfaceContext>,
    ) -> Option<KeptPicture> {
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
        let place = Vector::new(world_transform.m31, world_transform.m32);
        let bounds = visual.sub_tree_bounds.get()?;
        let key = Rc::as_ptr(visual);
        let held = {
            let mut state = self.state.borrow_mut();
            let (frame_id, now) = (state.frame_id, state.now);
            let entry = state.find_mut(key)?;
            entry.last_used_frame = frame_id;
            if entry.shows_at(place, now) && entry.is_valid(visual, scale, render_context) {
                entry.is_paid = true;
                if entry.is_between_pixels {
                    self.has_between_pixels.set(true);
                }
                let layer = entry.layer.clone().map(|layer| (layer, entry.origin));
                state.hits = state.hits.saturating_add(1);
                layer
            } else {
                let is_wanted = entry.drawn >= entry.look_at;
                let freed = entry.drop_layer();
                state.vram_bytes = state.vram_bytes.saturating_sub(freed);
                if !is_wanted {
                    return None;
                }
                // It is made below.
                None
            }
        };

        let (layer, origin, counts) = match held {
            Some((layer, origin)) => (layer, origin, (1, 1)),
            None => {
                // The pixels of the surface are those of the window: the visual is between them as it is there.
                let between = Vector::new(place.x - place.x.floor(), place.y - place.y.floor());
                let (x, y) = (between.x / scale, between.y / scale);
                let there = LtrbRect::new(bounds.left + x, bounds.top + y, bounds.right + x, bounds.bottom + y);
                let (ox, oy, desired, bytes) = Self::surface_dimensions(there, scale, max_size)?;
                let origin = Vector::new(ox - between.x, oy - between.y);
                // Rasterized outside any `state` borrow, as the tree is asked.
                if !self.is_earned(visual) || !self.state.borrow_mut().make_room(key, bytes) {
                    return None;
                }
                let layer = render_context.create_offscreen_render_target(desired, Vector::new(scale, scale), false);
                let mut offscreen = layer.create_drawing_context();
                offscreen.clear(Colors::TRANSPARENT);
                offscreen.set_transform(Matrix::create_scale(scale, scale) * Matrix::create_translation(-origin.x, -origin.y));
                let full = LtrbRect::new(0.0, 0.0, f64::from(desired.width), f64::from(desired.height));
                let is_clipped = visual.clip_to_bounds();
                if is_clipped {
                    visual.content.push_clip_to_bounds(visual, &mut *offscreen);
                }
                let counts = visual.render(&mut *offscreen, full, None, true, false, true);
                if is_clipped {
                    offscreen.pop_clip();
                }
                offscreen.dispose();
                self.state.borrow_mut().hold(visual, &layer, render_context, origin, scale, bytes);
                (layer, origin, counts)
            }
        };

        if shown_from_behind() != shown {
            // The surface has nothing behind it for what shows that, which no frame came to before, as it was cut away.
            self.invalidate_visual(visual);
            self.divide(visual);
            return None;
        }

        Some(KeptPicture { layer, origin, counts })
    }

    /// Observes a rendered subtree at `post_subgraph`: how much of it is drawn unchanged.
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
                    let freed = entry.changed();
                    *vram_bytes = vram_bytes.saturating_sub(freed);
                }
            }
            return;
        }

        let bounds = visual.sub_tree_bounds.get().unwrap_or_default();
        {
            let KeptSurfaceState { vram_bytes, entries, .. } = &mut *state;
            if let Some(entry) = entries.iter_mut().find(|e| e.key == key) {
                entry.last_used_frame = frame_id;
                if visual.is_kept_surface_dirty() || entry.bounds != bounds {
                    let freed = entry.changed();
                    *vram_bytes = vram_bytes.saturating_sub(freed);
                    entry.bounds = bounds;
                }
                entry.drawn = entry.drawn.saturating_add(draws);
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
        state.entries.push(KeptSurfaceEntry::new(visual, bounds, scale, draws, frame_id));
    }

    #[cfg(test)]
    pub(crate) fn stats_for_tests(&self) -> (usize, usize, usize) {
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
