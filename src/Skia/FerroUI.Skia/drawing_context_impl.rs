use crate::geometry_impl::{try_get_geometry_impl, GeometryImpl};
use crate::glyph_run_impl::GlyphRunImpl;
use crate::gpu::{ISkiaGpu, ISkiaGpuRenderSession, ISkiaGrContext};
use crate::helpers::drawing_context_helper;
use crate::i_drawable_bitmap_impl::try_get_drawable_bitmap;
use crate::i_skia_api_lease_feature::{ISkiaApiLease, ISkiaApiLeaseFeature, ISkiaPlatformGraphicsApiLease};
use crate::sk_paint_cache::SkPaintCache;
use crate::skia_options::SkiaOptions;
use crate::skia_platform::SkiaPlatform;
use crate::skia_region_impl::SkiaRegionImpl;
use crate::skia_sharp_extensions::{
    matrix44_to_matrix, to_sk_blend_mode, to_sk_color, to_sk_matrix, to_sk_matrix44, to_sk_point, to_sk_rect,
    to_sk_sampling_options_scaled, to_sk_shader_tile_mode, to_sk_stroke_cap, to_sk_stroke_join,
};
use crate::surface_render_target::{SurfaceRenderTarget, SurfaceRenderTargetCreateInfo};
use crate::text_rendering_settings::TextRenderingSettings;
use crate::picture_render_target::PictureRenderTarget;
use ferroui_base::media::effects::IEffect;
use ferroui_base::media::imaging::BitmapBlendingMode;
use ferroui_base::media::{
    AcrylicBackgroundSource, BaselinePixelAlignment, BoxShadow, BoxShadows, Color, Colors, EdgeMode, IBrush,
    IExperimentalAcrylicMaterial, IGradientBrush, IPen, ISceneBrushContent, ITileBrush, MediaExtensions, RenderOptions,
    StretchDirection, TextHintingMode, TextOptions, TextRenderingMode, TileMode,
};
use ferroui_base::platform::{
    IBitmapImpl, IDrawingContextImpl, IDrawingContextImplWithEffects, IDrawingContextLayerImpl,
    IDrawingContextWithAcrylicLikeSupport, IGeometryImpl, IGlyphRunImpl, IPlatformGraphicsContext,
    IPlatformRenderInterfaceRegion, PixelFormat,
};
use ferroui_base::rendering::utilities::TileBrushCalculator;
use ferroui_base::RelativeUnit;
use ferroui_base::utilities::MathUtilities;
use ferroui_base::{FerroLocator, LocatorExtensions, Matrix, PixelSize, Point, Rect, RoundedRect, Vector};
use skia_safe as sk;
use skia_safe::canvas::SaveLayerRec;
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;

/// What a drawing context draws to.
pub enum CanvasSource {
    /// The canvas of a surface.
    Surface(sk::Surface),
    /// The canvas of a picture recorder. `on_finished` receives the recorded
    /// picture when the drawing context is disposed.
    ///
    /// With `leases` the drawing context leases the Skia API although it draws to no surface
    /// ([`RecordedLeases`]); `None` gives no lease, as a picture has none.
    Recorder {
        recorder: sk::PictureRecorder,
        on_finished: Box<dyn FnOnce(Option<sk::Picture>)>,
        leases: Option<Rc<RecordedLeases>>,
    },
    /// Per-band partitioned picture recorders (`#1364`): state changes (transforms, clips, layers)
    /// mirror to all bands while draw calls route only to bands whose bit is set in `active_mask`,
    /// eliminating out-of-band command walking on Graphite band threads without building an R-tree.
    BandedRecorders {
        recorders: Vec<sk::PictureRecorder>,
        band_y_bounds: Vec<(i32, i32)>,
        active_mask: u8,
        any_narrowed: bool,
        on_finished: Box<dyn FnOnce(Vec<Option<sk::Picture>>, bool)>,
        leases: Option<Rc<RecordedLeases>>,
    },
    /// The drawing context has been disposed.
    Finished,
}

impl CanvasSource {
    /// The primary canvas (band 0 for `BandedRecorders`).
    ///
    /// # Panics
    /// Panics when the drawing context has been disposed.
    #[inline]
    fn get(&mut self) -> &sk::Canvas {
        match self {
            CanvasSource::Surface(surface) => surface.canvas(),
            CanvasSource::Recorder { recorder, leases, .. } => {
                let canvas =
                    recorder.recording_canvas().unwrap_or_else(|| panic!("The picture recording has ended"));
                if let Some(leases) = leases {
                    leases.draw_pending(canvas);
                }
                canvas
            }
            CanvasSource::BandedRecorders { recorders, leases, .. } => {
                if let Some(leases) = leases {
                    leases.draw_pending_all(recorders);
                }
                recorders
                    .first_mut()
                    .and_then(|r| r.recording_canvas())
                    .unwrap_or_else(|| panic!("The banded picture recording has ended"))
            }
            CanvasSource::Finished => panic!("The drawing context has been disposed"),
        }
    }
}

/// The canvas of a drawing context and the transform the context has for it
/// that the canvas does not have yet.
///
/// Deviation (desktop-performance.md, 9.28): upstream sets the matrix of the
/// canvas with every change of the transform of the context. The render walk
/// changes the transform when it enters a visual and again when it leaves it,
/// so most of the matrices set are replaced before anything is drawn with
/// them. Here a transform reaches the canvas with the first use of the
/// canvas after the change: [`get`](Self::get) is the only way to the canvas,
/// so nothing is drawn, clipped, saved or read with a matrix other than the
/// one upstream would have set.
struct ContextCanvas {
    source: CanvasSource,
    /// The canvas of a recording source, for reading its matrix from `&self`
    /// ([`local_to_device`](Self::local_to_device)).
    recording_canvas: Option<NonNull<sk::Canvas>>,
    /// The transform of the context the canvas does not have yet.
    pending_transform: Option<Matrix>,
    /// What a transform is multiplied with before it is set on the canvas
    /// (the scale of a context that draws at another DPI).
    post_transform: Option<Matrix>,
    /// Whether transforms are set on the canvas at once: something outside
    /// the context has the surface and can draw to its canvas (the API
    /// lease), at a time the context does not learn about.
    eager: bool,
}

impl ContextCanvas {
    fn new(mut source: CanvasSource, post_transform: Option<Matrix>) -> Self {
        let recording_canvas = match &mut source {
            CanvasSource::Recorder { recorder, .. } => recorder.recording_canvas().map(NonNull::from),
            CanvasSource::BandedRecorders { recorders, .. } => {
                recorders.first_mut().and_then(|r| r.recording_canvas()).map(NonNull::from)
            }
            _ => None,
        };
        Self { source, recording_canvas, pending_transform: None, post_transform, eager: false }
    }

    #[inline]
    fn band_y_bounds(&self) -> Option<&[(i32, i32)]> {
        match &self.source {
            CanvasSource::BandedRecorders { band_y_bounds, .. } => Some(band_y_bounds.as_slice()),
            _ => None,
        }
    }

    #[inline]
    fn set_active_band_mask(&mut self, mask: u8) {
        if let CanvasSource::BandedRecorders { recorders, active_mask, any_narrowed, .. } = &mut self.source {
            let full_mask = ((1u16 << recorders.len().min(8)) - 1) as u8;
            if (mask & full_mask) != full_mask {
                *any_narrowed = true;
            }
            *active_mask = mask;
        }
    }

    /// The matrix the canvas has now, without a pending transform; `None`
    /// when the drawing has ended.
    fn local_to_device(&self) -> Option<sk::M44> {
        match &self.source {
            // A clone of the surface is a reference to it; its canvas is the surface's one.
            CanvasSource::Surface(surface) => Some(surface.clone().canvas().local_to_device()),
            CanvasSource::Recorder { .. } | CanvasSource::BandedRecorders { .. } => {
                let canvas = self.recording_canvas?;
                // SAFETY: the pointer is the recording canvas of the recorder that `source` owns, taken when the
                // context was made; the recorder keeps that canvas, at the same address, until the recording is
                // finished, and finishing replaces `source` with `Finished` first. The canvas is only read here
                // (`Canvas` methods take `&self`).
                Some(unsafe { canvas.as_ref() }.local_to_device())
            }
            CanvasSource::Finished => None,
        }
    }

    /// The canvas, with the transform of the context on it.
    ///
    /// # Panics
    /// Panics when the drawing context has been disposed.
    #[inline]
    fn get(&mut self) -> &sk::Canvas {
        if self.pending_transform.is_some() {
            self.apply_pending_transform();
        }
        self.source.get()
    }

    /// Runs a state-mutating closure (`save`, `clip_*`, `save_layer`) on every active target
    /// canvas (all band recorders for [`CanvasSource::BandedRecorders`]).
    #[inline]
    fn for_each_state(&mut self, mut f: impl FnMut(&sk::Canvas)) {
        if self.pending_transform.is_some() {
            self.apply_pending_transform();
        }
        match &mut self.source {
            CanvasSource::BandedRecorders { recorders, leases, .. } => {
                if let Some(leases) = leases {
                    leases.draw_pending_all(recorders);
                }
                for recorder in recorders.iter_mut() {
                    if let Some(canvas) = recorder.recording_canvas() {
                        f(canvas);
                    }
                }
            }
            _ => f(self.source.get()),
        }
    }

    /// Runs a draw closure only on target canvases matching `active_mask` (`#1364`).
    /// When `force_all` is `true` (e.g., active image filter or backdrop read), all bands draw.
    #[inline]
    fn for_each_draw(&mut self, force_all: bool, mut f: impl FnMut(&sk::Canvas)) {
        if self.pending_transform.is_some() {
            self.apply_pending_transform();
        }
        match &mut self.source {
            CanvasSource::BandedRecorders { recorders, active_mask, leases, .. } => {
                if let Some(leases) = leases {
                    leases.draw_pending_all(recorders);
                }
                let count = recorders.len().min(8);
                let mask = if force_all { ((1u16 << count) - 1) as u8 } else { *active_mask };
                if mask == 0 {
                    return;
                }
                for (idx, recorder) in recorders.iter_mut().enumerate().take(count) {
                    if (mask & (1u8 << idx)) != 0 {
                        if let Some(canvas) = recorder.recording_canvas() {
                            f(canvas);
                        }
                    }
                }
            }
            _ => f(self.source.get()),
        }
    }

    /// Runs a draw closure on banded recorders overlapping `explicit_mask` (`#1364`).
    #[inline]
    fn for_each_draw_mask(&mut self, explicit_mask: u8, mut f: impl FnMut(&sk::Canvas)) {
        if self.pending_transform.is_some() {
            self.apply_pending_transform();
        }
        match &mut self.source {
            CanvasSource::BandedRecorders { recorders, any_narrowed, leases, .. } => {
                if let Some(leases) = leases {
                    leases.draw_pending_all(recorders);
                }
                let count = recorders.len().min(8);
                let full_mask = ((1u16 << count) - 1) as u8;
                if (explicit_mask & full_mask) != full_mask {
                    *any_narrowed = true;
                }
                if explicit_mask == 0 {
                    return;
                }
                for (idx, recorder) in recorders.iter_mut().enumerate().take(count) {
                    if (explicit_mask & (1u8 << idx)) != 0 {
                        if let Some(canvas) = recorder.recording_canvas() {
                            f(canvas);
                        }
                    }
                }
            }
            _ => f(self.source.get()),
        }
    }

    /// Records the transform the canvas takes with its next use.
    #[inline]
    fn set_transform(&mut self, value: Matrix) {
        self.pending_transform = Some(value);
        if self.eager {
            self.apply_pending_transform();
        }
    }

    fn apply_pending_transform(&mut self) {
        let Some(mut transform) = self.pending_transform.take() else { return };
        if let Some(post_transform) = self.post_transform {
            transform *= post_transform;
        }
        ferroui_base::perf_count!(RenderCanvasTransformsApplied);
        let m44 = to_sk_matrix44(transform);
        match &mut self.source {
            CanvasSource::BandedRecorders { recorders, .. } => {
                for recorder in recorders.iter_mut() {
                    if let Some(canvas) = recorder.recording_canvas() {
                        canvas.set_matrix(&m44);
                    }
                }
            }
            _ => {
                self.source.get().set_matrix(&m44);
            }
        }
    }

    /// Restores the canvas to its last save. The restore replaces the matrix
    /// of the canvas, so a transform that was not applied yet is dropped
    /// without being set. (A restore without a save changes nothing: the
    /// canvas takes the transform then.)
    fn restore(&mut self) -> &sk::Canvas {
        if self.pending_transform.is_some() {
            if self.source.get().save_count() > 1 {
                self.pending_transform = None;
            } else {
                self.apply_pending_transform();
            }
        }
        if let CanvasSource::BandedRecorders { recorders, .. } = &mut self.source {
            for recorder in recorders.iter_mut() {
                if let Some(canvas) = recorder.recording_canvas() {
                    canvas.restore();
                }
            }
        } else {
            self.source.get().restore();
        }
        self.source.get()
    }

    /// The end of the drawing: a surface is left with the transform of the
    /// context, as with every transform set at once; a recording ends
    /// without a transform nothing was drawn with.
    fn finish_transform(&mut self) {
        if matches!(self.source, CanvasSource::Surface(_)) {
            self.apply_pending_transform();
        }
        self.pending_transform = None;
    }

    /// Sets transforms on the canvas at once from now on (see `eager`).
    fn set_eager(&mut self) {
        self.eager = true;
        self.apply_pending_transform();
    }
}

ferroui_base::ferro_thread_local! {
    /// The device rows of the draws of the recorded frames of pipelined layers on this thread,
    /// with the feature `perf-counters` only (`DrawingContextImpl::note_band_draw`).
    static BAND_DRAW_ROWS: RefCell<Vec<(f32, f32)>> = const { RefCell::new(Vec::new()) };
}

/// Takes the device rows of the draws counted since the last call (`note_band_draw`), leaving
/// the storage of `rows` in their place.
// Only the surface of a pipelined frame layer reads them (Graphite on Metal).
#[cfg_attr(not(all(target_vendor = "apple", not(ferro_skia_apple_ganesh))), allow(dead_code))]
pub(crate) fn take_band_draw_rows(rows: &mut Vec<(f32, f32)>) {
    rows.clear();
    BAND_DRAW_ROWS.with(|drawn| std::mem::swap(&mut *drawn.borrow_mut(), rows));
}

/// The Skia rounded rectangle of `rounded_rect` with the bounds `rectangle`, a value on the stack.
pub(crate) fn sk_round_rect(rectangle: &sk::Rect, rounded_rect: &RoundedRect) -> sk::RRect {
    let radius = |radius: ferroui_base::Vector| sk::Vector::new(radius.x as f32, radius.y as f32);
    let radii = [
        radius(rounded_rect.radii_top_left),
        radius(rounded_rect.radii_top_right),
        radius(rounded_rect.radii_bottom_right),
        radius(rounded_rect.radii_bottom_left),
    ];
    sk::RRect::new_rect_radii(rectangle, &radii)
}

/// The one pair of radii of a rounded rectangle whose four corners have the same positive radii, when they fit
/// in `rectangle` as they are: Skia's calls that take one pair (`draw_round_rect`, `RRect::new_rect_xy`) then make
/// the rounded rectangle that the four radii make. Radii that would be scaled down to fit are left to the general
/// path, whose scaling is the one of four radii.
pub(crate) fn uniform_radii(rectangle: &sk::Rect, rounded_rect: &RoundedRect) -> Option<(f32, f32)> {
    if !rounded_rect.is_uniform() {
        return None;
    }
    let (rx, ry) = (rounded_rect.radii_top_left.x as f32, rounded_rect.radii_top_left.y as f32);
    (rx > 0.0 && ry > 0.0 && rx + rx <= rectangle.width() && ry + ry <= rectangle.height()).then_some((rx, ry))
}

/// The transform of a drawing context as the context knows it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ContextTransform {
    /// None was set: the identity.
    Unset,
    /// The transform, without the post transform.
    Known(Matrix),
    /// The canvas was restored since the transform was last known: the
    /// transform is the canvas's matrix less the post transform, read when
    /// it is asked for. Almost every restore (the pop of a clip, a layer, an
    /// opacity or an effect) is followed by a new transform, so the read is
    /// usually never needed.
    Restored,
}

/// The leases of the Skia API of a drawing context that records the frame of a surface as a
/// picture (a frame layer that pipelines its frames, `gpu/graphite/pipelined_layer.rs`).
///
/// A lease hands out the canvas of the context, and the canvas of a picture recorder lives
/// only as long as the borrow of the recorder, which a lease cannot hold. A lease of such a
/// context therefore records what its client draws into a picture of its own, with the
/// transform the canvas had when the feature was asked for, and the context draws that
/// picture into the recording before its next use of the canvas: the clip and the layers of
/// the canvas are still the ones of the lease then, because the context cannot be used
/// while it is leased. The differences a client can see: the lease has no surface, the canvas
/// it gets does not carry the clip of the context (the drawing is clipped all the same), and
/// the state it leaves on the canvas does not last to its next
/// [`with_sk_canvas`](ISkiaApiLease::with_sk_canvas).
///
/// A frame that had a lease is reported ([`used`](Self::used)), so that the surface can draw
/// the whole picture with the recorder the client's own GPU objects belong to.
pub struct RecordedLeases {
    /// The bounds of the recording, which the pictures of the leases are recorded with.
    bounds: sk::Rect,
    /// The pictures of the leases since the canvas was last used.
    pending: RefCell<Vec<sk::Picture>>,
    /// Whether `pending` holds a picture: what every use of the canvas tests.
    has_pending: Cell<bool>,
    /// Whether the Skia API was leased in the frame.
    used: Cell<bool>,
}

impl RecordedLeases {
    /// The leases of a recording with the given bounds.
    // Only the surface of a pipelined frame layer makes these (Graphite on Metal).
    #[cfg_attr(not(all(target_vendor = "apple", not(ferro_skia_apple_ganesh))), allow(dead_code))]
    pub(crate) fn new(bounds: sk::Rect) -> Self {
        Self { bounds, pending: RefCell::new(Vec::new()), has_pending: Cell::new(false), used: Cell::new(false) }
    }

    /// Makes the leases of an ended recording those of a new one over the same bounds, keeping the
    /// storage of the pending pictures.
    // Only the surface of a pipelined frame layer reuses them (Graphite on Metal).
    #[cfg_attr(not(all(target_vendor = "apple", not(ferro_skia_apple_ganesh))), allow(dead_code))]
    pub(crate) fn reset(&self) {
        self.pending.borrow_mut().clear();
        self.has_pending.set(false);
        self.used.set(false);
    }

    /// Whether the Skia API was leased since the recording began.
    // Only the surface of a pipelined frame layer makes these (Graphite on Metal).
    #[cfg_attr(not(all(target_vendor = "apple", not(ferro_skia_apple_ganesh))), allow(dead_code))]
    pub(crate) fn used(&self) -> bool {
        self.used.get()
    }

    fn push(&self, picture: sk::Picture) {
        self.pending.borrow_mut().push(picture);
        self.has_pending.set(true);
    }

    /// Draws the pictures of the leases that ended into the recording. A picture holds the
    /// transform its drawing was recorded with, so it is drawn without the one of the canvas.
    #[inline]
    fn draw_pending(&self, canvas: &sk::Canvas) {
        if !self.has_pending.get() {
            return;
        }
        self.has_pending.set(false);
        for picture in self.pending.take() {
            canvas.save();
            canvas.reset_matrix();
            canvas.draw_picture(&picture, None, None);
            canvas.restore();
        }
    }

    #[inline]
    fn draw_pending_all(&self, recorders: &mut [sk::PictureRecorder]) {
        if !self.has_pending.get() {
            return;
        }
        self.has_pending.set(false);
        let pictures = self.pending.take();
        for recorder in recorders.iter_mut() {
            if let Some(canvas) = recorder.recording_canvas() {
                for picture in &pictures {
                    canvas.save();
                    canvas.reset_matrix();
                    canvas.draw_picture(picture, None, None);
                    canvas.restore();
                }
            }
        }
    }
}

/// Context create info.
#[derive(Default)]
pub struct CreateInfo {
    /// Canvas to draw to.
    pub canvas: Option<CanvasSource>,

    /// Surface to draw to.
    pub surface: Option<sk::Surface>,

    /// Makes DPI to be applied as a hidden matrix transform.
    pub scale_drawing_to_dpi: bool,

    /// Dpi for intermediate surfaces.
    pub dpi: Vector,

    /// Render text without subpixel antialiasing.
    pub disable_subpixel_text_rendering: bool,

    /// How text is rendered on the surface: the default antialiasing of
    /// text and the surface properties of the layers the context creates
    /// (docs/porting/text-rendering.md).
    pub text_rendering: TextRenderingSettings,

    /// The text rendering of the frame of the render target of a window, which the layers the
    /// context creates compare theirs with (`SurfaceRenderTargetCreateInfo::frame_text_rendering`;
    /// optional).
    pub frame_text_rendering: Option<Rc<Cell<TextRenderingSettings>>>,

    /// GPU-accelerated context (optional).
    pub gr_context: Option<Rc<dyn ISkiaGrContext>>,

    /// Skia GPU provider context (optional).
    pub gpu: Option<Rc<dyn ISkiaGpu>>,

    /// The render session the context draws in (optional).
    pub current_session: Option<Rc<dyn ISkiaGpuRenderSession>>,
}

fn leased_panic() -> ! {
    panic!("The underlying graphics API is currently leased")
}

struct SkiaLeaseFeature {
    context_leased: Rc<Cell<bool>>,
    surface: sk::Surface,
    gr_context: Option<Rc<dyn ISkiaGrContext>>,
    gpu: Option<Rc<dyn ISkiaGpu>>,
    current_opacity: f64,
}

impl ISkiaApiLeaseFeature for SkiaLeaseFeature {
    fn lease(&self) -> Rc<dyn ISkiaApiLease> {
        if self.context_leased.get() {
            leased_panic();
        }

        let revert_transform = self.surface.clone().canvas().local_to_device();
        self.context_leased.set(true);
        // What the client draws belongs to the recorder of the context.
        if let Some(gr_context) = &self.gr_context {
            gr_context.note_direct_only_draw();
        }

        Rc::new(ApiLease {
            context_leased: self.context_leased.clone(),
            surface: self.surface.clone(),
            gr_context: self.gr_context.clone(),
            gpu: self.gpu.clone(),
            current_opacity: self.current_opacity,
            revert_transform,
            is_disposed: Cell::new(false),
            leased: Rc::new(Cell::new(false)),
        })
    }
}

struct ApiLease {
    context_leased: Rc<Cell<bool>>,
    surface: sk::Surface,
    gr_context: Option<Rc<dyn ISkiaGrContext>>,
    gpu: Option<Rc<dyn ISkiaGpu>>,
    current_opacity: f64,
    revert_transform: sk::M44,
    is_disposed: Cell<bool>,
    /// Whether the platform graphics API is leased.
    leased: Rc<Cell<bool>>,
}

impl ApiLease {
    fn check_lease(&self) {
        if self.leased.get() {
            leased_panic();
        }
    }
}

impl ISkiaApiLease for ApiLease {
    fn with_sk_canvas(&self, action: &mut dyn FnMut(&sk::Canvas)) {
        self.check_lease();
        action(self.surface.clone().canvas());
    }

    fn gr_context(&self) -> Option<Rc<dyn ISkiaGrContext>> {
        self.gr_context.clone()
    }

    fn sk_surface(&self) -> Option<sk::Surface> {
        self.check_lease();
        Some(self.surface.clone())
    }

    fn current_opacity(&self) -> f64 {
        self.check_lease();
        self.current_opacity
    }

    fn try_lease_platform_graphics_api(&self) -> Option<Rc<dyn ISkiaPlatformGraphicsApiLease>> {
        self.check_lease();

        let context = self.gpu.as_ref()?.platform_graphics_context()?;

        if let Some(gr_context) = &self.gr_context {
            gr_context.flush();
        }
        self.leased.set(true);

        Some(Rc::new(PlatformApiLease { leased: self.leased.clone(), gr_context: self.gr_context.clone(), context }))
    }

    fn dispose(&self) {
        if !self.is_disposed.get() {
            self.surface.clone().canvas().set_matrix(&self.revert_transform);
            self.context_leased.set(false);
            self.is_disposed.set(true);
        }
    }
}

/// The lease feature of a drawing context that records a picture ([`RecordedLeases`]).
struct RecordedLeaseFeature {
    context_leased: Rc<Cell<bool>>,
    leases: Rc<RecordedLeases>,
    /// The transform of the canvas when the feature was asked for.
    transform: sk::M44,
    gr_context: Option<Rc<dyn ISkiaGrContext>>,
    gpu: Option<Rc<dyn ISkiaGpu>>,
    current_opacity: f64,
}

impl ISkiaApiLeaseFeature for RecordedLeaseFeature {
    fn lease(&self) -> Rc<dyn ISkiaApiLease> {
        if self.context_leased.get() {
            leased_panic();
        }

        self.context_leased.set(true);
        self.leases.used.set(true);
        // The surface of the frame draws it with the recorder of the context, and its next
        // frames too.
        if let Some(gr_context) = &self.gr_context {
            gr_context.note_direct_only_draw();
        }

        Rc::new(RecordedApiLease {
            context_leased: self.context_leased.clone(),
            leases: self.leases.clone(),
            transform: self.transform.clone(),
            gr_context: self.gr_context.clone(),
            gpu: self.gpu.clone(),
            current_opacity: self.current_opacity,
            is_disposed: Cell::new(false),
            leased: Rc::new(Cell::new(false)),
        })
    }
}

/// A lease of a drawing context that records a picture ([`RecordedLeases`]).
struct RecordedApiLease {
    context_leased: Rc<Cell<bool>>,
    leases: Rc<RecordedLeases>,
    transform: sk::M44,
    gr_context: Option<Rc<dyn ISkiaGrContext>>,
    gpu: Option<Rc<dyn ISkiaGpu>>,
    current_opacity: f64,
    is_disposed: Cell<bool>,
    /// Whether the platform graphics API is leased.
    leased: Rc<Cell<bool>>,
}

impl RecordedApiLease {
    fn check_lease(&self) {
        if self.leased.get() {
            leased_panic();
        }
    }
}

impl ISkiaApiLease for RecordedApiLease {
    fn with_sk_canvas(&self, action: &mut dyn FnMut(&sk::Canvas)) {
        self.check_lease();
        let mut recorder = sk::PictureRecorder::new();
        {
            let canvas = recorder.begin_recording(self.leases.bounds, false);
            canvas.set_matrix(&self.transform);
            action(canvas);
        }
        if let Some(picture) = recorder.finish_recording_as_picture(None) {
            self.leases.push(picture);
        }
    }

    fn gr_context(&self) -> Option<Rc<dyn ISkiaGrContext>> {
        self.gr_context.clone()
    }

    fn sk_surface(&self) -> Option<sk::Surface> {
        self.check_lease();
        None
    }

    fn current_opacity(&self) -> f64 {
        self.check_lease();
        self.current_opacity
    }

    fn try_lease_platform_graphics_api(&self) -> Option<Rc<dyn ISkiaPlatformGraphicsApiLease>> {
        self.check_lease();

        let context = self.gpu.as_ref()?.platform_graphics_context()?;

        if let Some(gr_context) = &self.gr_context {
            gr_context.flush();
        }
        self.leased.set(true);

        Some(Rc::new(PlatformApiLease { leased: self.leased.clone(), gr_context: self.gr_context.clone(), context }))
    }

    fn dispose(&self) {
        if !self.is_disposed.get() {
            self.context_leased.set(false);
            self.is_disposed.set(true);
        }
    }
}

struct PlatformApiLease {
    leased: Rc<Cell<bool>>,
    gr_context: Option<Rc<dyn ISkiaGrContext>>,
    context: Rc<dyn IPlatformGraphicsContext>,
}

impl ISkiaPlatformGraphicsApiLease for PlatformApiLease {
    fn context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        self.context.clone()
    }

    fn dispose(&self) {
        self.leased.set(false);
        if let Some(gr_context) = &self.gr_context {
            gr_context.reset_context();
        }
    }
}

/// The text options a glyph run is drawn with: the pushed text options,
/// with the text rendering mode resolved.
///
/// As the reference: a context that disables subpixel text maps subpixel
/// (and unspecified, unless the edges are aliased) to greyscale, and an
/// unspecified mode takes the one of the render options. What is still
/// unspecified then takes the default of the surface (`text_rendering`),
/// where the reference takes subpixel antialiasing; aliased edges keep
/// giving aliased text (docs/porting/text-rendering.md).
pub(crate) fn effective_text_options(
    text_options: TextOptions,
    render_options: RenderOptions,
    disable_subpixel_text_rendering: bool,
    text_rendering: &TextRenderingSettings,
) -> TextOptions {
    let mut effective_text_options = text_options;

    // If subpixel rendering is disabled globally, map subpixel modes to
    // grayscale.
    if disable_subpixel_text_rendering {
        let mode = effective_text_options.text_rendering_mode;

        if mode == TextRenderingMode::SubpixelAntialias
            || (mode == TextRenderingMode::Unspecified
                && (render_options.edge_mode == EdgeMode::Antialias
                    || render_options.edge_mode == EdgeMode::Unspecified))
        {
            effective_text_options.text_rendering_mode = TextRenderingMode::Antialias;
        }
    }

    // If the text rendering mode is unspecified in the text options, use
    // the one from the render options.
    if effective_text_options.text_rendering_mode == TextRenderingMode::Unspecified
        && render_options.text_rendering_mode != TextRenderingMode::Unspecified
    {
        effective_text_options.text_rendering_mode = render_options.text_rendering_mode;
    }

    // Nothing asked for a mode: the surface decides.
    if effective_text_options.text_rendering_mode == TextRenderingMode::Unspecified
        && render_options.edge_mode != EdgeMode::Aliased
    {
        effective_text_options.text_rendering_mode = text_rendering.default_text_rendering_mode;
    }

    // The hinting and the baseline alignment nothing asked for: those of
    // the surface, unspecified (strong hinting, snapped baselines) unless
    // the development override sets them.
    if effective_text_options.text_hinting_mode == TextHintingMode::Unspecified {
        effective_text_options.text_hinting_mode = text_rendering.default_text_hinting_mode;
    }
    if effective_text_options.baseline_pixel_alignment == BaselinePixelAlignment::Unspecified {
        effective_text_options.baseline_pixel_alignment = text_rendering.default_baseline_pixel_alignment;
    }

    effective_text_options
}

/// Skia based drawing context.
pub struct DrawingContextImpl {
    disposables: Vec<Box<dyn FnOnce()>>,
    /// What the end of the frame does, run before `disposables`.
    frame_end: Option<FrameEnd>,
    /// The paint of `draw_bitmap`, kept with its values (`image_state`): an image draw sets only the values that
    /// differ from the last one's.
    image_paint: sk::Paint,
    image_state: Option<ImagePaintState>,
    // TODO: Get rid of this value, it's currently used to calculate
    // intermediate sizes for tile brushes but does so ignoring the current
    // transform.
    intermediate_surface_dpi: Vector,
    mask_stack: Vec<(sk::M44, PaintWrapper)>,
    /// The multiply layers that are pushed.
    multiply_stack: Vec<MultiplyLayer>,
    /// The pixel operations that are pushed.
    pixel_operation_stack: Vec<PixelOperationLayer>,
    /// The effects that are pushed (`push_effect`), with what popping each
    /// restores and draws.
    effect_stack: Vec<PushedEffect>,
    /// The save counts of the canvas at which a rounded rectangle is in the
    /// clip stack of the canvas as a clip of its own (not a shader).
    rounded_clip_elements: Vec<usize>,
    opacity_stack: Vec<(f64, bool)>,
    compositing_opacity_stack: Vec<f64>,
    render_options_stack: Vec<RenderOptions>,
    text_options_stack: Vec<TextOptions>,
    post_transform: Option<Matrix>,
    /// The inverse of `post_transform`, computed once.
    post_transform_inverse: Option<Matrix>,
    current_opacity: f64,
    disable_subpixel_text_rendering: bool,
    text_rendering: TextRenderingSettings,
    frame_text_rendering: Option<Rc<Cell<TextRenderingSettings>>>,
    current_transform: Cell<ContextTransform>,
    disposed: bool,
    gr_context: Option<Rc<dyn ISkiaGrContext>>,
    gpu: Option<Rc<dyn ISkiaGpu>>,
    stroke_paint: Option<sk::Paint>,
    /// The values of `stroke_paint` when it is the paint of an undashed solid stroke that nothing else changed
    /// since (`PaintWrapper::release_stroke`): the next solid stroke sets only the values that differ.
    stroke_state: Option<SolidStrokeState>,
    fill_paint: Option<sk::Paint>,
    /// The values of `fill_paint` when it is the paint of a solid fill that nothing else changed since
    /// (`PaintWrapper::release_fill`): the next solid fill sets only the values that differ.
    fill_state: Option<SolidFillState>,
    box_shadow_paint: Option<sk::Paint>,
    session: Option<Rc<dyn ISkiaGpuRenderSession>>,
    leased: Rc<Cell<bool>>,
    use_opacity_save_layer: bool,
    canvas: ContextCanvas,
    surface: Option<sk::Surface>,
    render_options: RenderOptions,
    text_options: TextOptions,
}

impl DrawingContextImpl {
    /// Creates a new drawing context.
    ///
    /// `disposables` run in order after drawing has finished, when the
    /// context is disposed.
    ///
    /// # Panics
    /// Panics when the create info holds neither a canvas nor a surface.
    pub fn new(create_info: CreateInfo, disposables: Vec<Box<dyn FnOnce()>>) -> Self {
        Self::with_frame_end(create_info, disposables, None)
    }

    /// [`new`](Self::new) for a frame, which the context ends with `frame_end` (before the disposables) when it
    /// is disposed.
    pub(crate) fn with_frame_end(
        create_info: CreateInfo,
        disposables: Vec<Box<dyn FnOnce()>>,
        frame_end: Option<FrameEnd>,
    ) -> Self {
        let canvas = match (create_info.canvas, &create_info.surface) {
            (Some(canvas), _) => canvas,
            (None, Some(surface)) => CanvasSource::Surface(surface.clone()),
            (None, None) => panic!("Invalid create info - no Canvas provided"),
        };

        let default_dpi = SkiaPlatform::default_dpi();
        let post_transform = if create_info.scale_drawing_to_dpi && !create_info.dpi.nearly_equals(default_dpi) {
            Some(Matrix::create_scale(create_info.dpi.x / default_dpi.x, create_info.dpi.y / default_dpi.y))
        } else {
            None
        };

        // The options registered on this thread, else the ones the backend
        // was initialized with (the render thread has no services).
        let use_opacity_save_layer = FerroLocator::current()
            .get_service::<SkiaOptions>()
            .map(|options| *options)
            .or_else(SkiaPlatform::options)
            .is_some_and(|options| options.use_opacity_save_layer);

        // The Skia images of effect images whose last handle was dropped
        // (#455, E6) go with this frame, and their textures with its flush.
        crate::custom_shader_effects::release_dropped_images();

        let mut context = Self {
            disposables,
            frame_end,
            image_paint: sk::Paint::default(),
            image_state: None,
            intermediate_surface_dpi: create_info.dpi,
            mask_stack: Vec::new(),
            multiply_stack: Vec::new(),
            pixel_operation_stack: Vec::new(),
            effect_stack: Vec::new(),
            rounded_clip_elements: Vec::new(),
            opacity_stack: Vec::new(),
            compositing_opacity_stack: Vec::new(),
            render_options_stack: Vec::new(),
            text_options_stack: Vec::new(),
            post_transform,
            post_transform_inverse: post_transform.and_then(|post_transform| post_transform.try_invert()),
            current_opacity: 1.0,
            disable_subpixel_text_rendering: create_info.disable_subpixel_text_rendering,
            text_rendering: create_info.text_rendering,
            frame_text_rendering: create_info.frame_text_rendering,
            current_transform: Cell::new(ContextTransform::Unset),
            disposed: false,
            gr_context: create_info.gr_context,
            gpu: create_info.gpu,
            stroke_paint: Some(SkPaintCache::get()),
            stroke_state: None,
            fill_paint: Some(SkPaintCache::get()),
            fill_state: None,
            box_shadow_paint: Some(SkPaintCache::get()),
            session: create_info.current_session,
            leased: Rc::new(Cell::new(false)),
            use_opacity_save_layer,
            canvas: ContextCanvas::new(canvas, post_transform),
            surface: create_info.surface,
            render_options: RenderOptions::default(),
            text_options: TextOptions::default(),
        };

        context.set_transform(Matrix::IDENTITY);

        context
    }

    /// The GPU context the drawing context draws with, if any.
    pub fn gr_context(&self) -> Option<&Rc<dyn ISkiaGrContext>> {
        self.gr_context.as_ref()
    }

    /// A layer with an image filter is about to be drawn: a filter reads around the pixels it
    /// writes, so the frame is one the recorder of the context draws
    /// ([`ISkiaGrContext::note_direct_only_draw`]).
    fn note_image_filter(&self) {
        if let Some(gr_context) = &self.gr_context {
            gr_context.note_direct_only_draw();
        }
    }

    /// The surface the drawing context draws to, if it draws to one.
    pub fn surface(&self) -> Option<&sk::Surface> {
        self.surface.as_ref()
    }

    /// The Skia canvas.
    pub fn canvas(&mut self) -> &sk::Canvas {
        self.canvas.get()
    }

    /// The render options in effect.
    pub fn render_options(&self) -> RenderOptions {
        self.render_options
    }

    /// Replaces the render options in effect.
    pub fn set_render_options(&mut self, value: RenderOptions) {
        self.render_options = value;
    }

    fn check_lease(&self) {
        if self.leased.get() {
            leased_panic();
        }
    }

    /// The text options in effect.
    pub fn text_options(&self) -> TextOptions {
        self.text_options
    }

    /// Replaces the text options in effect.
    pub fn set_text_options(&mut self, value: TextOptions) {
        self.text_options = value;
    }

    fn sk_blur_radius_to_sigma(radius: f64) -> f32 {
        if radius <= 0.0 {
            return 0.0;
        }
        0.288675 * radius as f32 + 0.5
    }

    /// Configures the paint that draws a box shadow and returns it with the
    /// clip operation that keeps the shadow outside (or inside) the box.
    ///
    /// The blur is a mask filter on the shadow's shape, not an image filter
    /// (a deviation, docs/porting/desktop-performance.md section 9.11): the
    /// same Gaussian of the shape's coverage, without a layer per shadow, and
    /// Skia draws a blurred rounded rectangle from a cached nine-patch on the
    /// CPU and with an analytic shader on the GPU.
    fn create_box_shadow_filter(mut paint: sk::Paint, shadow: &BoxShadow, opacity: f64) -> (sk::Paint, sk::ClipOp) {
        ferroui_base::ferro_thread_local! {
            static BLUR_MASK_CACHE: RefCell<Vec<(u32, sk::MaskFilter)>> = const { RefCell::new(Vec::new()) };
        }
        let cached_blur_mask_filter = |sigma: f32| -> Option<sk::MaskFilter> {
            let bits = sigma.to_bits();
            BLUR_MASK_CACHE.with(|cache| {
                let mut cache = cache.borrow_mut();
                if let Some((_, filter)) = cache.iter().find(|(k, _)| *k == bits) {
                    return Some(filter.clone());
                }
                let filter = sk::MaskFilter::blur(sk::BlurStyle::Normal, sigma, true)?;
                if cache.len() >= 16 {
                    cache.remove(0);
                }
                cache.push((bits, filter.clone()));
                Some(filter)
            })
        };
        let ac = shadow.color;

        let sigma = Self::sk_blur_radius_to_sigma(shadow.blur);
        let color = sk::Color::from_argb((ac.a as f64 * opacity) as u8, ac.r, ac.g, ac.b);

        paint.reset();
        paint.set_anti_alias(true);
        paint.set_color(color);
        if sigma > 0.0 {
            paint.set_mask_filter(cached_blur_mask_filter(sigma));
        }

        let clip_operation = if shadow.is_inset { sk::ClipOp::Intersect } else { sk::ClipOp::Difference };

        (paint, clip_operation)
    }

    fn area_casting_shadow_in_hole(
        hole_rect: sk::Rect,
        shadow_blur: f32,
        shadow_spread: f32,
        offset_x: f32,
        offset_y: f32,
    ) -> sk::Rect {
        // Adapted from Chromium.
        let mut bounds = hole_rect;

        bounds = bounds.with_outset((shadow_blur, shadow_blur));

        if shadow_spread < 0.0 {
            bounds = bounds.with_outset((-shadow_spread, -shadow_spread));
        }

        let offset_bounds = bounds.with_offset((-offset_x, -offset_y));
        sk::Rect::new(
            bounds.left.min(offset_bounds.left),
            bounds.top.min(offset_bounds.top),
            bounds.right.max(offset_bounds.right),
            bounds.bottom.max(offset_bounds.bottom),
        )
    }

    /// Counts a draw of a recorded frame of a pipelined layer by the rows it covers in the device
    /// (`take_band_draw_rows`, #1364), with the feature `perf-counters` only: the bands of the
    /// frame walk every draw of its picture, and the count tells how many of them a band draws.
    #[inline]
    fn note_band_draw(&self, local: Rect) {
        if !ferroui_base::diagnostics::perf_counters::ENABLED {
            return;
        }
        if !matches!(
            self.canvas.source,
            CanvasSource::Recorder { leases: Some(_), .. } | CanvasSource::BandedRecorders { leases: Some(_), .. }
        ) {
            return;
        }
        let mut device = self.transform();
        if let Some(post_transform) = self.post_transform {
            device *= post_transform;
        }
        let bounds = local.transform_to_aabb(device);
        BAND_DRAW_ROWS.with(|rows| rows.borrow_mut().push((bounds.y as f32, (bounds.y + bounds.height) as f32)));
    }

    /// Restores the canvas state. The transform of the context is what the
    /// canvas has afterwards, less the post transform of a scaled context,
    /// read when it is asked for ([`ContextTransform::Restored`]).
    fn restore_canvas(&mut self) {
        let canvas = self.canvas.restore();
        let level = canvas.save_count();
        self.rounded_clip_elements.retain(|saved| *saved <= level);
        self.current_transform.set(ContextTransform::Restored);
    }

    /// The transform of the context after a restore: the matrix of the
    /// canvas, less the post transform.
    ///
    /// Deviation (DEVIATIONS.md, Skia backend): upstream reads the transform
    /// back from the canvas (`Canvas.TotalMatrix44`), post transform
    /// included, so a scaled context (a render target bitmap of more than 96
    /// DPI) scaled the transforms pushed after a restore twice. The transform
    /// of the context is the logical one.
    fn restored_transform(&self) -> Matrix {
        // A disposed context reports the identity, as one that never had a transform.
        let Some(matrix) = self.canvas.local_to_device() else { return Matrix::IDENTITY };
        let total = matrix44_to_matrix(&matrix);
        match (self.post_transform, self.post_transform_inverse) {
            (Some(_), Some(inverse)) => total * inverse,
            // Not invertible: the panic of the inversion, as when it was inverted at every restore.
            (Some(post_transform), None) => total * post_transform.invert(),
            (None, _) => total,
        }
    }

    /// The relative transform of a brush conjugated into target space: the
    /// unit square maps onto `target_rect`, the matrix acts inside that
    /// space, before the absolute brush transform.
    fn get_relative_transform(brush: &dyn IBrush, target_rect: Rect) -> Option<Matrix> {
        let relative_transform = brush.relative_transform()?;
        if target_rect.width <= 0.0 || target_rect.height <= 0.0 {
            return None;
        }

        let matrix = relative_transform.value();
        if matrix.is_identity() {
            return None;
        }

        Some(
            Matrix::create_translation(-target_rect.x, -target_rect.y)
                * Matrix::create_scale(1.0 / target_rect.width, 1.0 / target_rect.height)
                * matrix
                * Matrix::create_scale(target_rect.width, target_rect.height)
                * Matrix::create_translation(target_rect.x, target_rect.y),
        )
    }

    /// The absolute transform of a brush around its transform origin.
    fn get_absolute_transform(brush: &dyn IBrush, target_rect: Rect) -> Option<Matrix> {
        let absolute_transform = brush.transform()?;
        let transform_origin = brush.transform_origin().to_pixels_rect(target_rect);
        let offset = Matrix::create_translation(transform_origin.x, transform_origin.y);
        Some((-offset) * absolute_transform.value() * offset)
    }

    fn combine(first: Option<Matrix>, second: Option<Matrix>) -> Option<Matrix> {
        match (first, second) {
            (Some(first), Some(second)) => Some(first * second),
            (first, second) => first.or(second),
        }
    }

    fn gradient<'g>(colors: &'g [sk::Color4f], offsets: &'g [f32], tile_mode: sk::TileMode) -> sk::gradient::Gradient<'g> {
        sk::gradient::Gradient::new(
            sk::gradient::Colors::new(colors, Some(offsets), tile_mode, None),
            sk::gradient::Interpolation::default(),
        )
    }

    /// Configures the paint for using a gradient brush.
    fn configure_gradient_brush(paint: &mut sk::Paint, target_rect: Rect, gradient_brush: &dyn IGradientBrush) {
        let tile_mode = to_sk_shader_tile_mode(gradient_brush.spread_method());
        let gradient_stops = gradient_brush.gradient_stops();
        // On the stack up to GRADIENT_STOPS_ON_STACK stops.
        let mut stop_colors: GradientColors =
            gradient_stops.iter().map(|s| sk::Color4f::from(to_sk_color(s.color()))).collect();
        let mut stop_offsets: GradientOffsets = gradient_stops.iter().map(|s| s.offset() as f32).collect();

        if stop_colors.is_empty() {
            // Skia cannot build a gradient without stops.
            paint.set_shader(None);
            return;
        }

        if let Some(linear_gradient) = gradient_brush.as_linear_gradient_brush() {
            let start = to_sk_point(linear_gradient.start_point().to_pixels_rect(target_rect));
            let end = to_sk_point(linear_gradient.end_point().to_pixels_rect(target_rect));

            let transform = Self::combine(
                Self::get_relative_transform(gradient_brush, target_rect),
                Self::get_absolute_transform(gradient_brush, target_rect),
            )
            .map(to_sk_matrix);

            // Would be nice to cache these shaders possibly?
            let shader = sk::gradient::shaders::linear_gradient(
                (start, end),
                &Self::gradient(&stop_colors, &stop_offsets, tile_mode),
                transform.as_ref(),
            );
            paint.set_shader(shader);
        } else if let Some(radial_gradient) = gradient_brush.as_radial_gradient_brush() {
            let center_point = radial_gradient.center().to_pixels_rect(target_rect);
            let center = to_sk_point(center_point);

            let radius_x = radial_gradient.radius_x().to_value(target_rect.width);
            let radius_y = radial_gradient.radius_y().to_value(target_rect.height);

            let mut origin_point = radial_gradient.gradient_origin().to_pixels_rect(target_rect);

            let mut transform: Option<Matrix> = None;

            if radius_x != radius_y {
                transform = Some(
                    Matrix::create_translation(-center_point.x, -center_point.y)
                        * Matrix::create_scale(1.0, radius_y / radius_x)
                        * Matrix::create_translation(center_point.x, center_point.y),
                );
            }

            transform = Self::combine(transform, Self::get_relative_transform(gradient_brush, target_rect));
            transform = Self::combine(transform, Self::get_absolute_transform(gradient_brush, target_rect));

            let transform = transform.map(to_sk_matrix);

            if origin_point == center_point {
                // When the origin is the same as the center the Skia radial
                // gradient acts the same as D2D.
                let shader = sk::gradient::shaders::radial_gradient(
                    (center, radius_x as f32),
                    &Self::gradient(&stop_colors, &stop_offsets, tile_mode),
                    transform.as_ref(),
                );
                paint.set_shader(shader);
            } else {
                // When the origin is different to the center use a two point
                // conical gradient to match the behaviour of D2D.
                if radius_x != radius_y {
                    // Adjust the origin point for the radius x/y
                    // transformation by reversing it.
                    origin_point = origin_point
                        .with_y((origin_point.y - center_point.y) * radius_x / radius_y + center_point.y);
                }

                let origin = to_sk_point(origin_point);

                // Skia leaves the area that no gradient circle reaches unpainted, which only
                // happens when the origin is outside the circle. Everywhere else the gradient
                // covers the whole area, and a backdrop would show through its transparent parts.
                let origin_offset_x = origin_point.x - center_point.x;
                let origin_offset_y = origin_point.y - center_point.y;
                let origin_is_outside =
                    origin_offset_x * origin_offset_x + origin_offset_y * origin_offset_y >= radius_x * radius_x;

                let end_offset = stop_offsets[stop_offsets.len() - 1];

                let mut start = origin;
                let mut radius_start = 0f32;
                let mut end = center;
                let mut radius_end = radius_x as f32;
                let reverse =
                    (center_point.x != origin_point.x || center_point.y != origin_point.y) && end_offset == 1.0;

                if reverse {
                    // Reverse the order of the stops to match D2D.
                    (start, radius_start, end, radius_end) = (end, radius_end, start, radius_start);

                    let count = stop_offsets.len();

                    let mut reversed_colors: GradientColors =
                        smallvec::smallvec![sk::Color4f::new(0.0, 0.0, 0.0, 0.0); count];
                    // And then reverse the reference point of the stops.
                    let mut reversed_stops: GradientOffsets = smallvec::smallvec![0f32; count];

                    for i in 0..count {
                        let mut offset = 1.0 - gradient_stops[i].offset();

                        if MathUtilities::is_zero(offset) {
                            offset = 0.0;
                        }

                        let reversed_index = count - 1 - i;

                        reversed_stops[reversed_index] = offset as f32;
                        reversed_colors[reversed_index] = stop_colors[i];
                    }

                    stop_colors = reversed_colors;
                    stop_offsets = reversed_stops;
                }

                // Fill that unpainted area with the colour the gradient clamps to, like D2D does.
                let gradient = sk::gradient::shaders::two_point_conical_gradient(
                    (start, radius_start),
                    (end, radius_end),
                    &Self::gradient(&stop_colors, &stop_offsets, tile_mode),
                    transform.as_ref(),
                );

                let shader = if origin_is_outside {
                    let background = sk::shaders::color(stop_colors[0].to_color());
                    gradient.map(|gradient| sk::shaders::blend(sk::BlendMode::SrcOver, background, gradient))
                } else {
                    gradient
                };
                paint.set_shader(shader);
            }
        } else if let Some(conic_gradient) = gradient_brush.as_conic_gradient_brush() {
            let center = to_sk_point(conic_gradient.center().to_pixels_rect(target_rect));

            // Skia's default is that angle 0 is from the right hand side of
            // the center point but we are matching CSS where the vertical
            // point above the center is 0.
            let angle = (conic_gradient.angle() - 90.0) as f32;
            let mut rotation = sk::Matrix::rotate_deg_pivot(angle, center);

            let transform = Self::combine(
                Self::get_relative_transform(gradient_brush, target_rect),
                Self::get_absolute_transform(gradient_brush, target_rect),
            );

            if let Some(transform) = transform {
                rotation.post_concat(&to_sk_matrix(transform));
            }

            let shader = sk::gradient::shaders::sweep_gradient(
                center,
                (0.0, 360.0),
                &Self::gradient(&stop_colors, &stop_offsets, sk::TileMode::Clamp),
                &rotation,
            );
            paint.set_shader(shader);
        }
    }

    /// The Skia tile modes of a tile brush in x and y.
    fn get_tile_modes(mode: TileMode) -> (sk::TileMode, sk::TileMode) {
        (
            if mode == TileMode::None {
                sk::TileMode::Decal
            } else if mode == TileMode::FlipX || mode == TileMode::FlipXY {
                sk::TileMode::Mirror
            } else {
                sk::TileMode::Repeat
            },
            if mode == TileMode::None {
                sk::TileMode::Decal
            } else if mode == TileMode::FlipY || mode == TileMode::FlipXY {
                sk::TileMode::Mirror
            } else {
                sk::TileMode::Repeat
            },
        )
    }

    /// Configures the paint wrapper for using a tile brush.
    ///
    /// The tile is rendered into an intermediate surface that is turned
    /// into a shader; the wrapper keeps the surface alive.
    fn configure_tile_brush(
        &mut self,
        paint_wrapper: &mut PaintWrapper,
        target_box: Rect,
        tile_brush: &dyn ITileBrush,
        tile_brush_image: &dyn IBitmapImpl,
    ) {
        let dpi = self.intermediate_surface_dpi;
        let image_pixel_size = tile_brush_image.pixel_size();
        let image_size = image_pixel_size.to_size_with_dpi_vector(dpi);

        let calc = TileBrushCalculator::from_brush(tile_brush, image_size, target_box.size());
        let tile_mode = tile_brush.tile_mode();

        let tile_transform = if tile_mode != TileMode::None {
            sk::Matrix::translate((-(calc.destination_rect().x as f32), -(calc.destination_rect().y as f32)))
        } else {
            sk::Matrix::new_identity()
        };

        let (tile_x, tile_y) = Self::get_tile_modes(tile_mode);

        let mut paint_transform =
            sk::Matrix::concat(&tile_transform, &sk::Matrix::scale(((96.0 / dpi.x) as f32, (96.0 / dpi.y) as f32)));

        if tile_brush.destination_rect().unit == RelativeUnit::Relative {
            paint_transform.pre_concat(&sk::Matrix::translate((target_box.x as f32, target_box.y as f32)));
        }

        // Both brush transforms act on the tile once it sits in target
        // space, the relative one first.
        if let Some(relative_transform) = Self::get_relative_transform(tile_brush, target_box) {
            paint_transform.post_concat(&to_sk_matrix(relative_transform));
        }

        if let Some(transform) = Self::get_absolute_transform(tile_brush, target_box) {
            paint_transform.post_concat(&to_sk_matrix(transform));
        }

        // Direct shader fast path: skip allocating an intermediate GPU SurfaceRenderTarget + FBO
        // whenever the source rect covers the whole image and no intermediate clipping or padding
        // is required (common for ImageBrush fills and Stretch::Fill tiled brushes).
        let direct_source = tile_brush_image
            .as_any()
            .downcast_ref::<crate::immutable_bitmap::ImmutableBitmap>()
            .map(crate::immutable_bitmap::ImmutableBitmap::image)
            .or_else(|| {
                tile_brush_image
                    .as_any()
                    .downcast_ref::<SurfaceRenderTarget>()
                    .map(SurfaceRenderTarget::snapshot_image)
            });
        if let Some(src_image) = direct_source {
            let src_rect = calc.source_rect();
            let full_source = src_rect.x.abs() < 1e-4
                && src_rect.y.abs() < 1e-4
                && (src_rect.width - image_size.width).abs() < 1e-3
                && (src_rect.height - image_size.height).abs() < 1e-3;
            let inter_xform = calc.intermediate_transform();
            let axis_aligned = inter_xform.m12.abs() < 1e-6 && inter_xform.m21.abs() < 1e-6;
            if full_source && axis_aligned {
                let mapped_x = inter_xform.m31;
                let mapped_y = inter_xform.m32;
                let mapped_w = image_size.width * inter_xform.m11;
                let mapped_h = image_size.height * inter_xform.m22;
                let clip = calc.intermediate_clip();
                let fits_without_intermediate = if tile_mode == TileMode::None {
                    mapped_w > 0.0
                        && mapped_h > 0.0
                        && mapped_x >= clip.x - 1e-3
                        && mapped_y >= clip.y - 1e-3
                        && mapped_x + mapped_w <= clip.right() + 1e-3
                        && mapped_y + mapped_h <= clip.bottom() + 1e-3
                } else {
                    let inter_sz = calc.intermediate_size();
                    mapped_x.abs() < 1e-3
                        && mapped_y.abs() < 1e-3
                        && (mapped_w - inter_sz.width).abs() < 1e-3
                        && (mapped_h - inter_sz.height).abs() < 1e-3
                        && clip.x <= 1e-3
                        && clip.y <= 1e-3
                        && clip.right() >= inter_sz.width - 1e-3
                        && clip.bottom() >= inter_sz.height - 1e-3
                };
                let is_unit_inter_scale = (inter_xform.m11 - 1.0).abs() < 1e-4 && (inter_xform.m22 - 1.0).abs() < 1e-4;
                let direct_paint_axis_aligned =
                    paint_transform.skew_x().abs() < 1e-6 && paint_transform.skew_y().abs() < 1e-6;
                let can_use_direct = fits_without_intermediate
                    && (is_unit_inter_scale || (tile_mode == TileMode::None && direct_paint_axis_aligned));
                if can_use_direct {
                    let image = crate::gpu::drawable_image(self.gr_context.as_deref(), src_image, false);
                    let mut src_to_inter_px = sk::Matrix::scale(((dpi.x / 96.0) as f32, (dpi.y / 96.0) as f32));
                    src_to_inter_px.pre_concat(&to_sk_matrix(inter_xform));
                    src_to_inter_px.pre_concat(&sk::Matrix::scale(((96.0 / dpi.x) as f32, (96.0 / dpi.y) as f32)));
                    let mut direct_transform = paint_transform;
                    direct_transform.pre_concat(&src_to_inter_px);
                    let sampling = if is_unit_inter_scale {
                        sk::SamplingOptions::default()
                    } else {
                        crate::skia_sharp_extensions::to_sk_sampling_options(self.render_options.bitmap_interpolation_mode)
                    };
                    let shader = image.to_shader((tile_x, tile_y), sampling, &direct_transform);
                    paint_wrapper.paint_mut().set_shader(shader);
                    return;
                }
            }
        }

        let intermediate = Rc::new(self.create_render_target(
            PixelSize::from_size_with_dpi_vector(calc.intermediate_size(), dpi),
            false,
            true,
            None,
        ));

        {
            let disposable = intermediate.clone();
            paint_wrapper.add_disposable(Box::new(move || IBitmapImpl::dispose(&*disposable)));
        }

        {
            let mut context = intermediate.create_drawing_context();

            let source_rect = Rect::from_size(image_pixel_size.to_size_with_dpi(96.0));
            let target_rect = Rect::from_size(image_size);

            context.clear(Colors::TRANSPARENT);
            context.push_clip(calc.intermediate_clip());
            context.push_render_options(self.render_options);

            context.set_transform(calc.intermediate_transform());

            context.draw_bitmap(tile_brush_image, 1.0, source_rect, target_rect);

            context.pop_render_options();
            context.pop_clip();
            context.dispose();
        }

        let image = crate::gpu::drawable_image(self.gr_context.as_deref(), intermediate.snapshot_image(), false);
        let shader = image.to_shader((tile_x, tile_y), sk::SamplingOptions::default(), &paint_transform);
        paint_wrapper.paint_mut().set_shader(shader);
    }

    fn configure_scene_brush_content(
        &mut self,
        paint_wrapper: &mut PaintWrapper,
        content: &dyn ISceneBrushContent,
        target_rect: Rect,
    ) {
        if content.use_scalable_rasterization() {
            self.configure_scene_brush_content_with_picture(paint_wrapper, content, target_rect);
        } else {
            self.configure_scene_brush_content_with_surface(paint_wrapper, content, target_rect);
        }
    }

    fn configure_scene_brush_content_with_surface(
        &mut self,
        paint_wrapper: &mut PaintWrapper,
        content: &dyn ISceneBrushContent,
        target_rect: Rect,
    ) {
        let rect = content.rect();
        let intermediate_size = rect.size();

        if intermediate_size.width >= 1.0 && intermediate_size.height >= 1.0 {
            let intermediate = self.create_render_target(
                PixelSize::from_size_with_dpi_vector(intermediate_size, self.intermediate_surface_dpi),
                false,
                true,
                None,
            );

            {
                let mut ctx = intermediate.create_drawing_context();
                ctx.push_render_options(self.render_options);
                ctx.clear(Colors::TRANSPARENT);
                let transform = if rect.top_left() == Point::default() {
                    None
                } else {
                    Some(Matrix::create_translation(-rect.x, -rect.y))
                };
                content.render(&mut *ctx, transform);
                ctx.pop_render_options();
                ctx.dispose();
            }

            self.configure_tile_brush(paint_wrapper, target_rect, &*content.brush(), &intermediate);
            IBitmapImpl::dispose(&intermediate);
        }
    }

    fn configure_scene_brush_content_with_picture(
        &mut self,
        paint_wrapper: &mut PaintWrapper,
        content: &dyn ISceneBrushContent,
        target_rect: Rect,
    ) {
        // Brushes ignore whatever layout bounds visuals have and use the
        // content bounds instead: the source rect (view box) is relative to
        // the content bounds, not to the visual or drawing.
        let brush = content.brush();
        let content_rect = content.rect();
        let source_rect = brush.source_rect().to_pixels_rect(content_rect);

        // Early escape.
        if content_rect.width <= 0.0
            || content_rect.height <= 0.0
            || source_rect.width <= 0.0
            || source_rect.height <= 0.0
        {
            paint_wrapper.paint_mut().set_color(sk::Color::from_argb(0, 0, 0, 0));
            return;
        }

        // We are moving the render area to make the top-left corner of the
        // source rect (view box) to be at (0,0) of the tile.
        let mut content_render_transform = Matrix::create_translation(-source_rect.x, -source_rect.y);

        // The destination rect (viewport) is specified relative to the
        // target rect.
        let destination_rect = brush.destination_rect().to_pixels_rect(target_rect);

        // The tile size matches the destination rect size.
        let tile_size = destination_rect.size();

        // Apply transforms to stretch the content to match the tile.
        if source_rect.size() != tile_size {
            // Stretch the content rect to match the tile size.
            let scale = MediaExtensions::calculate_scaling(
                brush.stretch(),
                tile_size,
                source_rect.size(),
                StretchDirection::Both,
            );

            // And move the resulting rect according to the alignment rules.
            let alignment_translate = TileBrushCalculator::calculate_translate_sizes(
                brush.alignment_x(),
                brush.alignment_y(),
                source_rect.size() * scale,
                tile_size,
            );

            content_render_transform = content_render_transform
                * Matrix::create_scale_vector(scale)
                * Matrix::create_translation_vector(alignment_translate);
        }

        // Pre-rasterize the tile into a picture.
        let picture_target =
            PictureRenderTarget::new(self.gpu.clone(), self.gr_context.clone(), self.intermediate_surface_dpi);
        {
            let mut ctx = picture_target.create_drawing_context(tile_size, false);
            ctx.push_render_options(self.render_options);
            content.render(&mut ctx, Some(content_render_transform));
            ctx.pop_render_options();
            ctx.dispose();
        }
        let tile = picture_target.get_picture();

        // If there is no brush transform and the destination rect is at
        // (0,0) we don't need any transforms.
        let mut shader_transform = Matrix::IDENTITY;

        // Apply the destination rect position.
        if destination_rect.position() != Point::default() {
            shader_transform = Matrix::create_translation(destination_rect.x, destination_rect.y);
        }

        // Apply the relative and the absolute brush transform, in that
        // order.
        if let Some(relative_transform) = Self::get_relative_transform(content, target_rect) {
            shader_transform *= relative_transform;
        }

        if let Some(transform) = Self::get_absolute_transform(content, target_rect) {
            shader_transform *= transform;
        }

        // Create the shader.
        let (tile_x, tile_y) = Self::get_tile_modes(brush.tile_mode());
        let cull_rect = tile.cull_rect();
        let shader = tile.to_shader(
            (tile_x, tile_y),
            sk::FilterMode::Nearest,
            &to_sk_matrix(shader_transform),
            &sk::Rect::new(0.0, 0.0, cull_rect.width(), cull_rect.height()),
        );
        paint_wrapper.paint_mut().set_shader(shader);
    }

    fn create_alpha_color_filter(opacity: f64) -> sk::ColorFilter {
        let opacity = opacity.min(1.0);

        let mut c = [0u8; 256];
        let mut a = [0u8; 256];
        for i in 0..256 {
            c[i] = i as u8;
            a[i] = (i as f64 * opacity) as u8;
        }

        sk::color_filters::table_argb(Some(&a), Some(&c), Some(&c), Some(&c))
            .unwrap_or_else(|| panic!("Unable to create the alpha color filter"))
    }

    /// A repeating, nearly transparent shader over the noise texture of
    /// acrylic materials.
    fn create_acrylic_noise_shader(image: &sk::Image) -> Option<sk::Shader> {
        const NOISE_OPACITY: f64 = 0.0225;

        let shader =
            image.to_shader((sk::TileMode::Repeat, sk::TileMode::Repeat), sk::SamplingOptions::default(), None)?;
        Some(shader.with_color_filter(Self::create_alpha_color_filter(NOISE_OPACITY)))
    }

    /// The noise texture of acrylic materials as a repeating, nearly
    /// transparent shader.
    fn acrylic_noise_shader(&self) -> Option<sk::Shader> {
        ferroui_base::ferro_thread_local! {
            static ACRYLIC_NOISE: std::cell::OnceCell<Option<(sk::Image, sk::Shader)>> =
                const { std::cell::OnceCell::new() };
        }

        static NOISE_ASSET: &[u8] = include_bytes!("assets/noise_asset_256x256_png.png");

        ACRYLIC_NOISE.with(|noise| {
            let noise = noise.get_or_init(|| {
                let image = sk::Image::from_encoded(sk::Data::new_copy(NOISE_ASSET))?;
                let shader = Self::create_acrylic_noise_shader(&image)?;
                Some((image, shader))
            });
            let (image, shader) = noise.as_ref()?;

            // The cached shader samples the image itself. A GPU context that
            // draws another form of the image gets a shader over that form.
            match &self.gr_context {
                Some(gr_context) => {
                    let drawable = gr_context.drawable_image(image, false);
                    if drawable.unique_id() == image.unique_id() {
                        Some(shader.clone())
                    } else {
                        Self::create_acrylic_noise_shader(&drawable)
                    }
                }
                None => Some(shader.clone()),
            }
        })
    }

    /// Creates a paint wrapper for an acrylic material.
    fn create_acrylic_paint(&self, mut paint: sk::Paint, material: &dyn IExperimentalAcrylicMaterial) -> PaintWrapper {
        paint.set_anti_alias(true);

        let tint_color = material.tint_color();
        let tint = sk::Color::from_argb(tint_color.a, tint_color.r, tint_color.g, tint_color.b);

        let material_color = material.material_color();
        let backdrop = sk::shaders::color(sk::Color::from_argb(
            material_color.a,
            material_color.r,
            material_color.g,
            material_color.b,
        ));
        let tint_shader = sk::shaders::color(tint);
        let effective_tint = sk::shaders::blend(sk::BlendMode::SrcOver, backdrop, tint_shader);
        let compose = match self.acrylic_noise_shader() {
            Some(noise) => sk::shaders::blend(sk::BlendMode::SrcOver, effective_tint, noise),
            None => effective_tint,
        };

        paint.set_shader(compose);

        if material.background_source() == AcrylicBackgroundSource::Digger {
            paint.set_blend_mode(sk::BlendMode::Src);
        }

        PaintWrapper::new(paint)
    }

    fn create_effect(&self, effect: &dyn IEffect) -> Option<sk::ImageFilter> {
        if effect.as_any().is::<ferroui_base::media::ImmutableLuminanceToAlphaEffect>() {
            return sk::image_filters::color_filter(sk::ColorFilter::luma(), None, None);
        }
        if let Some(blur) = effect.as_blur_effect() {
            if blur.radius() <= 0.0 {
                return None;
            }
            let sigma = Self::sk_blur_radius_to_sigma(blur.radius());
            return sk::image_filters::blur((sigma, sigma), None, None, None);
        }

        if let Some(drop) = effect.as_drop_shadow_effect() {
            let sigma = if drop.blur_radius() > 0.0 { Self::sk_blur_radius_to_sigma(drop.blur_radius()) } else { 0.0 };
            let drop_color = drop.color();
            let mut alpha = drop_color.a as f64 * drop.opacity();
            if !self.use_opacity_save_layer {
                alpha *= self.current_opacity;
            }
            let color = sk::Color::from_argb(alpha.clamp(0.0, 255.0) as u8, drop_color.r, drop_color.g, drop_color.b);

            return sk::image_filters::drop_shadow(
                (drop.offset_x() as f32, drop.offset_y() as f32),
                (sigma, sigma),
                color,
                None,
                None,
                None,
            );
        }

        // A custom effect (#455) without a factory in this backend: its
        // content is drawn unchanged, in a layer without a filter. A shader
        // effect whose program failed was reported by
        // `custom_shader_effects` already.
        if let Some(custom) = effect.as_custom_effect() {
            if !custom.has_shader() {
                custom.report_unhandled("Skia");
            }
        }

        None
    }

    /// Pushes the custom effect `effect` as its runtime shader (#455, E4),
    /// over `clip_rect` (the area of the effect; the clip of the canvas
    /// without one): a save of the canvas under the matrix of the layer of
    /// the shader (`custom_shader_effects::ShaderLayer`), clipped to its
    /// area, and a save layer, with the runtime shader image filter of a
    /// content-sampling program, without a filter for an overlay, which is
    /// drawn over the content when the effect is popped. The layer is
    /// composed with the opacity in effect, and its content drawn with full
    /// opacity. `None`, pushing nothing, when the effect is not a shader
    /// effect or its program failed (reported once).
    fn try_push_shader_effect(
        &mut self,
        clip_rect: Option<Rect>,
        effect: &ferroui_base::media::effects::ImmutableCustomEffect,
    ) -> Option<PushedEffect> {
        use crate::custom_shader_effects::{content_filter, overlay_shader, program, ShaderLayer};

        let program = program(effect)?;
        let inherited_opacity = self.current_opacity;
        let (bounds, matrix) = {
            let canvas = self.canvas.get();
            let bounds = match clip_rect {
                Some(clip_rect) => to_sk_rect(clip_rect),
                None => canvas.local_clip_bounds()?,
            };
            (bounds, canvas.local_to_device())
        };
        let layer = ShaderLayer::new(&matrix, bounds)?;
        let mut paint = SkPaintCache::get();
        paint.set_alpha_f(inherited_opacity.clamp(0.0, 1.0) as f32);
        let pushed = if program.samples_content {
            let Some(filter) = content_filter(&program, effect, &layer) else {
                SkPaintCache::return_reset(paint);
                return None;
            };
            paint.set_image_filter(filter);
            if let Some(gr_context) = &self.gr_context {
                gr_context.note_direct_only_draw();
            }
            PushedEffect::Shader { inherited_opacity }
        } else {
            let Some(shader) = overlay_shader(&program, effect, &layer, self.gr_context.as_deref()) else {
                SkPaintCache::return_reset(paint);
                return None;
            };
            PushedEffect::Overlay {
                shader,
                blender: program.blender.clone(),
                to_device: layer.to_device.clone(),
                bounds: layer.bounds,
                inherited_opacity,
            }
        };
        let layer_to_device = layer.to_device.clone();
        let layer_bounds = layer.bounds;
        self.canvas.for_each_state(|canvas| {
            canvas.save();
            canvas.set_matrix(&layer_to_device);
            canvas.clip_rect(layer_bounds, sk::ClipOp::Intersect, false);
            canvas.save_layer(&SaveLayerRec::default().bounds(&layer_bounds).paint(&paint));
            // The content is drawn with its own transform.
            canvas.set_matrix(&matrix);
        });
        SkPaintCache::return_reset(paint);
        self.current_opacity = 1.0;
        Some(pushed)
    }

    /// Creates a paint wrapper for the given brush.
    ///
    /// `paint` is a reset paint, or the paint of an earlier solid colour fill
    /// ([`PaintWrapper::release_fill`]): the anti-aliasing and the colour are set on every
    /// path. It travels in the wrapper and comes back from [`PaintWrapper::dispose`].
    /// Configures `paint` for `brush`. `known` is what a kept solid paint has (see `fill_state`); a solid brush
    /// then sets only the values that differ, any other brush sets every value it needs.
    fn create_paint(
        &mut self,
        mut paint: sk::Paint,
        known: Option<SolidFillState>,
        brush: &dyn IBrush,
        target_rect: Rect,
    ) -> PaintWrapper {
        let anti_alias = self.render_options.edge_mode != EdgeMode::Aliased;
        let opacity = brush.opacity() * if self.use_opacity_save_layer { 1.0 } else { self.current_opacity };

        if let Some(solid) = brush.as_solid_color_brush() {
            let color = solid.color();
            let wanted = SolidFillState {
                anti_alias,
                color: sk::Color::from_argb((color.a as f64 * opacity) as u8, color.r, color.g, color.b),
            };
            wanted.apply(&mut paint, known);
            return PaintWrapper::solid_fill(paint, wanted);
        }

        paint.set_anti_alias(anti_alias);
        paint.set_color(sk::Color::from_argb((255.0 * opacity) as u8, 255, 255, 255));

        if let Some(gradient) = brush.as_gradient_brush() {
            Self::configure_gradient_brush(&mut paint, target_rect, gradient);

            return PaintWrapper::new(paint);
        }

        let mut paint_wrapper = PaintWrapper::new(paint);

        let tile_brush = brush.as_tile_brush();
        let mut tile_brush_image: Option<std::sync::Arc<ferroui_base::platform::SharedBitmapImpl>> = None;

        if let Some(scene_brush) = brush.as_scene_brush() {
            match scene_brush.create_content() {
                Some(content) => {
                    self.configure_scene_brush_content(&mut paint_wrapper, &*content, target_rect);
                    content.dispose();
                    return paint_wrapper;
                }
                None => {
                    paint_wrapper.paint_mut().set_color(sk::Color::from_argb(0, 0, 0, 0));
                }
            }
        } else if let Some(image_brush) = brush.as_image_brush() {
            tile_brush_image = image_brush
                .source()
                .and_then(|source| source.get_bitmap())
                .filter(|bitmap| try_get_drawable_bitmap(&**bitmap).is_some());
        }

        match (tile_brush, tile_brush_image) {
            (Some(tile_brush), Some(tile_brush_image)) => {
                self.configure_tile_brush(&mut paint_wrapper, target_rect, tile_brush, &*tile_brush_image);
            }
            _ => {
                paint_wrapper.paint_mut().set_color(sk::Color::from_argb(0, 255, 255, 255));
            }
        }

        paint_wrapper
    }

    /// Creates a paint wrapper for the given pen, or hands the paint back
    /// when the pen draws nothing.
    fn try_create_paint(
        &mut self,
        paint: sk::Paint,
        known: Option<SolidStrokeState>,
        pen: &dyn IPen,
        target_rect: Rect,
    ) -> Result<PaintWrapper, sk::Paint> {
        // In Skia 0 thickness means - use hairline rendering - and for us it
        // means - there is nothing rendered.
        let Some(brush) = pen.brush() else {
            return Err(paint);
        };
        if pen.thickness() == 0.0 {
            return Err(paint);
        }

        if brush.as_solid_color_brush().is_some() && !has_dashes(pen) {
            // An undashed solid stroke: only the values that differ from the kept stroke paint are set.
            let mut rv = self.create_paint(paint, known.map(|known| known.fill), &*brush, target_rect);
            let fill = rv.solid.take().expect("a solid brush makes a solid paint");
            let wanted = SolidStrokeState {
                fill,
                width: pen.thickness() as f32,
                cap: to_sk_stroke_cap(pen.line_cap()),
                join: to_sk_stroke_join(pen.line_join()),
                miter: pen.miter_limit() as f32,
            };
            wanted.apply(&mut rv.paint, known);
            rv.stroke = Some(wanted);
            return Ok(rv);
        }

        // Any other stroke starts from a reset paint, as every stroke did before solid strokes were kept.
        let paint = if known.is_some() { reset_paint(paint) } else { paint };
        let mut rv = self.create_paint(paint, None, &*brush, target_rect);
        let paint = rv.paint_mut();

        paint.set_stroke(true);
        paint.set_stroke_width(pen.thickness() as f32);

        // Need to modify dashes due to Skia modifying their lengths.
        // TODO: Still something is off, dashes are now present, but don't
        // look the same as D2D ones.

        paint.set_stroke_cap(to_sk_stroke_cap(pen.line_cap()));
        paint.set_stroke_join(to_sk_stroke_join(pen.line_join()));

        paint.set_stroke_miter(pen.miter_limit() as f32);

        if let Some(dash_effect) = drawing_context_helper::try_create_dash_effect(Some(pen)) {
            paint.set_path_effect(dash_effect);
        }

        Ok(rv)
    }

    /// Replaces the kept fill and stroke paints with new ones, so that the next draw has paints no draw before
    /// it has used.
    #[cfg(test)]
    pub(crate) fn reset_kept_paints_for_tests(&mut self) {
        self.fill_paint = Some(sk::Paint::default());
        self.fill_state = None;
        self.stroke_paint = Some(sk::Paint::default());
        self.stroke_state = None;
    }

    fn create_fill(&mut self, brush: &dyn IBrush, target_rect: Rect) -> PaintWrapper {
        // The state goes with the paint: a paint that is not the kept one has no known values.
        let known = self.fill_state.take();
        let (paint, known) = match self.fill_paint.take() {
            Some(paint) => (paint, known),
            None => (sk::Paint::default(), None),
        };
        self.create_paint(paint, known, brush, target_rect)
    }

    fn release_fill(&mut self, fill: PaintWrapper) {
        let (paint, state) = fill.release_fill();
        self.fill_paint = Some(paint);
        self.fill_state = state;
    }

    fn create_stroke(&mut self, pen: &dyn IPen, target_rect: Rect) -> Option<PaintWrapper> {
        let known = self.stroke_state.take();
        let (paint, known) = match self.stroke_paint.take() {
            Some(paint) => (paint, known),
            None => (sk::Paint::default(), None),
        };
        match self.try_create_paint(paint, known, pen, target_rect) {
            Ok(stroke) => Some(stroke),
            Err(paint) => {
                // Not configured: the paint keeps its values.
                self.stroke_paint = Some(paint);
                self.stroke_state = known;
                None
            }
        }
    }

    fn release_stroke(&mut self, stroke: PaintWrapper) {
        let (paint, state) = stroke.release_stroke();
        self.stroke_paint = Some(paint);
        self.stroke_state = state;
    }

    /// Creates a new render target compatible with this drawing context.
    ///
    /// `is_layer` tells whether the render target is being created for a
    /// layer; `use_scaled_drawing` auto-scales the drawing to the DPI.
    fn create_render_target(
        &self,
        pixel_size: PixelSize,
        is_layer: bool,
        use_scaled_drawing: bool,
        format: Option<PixelFormat>,
    ) -> SurfaceRenderTarget {
        let create_info = SurfaceRenderTargetCreateInfo {
            width: pixel_size.width,
            height: pixel_size.height,
            dpi: self.intermediate_surface_dpi,
            format,
            disable_text_lcd_rendering: if is_layer { self.disable_subpixel_text_rendering } else { true },
            text_rendering: self.text_rendering,
            frame_text_rendering: self.frame_text_rendering.clone(),
            gr_context: self.gr_context.clone(),
            gpu: self.gpu.clone(),
            session: self.session.clone(),
            disable_manual_fbo: !is_layer,
            use_scaled_drawing,
        };

        SurfaceRenderTarget::new(create_info)
    }

    fn geometry_impl(geometry: &dyn IGeometryImpl) -> &dyn GeometryImpl {
        try_get_geometry_impl(geometry)
            .unwrap_or_else(|| panic!("The geometry was not created by the Skia backend"))
    }

    fn region_impl(region: &dyn IPlatformRenderInterfaceRegion) -> &SkiaRegionImpl {
        region
            .as_any()
            .downcast_ref::<SkiaRegionImpl>()
            .unwrap_or_else(|| panic!("The region was not created by the Skia backend"))
    }
}

impl IDrawingContextImpl for DrawingContextImpl {
    fn transform(&self) -> Matrix {
        match self.current_transform.get() {
            ContextTransform::Unset => Matrix::IDENTITY,
            ContextTransform::Known(transform) => transform,
            ContextTransform::Restored => {
                let transform = self.restored_transform();
                self.current_transform.set(ContextTransform::Known(transform));
                transform
            }
        }
    }

    fn set_transform(&mut self, value: Matrix) {
        self.check_lease();
        // After a restore the transform is not compared: reading it back would cost what the comparison saves.
        if self.current_transform.get() == ContextTransform::Known(value) {
            return;
        }

        self.current_transform.set(ContextTransform::Known(value));

        // The canvas takes the transform with its next use (9.28).
        self.canvas.set_transform(value);
    }

    fn clear(&mut self, color: Color) {
        self.check_lease();
        let sk_color = to_sk_color(color);
        self.canvas.for_each_state(|c| {
            c.clear(sk_color);
        });
    }

    fn draw_color(
        &mut self,
        color: Color,
        blend: ferroui_base::media::imaging::BitmapBlendingMode,
    ) {
        self.check_lease();
        let alpha = (f64::from(color.a) * self.current_opacity) as u8;
        let sk_color = sk::Color::from_argb(alpha, color.r, color.g, color.b);
        let sk_blend = to_sk_blend_mode(blend);
        let force_all = !self.effect_stack.is_empty();
        self.canvas.for_each_draw(force_all, |c| {
            c.draw_color(sk_color, sk_blend);
        });
    }

    fn draw_bitmap(&mut self, source: &dyn IBitmapImpl, opacity: f64, source_rect: Rect, dest_rect: Rect) {
        self.check_lease();
        self.note_band_draw(dest_rect);
        let drawable_image = try_get_drawable_bitmap(source)
            .unwrap_or_else(|| panic!("The bitmap was not created by the Skia backend"));
        let s = to_sk_rect(source_rect);
        let d = to_sk_rect(dest_rect);
        let is_upscaling = d.width() > s.width() || d.height() > s.height();

        let sampling_options =
            to_sk_sampling_options_scaled(self.render_options.bitmap_interpolation_mode, is_upscaling);

        let wanted = ImagePaintState {
            color: sk::Color::from_argb((255.0 * opacity * self.current_opacity) as u8, 255, 255, 255),
            blend_mode: to_sk_blend_mode(self.render_options.bitmap_blending_mode),
            anti_alias: self.render_options.edge_mode != EdgeMode::Aliased,
        };
        wanted.apply(&mut self.image_paint, self.image_state);
        self.image_state = Some(wanted);

        let force_all = !self.effect_stack.is_empty();
        let gr_context = self.gr_context.as_deref();
        let image_paint = &self.image_paint;
        self.canvas.for_each_draw(force_all, |canvas| {
            if sk::QuickReject::quick_reject(canvas, &d) {
                return;
            }
            drawable_image.draw(gr_context, canvas, &s, &d, sampling_options, image_paint);
        });
    }

    fn draw_bitmap_with_mask(
        &mut self,
        source: &dyn IBitmapImpl,
        opacity_mask: &dyn IBrush,
        opacity_mask_rect: Rect,
        dest_rect: Rect,
    ) {
        self.check_lease();
        self.push_opacity_mask(opacity_mask, opacity_mask_rect);
        let pixel_size = source.pixel_size();
        self.draw_bitmap(
            source,
            1.0,
            Rect::new(0.0, 0.0, pixel_size.width as f64, pixel_size.height as f64),
            dest_rect,
        );
        self.pop_opacity_mask();
    }

    fn draw_line(&mut self, pen: Option<&dyn IPen>, p1: Point, p2: Point) {
        self.check_lease();
        self.note_band_draw(Rect::from_points(p1, p2).normalize());

        let Some(pen) = pen else {
            return;
        };

        if let Some(stroke) = self.create_stroke(pen, Rect::from_points(p1, p2).normalize()) {
            let force_all = !self.effect_stack.is_empty();
            let sp1 = to_sk_point(p1);
            let sp2 = to_sk_point(p2);
            self.canvas.for_each_draw(force_all, |c| {
                c.draw_line(sp1, sp2, stroke.paint());
            });
            self.release_stroke(stroke);
        }
    }

    fn draw_geometry(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, geometry: &dyn IGeometryImpl) {
        self.check_lease();
        let geometry_impl = Self::geometry_impl(geometry);
        let rect = geometry.bounds();
        self.note_band_draw(rect);
        let force_all = !self.effect_stack.is_empty();

        if let (Some(brush), Some(fill_path)) = (brush, geometry_impl.fill_path()) {
            let fill = self.create_fill(brush, rect);
            self.canvas.for_each_draw(force_all, |c| {
                c.draw_path(&fill_path, fill.paint());
            });
            self.release_fill(fill);
        }

        if let (Some(pen), Some(stroke_path)) = (pen, geometry_impl.stroke_path()) {
            if let Some(stroke) = self.create_stroke(pen, rect.inflate(pen.thickness() / 2.0)) {
                self.canvas.for_each_draw(force_all, |c| {
                    c.draw_path(&stroke_path, stroke.paint());
                });
                self.release_stroke(stroke);
            }
        }
    }

    fn draw_rectangle(
        &mut self,
        brush: Option<&dyn IBrush>,
        pen: Option<&dyn IPen>,
        rect: RoundedRect,
        box_shadows: &BoxShadows,
    ) {
        if rect.rect.height <= 0.0 || rect.rect.width <= 0.0 {
            return;
        }
        self.check_lease();
        self.note_band_draw(rect.rect);
        let force_all = !self.effect_stack.is_empty();

        // Arbitrary chosen values.
        // On macOS Skia breaks the OpenGL context when asked to draw, e.g. a
        // (0, 0, 623, 6666600) rect.
        let no_box_shadows = BoxShadows::default();
        let box_shadows =
            if rect.rect.height > 8192.0 || rect.rect.width > 8192.0 { &no_box_shadows } else { box_shadows };

        let rc = to_sk_rect(rect.rect);
        let is_rounded = rect.is_rounded();
        // The shadow loops below do nothing for an empty collection: their iterator is the range of its count.
        let has_shadows = box_shadows.count() > 0;
        // Four equal corners and no shadow: Skia's call for a rectangle with one pair of radii.
        let uniform = if is_rounded && !has_shadows { uniform_radii(&rc, &rect) } else { None };
        let need_round_rect = uniform.is_none() && (is_rounded || box_shadows.has_inset_shadows());
        let sk_round_rect = if need_round_rect { Some(sk_round_rect(&rc, &rect)) } else { None };

        let cur_xform = self.transform();
        let transform_is_translation_only = cur_xform.m11 == 1.0
            && cur_xform.m12 == 0.0
            && cur_xform.m21 == 0.0
            && cur_xform.m22 == 1.0;

        for box_shadow in box_shadows.iter() {
            if box_shadow != BoxShadow::default() && !box_shadow.is_inset {
                let paint = self.box_shadow_paint.take().unwrap_or_default();
                let (shadow_paint, clip_operation) =
                    Self::create_box_shadow_filter(paint, &box_shadow, self.current_opacity);

                let mut spread = box_shadow.spread as f32;
                if box_shadow.is_inset {
                    spread = -spread;
                }

                let has_offset = box_shadow.offset_x != 0.0 || box_shadow.offset_y != 0.0;
                self.canvas.for_each_state(|c| {
                    c.save();
                });
                if let (true, Some(sk_round_rect)) = (is_rounded, &sk_round_rect) {
                    let mut shadow_rect = *sk_round_rect;
                    if spread != 0.0 {
                        shadow_rect.outset((spread, spread));
                    }
                    self.clip_rounded_rect(sk_round_rect, clip_operation);
                    if !has_offset {
                        self.canvas.for_each_draw(force_all, |c| {
                            c.draw_rrect(shadow_rect, &shadow_paint);
                        });
                    } else if transform_is_translation_only {
                        shadow_rect.offset((box_shadow.offset_x as f32, box_shadow.offset_y as f32));
                        self.canvas.for_each_draw(force_all, |c| {
                            c.draw_rrect(shadow_rect, &shadow_paint);
                        });
                    } else {
                        let old_transform = self.transform();
                        self.set_transform(shadow_offset_transform(
                            old_transform,
                            box_shadow.offset_x,
                            box_shadow.offset_y,
                        ));
                        self.canvas.for_each_draw(force_all, |c| {
                            c.draw_rrect(shadow_rect, &shadow_paint);
                        });
                        self.set_transform(old_transform);
                    }
                } else {
                    let mut shadow_rect = rc;
                    if spread != 0.0 {
                        shadow_rect = shadow_rect.with_outset((spread, spread));
                    }
                    self.canvas.for_each_state(|c| {
                        c.clip_rect(rc, clip_operation, None);
                    });
                    if !has_offset {
                        self.canvas.for_each_draw(force_all, |c| {
                            c.draw_rect(shadow_rect, &shadow_paint);
                        });
                    } else if transform_is_translation_only {
                        shadow_rect.offset((box_shadow.offset_x as f32, box_shadow.offset_y as f32));
                        self.canvas.for_each_draw(force_all, |c| {
                            c.draw_rect(shadow_rect, &shadow_paint);
                        });
                    } else {
                        let old_transform = self.transform();
                        self.set_transform(shadow_offset_transform(
                            old_transform,
                            box_shadow.offset_x,
                            box_shadow.offset_y,
                        ));
                        self.canvas.for_each_draw(force_all, |c| {
                            c.draw_rect(shadow_rect, &shadow_paint);
                        });
                        self.set_transform(old_transform);
                    }
                }

                self.restore_canvas();
                self.box_shadow_paint = Some(reset_paint(shadow_paint));
            }
        }

        if let Some(brush) = brush {
            let fill = self.create_fill(brush, rect.rect);
            match (uniform, is_rounded, &sk_round_rect) {
                (Some((rx, ry)), ..) => self.canvas.for_each_draw(force_all, |c| {
                    c.draw_round_rect(rc, rx, ry, fill.paint());
                }),
                (None, true, Some(sk_round_rect)) => self.canvas.for_each_draw(force_all, |c| {
                    c.draw_rrect(sk_round_rect, fill.paint());
                }),
                _ => self.canvas.for_each_draw(force_all, |c| {
                    c.draw_rect(rc, fill.paint());
                }),
            };
            self.release_fill(fill);
        }

        for box_shadow in box_shadows.iter() {
            if box_shadow != BoxShadow::default() && box_shadow.is_inset {
                let Some(sk_round_rect) = &sk_round_rect else {
                    continue;
                };

                let paint = self.box_shadow_paint.take().unwrap_or_default();
                let (shadow_paint, clip_operation) =
                    Self::create_box_shadow_filter(paint, &box_shadow, self.current_opacity);

                let spread = box_shadow.spread as f32;
                let offset_x = box_shadow.offset_x as f32;
                let offset_y = box_shadow.offset_y as f32;
                let outer_rect =
                    Self::area_casting_shadow_in_hole(rc, box_shadow.blur as f32, spread, offset_x, offset_y);

                self.canvas.for_each_state(|c| {
                    c.save();
                });
                let mut shadow_rect = *sk_round_rect;
                if spread != 0.0 {
                    shadow_rect.inset((spread, spread));
                }
                let mut outer_rect = outer_rect;
                self.clip_rounded_rect(sk_round_rect, clip_operation);
                let has_offset = offset_x != 0.0 || offset_y != 0.0;
                if !has_offset {
                    let outer_rrect = sk::RRect::new_rect(outer_rect);
                    self.canvas.for_each_draw(force_all, |c| {
                        c.draw_drrect(outer_rrect, shadow_rect, &shadow_paint);
                    });
                } else if transform_is_translation_only {
                    shadow_rect.offset((offset_x, offset_y));
                    outer_rect.offset((offset_x, offset_y));
                    let outer_rrect = sk::RRect::new_rect(outer_rect);
                    self.canvas.for_each_draw(force_all, |c| {
                        c.draw_drrect(outer_rrect, shadow_rect, &shadow_paint);
                    });
                } else {
                    let old_transform = self.transform();
                    self.set_transform(shadow_offset_transform(
                        old_transform,
                        box_shadow.offset_x,
                        box_shadow.offset_y,
                    ));
                    let outer_rrect = sk::RRect::new_rect(outer_rect);
                    self.canvas.for_each_draw(force_all, |c| {
                        c.draw_drrect(outer_rrect, shadow_rect, &shadow_paint);
                    });
                    self.set_transform(old_transform);
                }
                self.restore_canvas();
                self.box_shadow_paint = Some(reset_paint(shadow_paint));
            }
        }

        if let Some(pen) = pen {
            if let Some(stroke) = self.create_stroke(pen, rect.rect.inflate(pen.thickness() / 2.0)) {
                match (uniform, is_rounded, &sk_round_rect) {
                    (Some((rx, ry)), ..) => self.canvas.for_each_draw(force_all, |c| {
                        c.draw_round_rect(rc, rx, ry, stroke.paint());
                    }),
                    (None, true, Some(sk_round_rect)) => self.canvas.for_each_draw(force_all, |c| {
                        c.draw_rrect(sk_round_rect, stroke.paint());
                    }),
                    _ => self.canvas.for_each_draw(force_all, |c| {
                        c.draw_rect(rc, stroke.paint());
                    }),
                };
                self.release_stroke(stroke);
            }
        }
    }

    fn draw_region(
        &mut self,
        brush: Option<&dyn IBrush>,
        pen: Option<&dyn IPen>,
        region: &dyn IPlatformRenderInterfaceRegion,
    ) {
        let r = Self::region_impl(region);
        if r.is_empty() {
            return;
        }
        self.check_lease();
        let force_all = !self.effect_stack.is_empty();

        let bounds = r.bounds().to_pixel_rect().to_rect(1.0);

        if let Some(brush) = brush {
            let fill = self.create_fill(brush, bounds);
            self.canvas.for_each_draw(force_all, |c| {
                c.draw_region(&r.region(), fill.paint());
            });
            self.release_fill(fill);
        }

        if let Some(pen) = pen {
            if let Some(stroke) = self.create_stroke(pen, bounds.inflate(pen.thickness() / 2.0)) {
                self.canvas.for_each_draw(force_all, |c| {
                    c.draw_region(&r.region(), stroke.paint());
                });
                self.release_stroke(stroke);
            }
        }
    }

    fn draw_ellipse(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, rect: Rect) {
        if rect.height <= 0.0 || rect.width <= 0.0 {
            return;
        }
        self.check_lease();
        self.note_band_draw(rect);
        let force_all = !self.effect_stack.is_empty();

        let rc = to_sk_rect(rect);

        if let Some(brush) = brush {
            let fill = self.create_fill(brush, rect);
            self.canvas.for_each_draw(force_all, |c| {
                c.draw_oval(rc, fill.paint());
            });
            self.release_fill(fill);
        }

        if let Some(pen) = pen {
            if let Some(stroke) = self.create_stroke(pen, rect.inflate(pen.thickness() / 2.0)) {
                self.canvas.for_each_draw(force_all, |c| {
                    c.draw_oval(rc, stroke.paint());
                });
                self.release_stroke(stroke);
            }
        }
    }

    fn draw_glyph_run(&mut self, foreground: Option<&dyn IBrush>, glyph_run: &dyn IGlyphRunImpl) {
        self.check_lease();
        self.note_band_draw(glyph_run.bounds());

        let Some(foreground) = foreground else {
            return;
        };

        let glyph_run_impl = glyph_run
            .as_any()
            .downcast_ref::<GlyphRunImpl>()
            .unwrap_or_else(|| panic!("The glyph run was not created by the Skia backend"));

        // A solid fill needs no bounds; the run's bounds are read only for a brush that maps onto them.
        let bounds = if foreground.as_solid_color_brush().is_some() { Rect::default() } else { glyph_run.bounds() };
        let paint_wrapper = self.create_fill(foreground, bounds);

        let effective_text_options = effective_text_options(
            self.text_options,
            self.render_options,
            self.disable_subpixel_text_rendering,
            &self.text_rendering,
        );
        // Hinting and baseline alignment nothing asked for follow the transform to the device (#2217):
        // the matrix of the canvas (the context's transform and its DPI scale), one read per draw.
        // The resolved options are the key of the run's blob cache.
        let m = self.canvas.get().local_to_device_as_3x3();
        let effective_text_options =
            effective_text_options.for_device_transform(m.scale_x(), m.skew_y(), m.skew_x(), m.scale_y());

        let force_all = !self.effect_stack.is_empty();
        let render_options = self.render_options;
        let baseline = glyph_run.baseline_origin();
        self.canvas.for_each_draw(force_all, |canvas| {
            glyph_run_impl.draw(
                canvas,
                effective_text_options,
                render_options,
                baseline,
                paint_wrapper.paint(),
            );
        });

        self.release_fill(paint_wrapper);
    }

    fn create_layer(&mut self, size: PixelSize) -> Rc<dyn IDrawingContextLayerImpl> {
        self.check_lease();
        Rc::new(self.create_render_target(size, true, false, None))
    }

    fn create_temporary_layer(&mut self, size: PixelSize) -> Rc<dyn IDrawingContextLayerImpl> {
        self.check_lease();
        // Queued image draws must own their backing texture after this scratch
        // target is disposed. Manual framebuffer layers belong to the session.
        Rc::new(self.create_render_target(size, false, false, None))
    }

    fn push_clip(&mut self, clip: Rect) {
        self.check_lease();
        let rc = to_sk_rect(clip);
        self.canvas.for_each_state(|canvas| {
            canvas.save();
            canvas.clip_rect(rc, None, None);
        });
    }

    fn push_clip_rounded(&mut self, clip: RoundedRect) {
        self.check_lease();

        let rc = to_sk_rect(clip.rect);
        if !clip.is_rounded() {
            // No corner is rounded: the rectangle clip a rounded rectangle of that type is in Skia, antialiased as
            // the rounded clip is.
            self.canvas.for_each_state(|canvas| {
                canvas.save();
                canvas.clip_rect(rc, sk::ClipOp::Intersect, true);
            });
            return;
        }
        let round_rect = match uniform_radii(&rc, &clip) {
            Some((rx, ry)) => sk::RRect::new_rect_xy(rc, rx, ry),
            None => sk_round_rect(&rc, &clip),
        };
        self.canvas.for_each_state(|canvas| {
            canvas.save();
        });
        self.clip_rounded_rect(&round_rect, sk::ClipOp::Intersect);
    }

    fn push_clip_region(&mut self, region: &dyn IPlatformRenderInterfaceRegion) {
        let r = Self::region_impl(region);
        self.check_lease();
        let sk_region = r.region();
        self.canvas.for_each_state(|canvas| {
            canvas.save();
            canvas.clip_region(&sk_region, None);
        });
    }

    fn pop_clip(&mut self) {
        self.check_lease();
        self.restore_canvas();
    }

    fn push_layer(&mut self, bounds: Rect) {
        self.check_lease();
        let bounds = to_sk_rect(bounds);
        self.canvas.for_each_state(|canvas| {
            canvas.save_layer(&SaveLayerRec::default().bounds(&bounds));
        });
    }

    fn pop_layer(&mut self) {
        self.check_lease();
        self.restore_canvas();
    }

    fn try_push_compositing_layer(&mut self, blend: BitmapBlendingMode, opacity: f64, bounds: Rect) -> bool {
        self.check_lease();
        if ![bounds.x, bounds.y, bounds.width, bounds.height, opacity].iter().all(|value| value.is_finite())
            || bounds.width < 0.0 || bounds.height < 0.0 || !(0.0..=1.0).contains(&opacity)
        {
            return false;
        }
        // The public operation composites the completed contents once. Consume
        // inherited per-primitive opacity here, then restore it for siblings.
        let inherited_opacity = self.current_opacity;
        let mut paint = SkPaintCache::get();
        paint.set_blend_mode(to_sk_blend_mode(blend));
        paint.set_color4f(sk::Color4f::new(0.0, 0.0, 0.0, (inherited_opacity * opacity).clamp(0.0, 1.0) as f32), None);
        // Bounds are advisory in the FerroUI contract. Keep the existing clip
        // as the allocation limit rather than trimming content to this hint.
        self.canvas.for_each_state(|canvas| {
            canvas.save_layer(&SaveLayerRec::default().paint(&paint));
        });
        SkPaintCache::return_reset(paint);
        self.compositing_opacity_stack.push(inherited_opacity);
        self.current_opacity = 1.0;
        true
    }

    fn pop_compositing_layer(&mut self) {
        self.check_lease();
        self.restore_canvas();
        self.current_opacity = self.compositing_opacity_stack.pop()
            .unwrap_or_else(|| panic!("The compositing opacity stack is empty"));
    }

    fn push_opacity(&mut self, opacity: f64, bounds: Option<Rect>) {
        self.check_lease();

        // DrawingGroup uses unit-opacity structural wrappers. An unnecessary
        // saveLayer there would isolate a nested blend from the real backdrop.
        let use_opacity_save_layer =
            (self.use_opacity_save_layer || self.render_options.requires_full_opacity_handling == Some(true))
                && (opacity != 1.0 || self.current_opacity != 1.0);
        self.opacity_stack.push((self.current_opacity, use_opacity_save_layer));

        if use_opacity_save_layer {
            // Take the current multiplied opacity.
            let opacity = self.current_opacity * opacity;

            // Opacity is applied via layering.
            self.current_opacity = 1.0;

            let mut paint = SkPaintCache::get();
            paint.set_color4f(sk::Color4f::new(0.0, 0.0, 0.0, opacity as f32), None);

            match bounds {
                Some(bounds) => {
                    let rect = to_sk_rect(bounds);
                    self.canvas.for_each_state(|canvas| {
                        canvas.save_layer(&SaveLayerRec::default().bounds(&rect).paint(&paint));
                    });
                }
                None => {
                    self.canvas.for_each_state(|canvas| {
                        canvas.save_layer(&SaveLayerRec::default().paint(&paint));
                    });
                }
            }
            SkPaintCache::return_reset(paint);
        } else {
            self.current_opacity *= opacity;
        }
    }

    fn pop_opacity(&mut self) {
        self.check_lease();

        let (opacity, use_opacity_save_layer) = self.opacity_stack.pop()
            .unwrap_or_else(|| panic!("The opacity stack is empty"));
        if use_opacity_save_layer {
            self.restore_canvas();
        }

        self.current_opacity = opacity;
    }

    fn push_opacity_mask(&mut self, mask: &dyn IBrush, bounds: Rect) {
        self.check_lease();

        let sk_bounds = to_sk_rect(bounds);
        self.canvas.for_each_state(|canvas| {
            canvas.save_layer(&SaveLayerRec::default().bounds(&sk_bounds));
        });
        let total_matrix = self.canvas.get().local_to_device();

        // The content of the layer takes the multiply opacity when it is drawn, so the mask must
        // not apply it a second time.
        let content_opacity = std::mem::replace(&mut self.current_opacity, 1.0);
        let mut mask_paint = self.create_paint(SkPaintCache::get(), None, mask, bounds);
        self.current_opacity = content_opacity;

        // Mask paints are a plain color or a shader, so DstIn applies the mask straight to the
        // layer: one layer less for each opacity mask.
        mask_paint.paint_mut().set_blend_mode(sk::BlendMode::DstIn);
        self.mask_stack.push((total_matrix, mask_paint));
    }

    fn pop_opacity_mask(&mut self) {
        self.check_lease();

        let (transform, paint_wrapper) =
            self.mask_stack.pop().unwrap_or_else(|| panic!("The opacity mask stack is empty"));

        self.canvas.for_each_state(|canvas| {
            canvas.set_matrix(&transform);
            canvas.draw_paint(paint_wrapper.paint());
        });

        // The wrapper resets the paint when it is disposed.
        SkPaintCache::return_item(paint_wrapper.dispose());

        self.restore_canvas();
    }

    fn push_geometry_clip(&mut self, clip: &dyn IGeometryImpl) {
        self.check_lease();
        let fill_path = Self::geometry_impl(clip).fill_path();
        self.canvas.for_each_state(|canvas| {
            canvas.save();
            if let Some(fill_path) = &fill_path {
                canvas.clip_path(fill_path, sk::ClipOp::Intersect, true);
            }
        });
    }

    fn pop_geometry_clip(&mut self) {
        self.check_lease();
        self.restore_canvas();
    }

    fn push_render_options(&mut self, render_options: RenderOptions) {
        self.check_lease();

        self.render_options_stack.push(self.render_options);

        self.render_options = self.render_options.merge_with(render_options);
    }

    fn pop_render_options(&mut self) {
        self.render_options =
            self.render_options_stack.pop().unwrap_or_else(|| panic!("The render options stack is empty"));
    }

    fn push_text_options(&mut self, text_options: TextOptions) {
        self.check_lease();

        self.text_options_stack.push(self.text_options);

        self.text_options = self.text_options.merge_with(text_options);
    }

    fn pop_text_options(&mut self) {
        self.text_options =
            self.text_options_stack.pop().unwrap_or_else(|| panic!("The text options stack is empty"));
    }

    fn band_y_bounds(&self) -> Option<&[(i32, i32)]> {
        self.canvas.band_y_bounds()
    }

    fn set_active_band_mask(&mut self, mask: u8) {
        self.canvas.set_active_band_mask(mask);
    }

    fn prefers_primitive_batches(&self) -> bool {
        false
    }

    fn draw_primitive_batches(&mut self, batches: &[ferroui_base::rendering::UiPrimitiveBatch<'_>]) {
        use ferroui_base::rendering::{
            rgba_f32_to_color, UiPrimitiveBatch, UI_QUAD_HAS_BORDER, UI_QUAD_HAS_FILL, UI_QUAD_IS_ROUNDED,
        };

        if batches.is_empty() {
            return;
        }
        self.check_lease();

        let saved_transform = self.transform();
        let mut current_transform = saved_transform;
        let force_all = !self.effect_stack.is_empty();
        let anti_alias = self.render_options.edge_mode != EdgeMode::Aliased;
        let ctx_opacity = if self.use_opacity_save_layer { 1.0 } else { self.current_opacity };

        for batch in batches {
            match batch {
                UiPrimitiveBatch::Quads(quads) => {
                    for quad in *quads {
                        let w = quad.bounds[2] as f64;
                        let h = quad.bounds[3] as f64;
                        if w <= 0.0 || h <= 0.0 {
                            continue;
                        }
                        let m = quad.matrix();
                        if m != current_transform {
                            self.set_transform(m);
                            current_transform = m;
                        }
                        let clip = quad.local_clip();
                        if let Some(clip_rect) = clip {
                            self.push_clip(clip_rect);
                        }
                        let local_rect = Rect::new(quad.bounds[0] as f64, quad.bounds[1] as f64, w, h);
                        self.note_band_draw(local_rect);
                        let item_mask = self.item_band_mask(local_rect, m, force_all);
                        let rc = sk::Rect::from_xywh(quad.bounds[0], quad.bounds[1], quad.bounds[2], quad.bounds[3]);
                        let is_rounded = (quad.flags & UI_QUAD_IS_ROUNDED) != 0;
                        let rrect = is_rounded.then(|| {
                            let c = quad.corner_radii;
                            if c[0] == c[1] && c[1] == c[2] && c[2] == c[3] {
                                sk::RRect::new_rect_xy(rc, c[0], c[0])
                            } else {
                                sk::RRect::new_rect_radii(
                                    rc,
                                    &[
                                        sk::Vector::new(c[0], c[0]),
                                        sk::Vector::new(c[1], c[1]),
                                        sk::Vector::new(c[2], c[2]),
                                        sk::Vector::new(c[3], c[3]),
                                    ],
                                )
                            }
                        });

                        if (quad.flags & UI_QUAD_HAS_FILL) != 0 {
                            let c = rgba_f32_to_color(quad.fill_rgba);
                            let sk_color = sk::Color::from_argb(
                                (c.a as f64 * (quad.opacity as f64) * ctx_opacity) as u8,
                                c.r,
                                c.g,
                                c.b,
                            );
                            let wanted = SolidFillState { anti_alias, color: sk_color };
                            let known = self.fill_state.take();
                            let (mut paint, known) = match self.fill_paint.take() {
                                Some(paint) => (paint, known),
                                None => (sk::Paint::default(), None),
                            };
                            wanted.apply(&mut paint, known);
                            match (&rrect, item_mask) {
                                (Some(rr), Some(mask)) => self.canvas.for_each_draw_mask(mask, |canvas| {
                                    canvas.draw_rrect(rr, &paint);
                                }),
                                (Some(rr), None) => self.canvas.for_each_draw(force_all, |canvas| {
                                    canvas.draw_rrect(rr, &paint);
                                }),
                                (None, Some(mask)) => self.canvas.for_each_draw_mask(mask, |canvas| {
                                    canvas.draw_rect(rc, &paint);
                                }),
                                (None, None) => self.canvas.for_each_draw(force_all, |canvas| {
                                    canvas.draw_rect(rc, &paint);
                                }),
                            }
                            self.fill_paint = Some(paint);
                            self.fill_state = Some(wanted);
                        }

                        if (quad.flags & UI_QUAD_HAS_BORDER) != 0 && quad.border_width > 0.0 {
                            let c = rgba_f32_to_color(quad.border_rgba);
                            let sk_color = sk::Color::from_argb(
                                (c.a as f64 * (quad.opacity as f64) * ctx_opacity) as u8,
                                c.r,
                                c.g,
                                c.b,
                            );
                            let wanted = SolidStrokeState {
                                fill: SolidFillState { anti_alias, color: sk_color },
                                width: quad.border_width,
                                cap: sk::PaintCap::Butt,
                                join: sk::PaintJoin::Miter,
                                miter: 10.0,
                            };
                            let known = self.stroke_state.take();
                            let (mut paint, known) = match self.stroke_paint.take() {
                                Some(paint) => (paint, known),
                                None => (sk::Paint::default(), None),
                            };
                            wanted.fill.apply(&mut paint, known.map(|k| k.fill));
                            wanted.apply(&mut paint, known);
                            match (&rrect, item_mask) {
                                (Some(rr), Some(mask)) => self.canvas.for_each_draw_mask(mask, |canvas| {
                                    canvas.draw_rrect(rr, &paint);
                                }),
                                (Some(rr), None) => self.canvas.for_each_draw(force_all, |canvas| {
                                    canvas.draw_rrect(rr, &paint);
                                }),
                                (None, Some(mask)) => self.canvas.for_each_draw_mask(mask, |canvas| {
                                    canvas.draw_rect(rc, &paint);
                                }),
                                (None, None) => self.canvas.for_each_draw(force_all, |canvas| {
                                    canvas.draw_rect(rc, &paint);
                                }),
                            }
                            self.stroke_paint = Some(paint);
                            self.stroke_state = Some(wanted);
                        }

                        if clip.is_some() {
                            self.pop_clip();
                        }
                    }
                }
                UiPrimitiveBatch::Shadows(shadows) => {
                    for shadow in *shadows {
                        let m = shadow.matrix();
                        if m != current_transform {
                            self.set_transform(m);
                            current_transform = m;
                        }
                        let clip = shadow.local_clip();
                        if let Some(clip_rect) = clip {
                            self.push_clip(clip_rect);
                        }
                        let rect = Rect::new(
                            shadow.bounds[0] as f64,
                            shadow.bounds[1] as f64,
                            shadow.bounds[2] as f64,
                            shadow.bounds[3] as f64,
                        );
                        let inflate = (shadow.blur_radius.abs() + shadow.spread.abs()
                            + shadow.offset[0].abs().max(shadow.offset[1].abs())) as f64;
                        let saved_band_mask = self.override_item_band_mask(rect.inflate(inflate), m, force_all);
                        let rrect = if shadow.corner_radii.iter().any(|&r| r > 0.0) {
                            RoundedRect::new(
                                rect,
                                Vector::new(shadow.corner_radii[0] as f64, shadow.corner_radii[0] as f64),
                                Vector::new(shadow.corner_radii[1] as f64, shadow.corner_radii[1] as f64),
                                Vector::new(shadow.corner_radii[2] as f64, shadow.corner_radii[2] as f64),
                                Vector::new(shadow.corner_radii[3] as f64, shadow.corner_radii[3] as f64),
                            )
                        } else {
                            RoundedRect::from_rect(rect)
                        };
                        let box_shadow = BoxShadow {
                            offset_x: shadow.offset[0] as f64,
                            offset_y: shadow.offset[1] as f64,
                            blur: shadow.blur_radius as f64,
                            spread: shadow.spread as f64,
                            color: rgba_f32_to_color(shadow.color_rgba),
                            is_inset: shadow.is_inset.as_bool(),
                        };
                        let box_shadows = BoxShadows::new(box_shadow);
                        self.draw_rectangle(None, None, rrect, &box_shadows);
                        if let Some(prev) = saved_band_mask {
                            self.canvas.set_active_band_mask(prev);
                        }
                        if clip.is_some() {
                            self.pop_clip();
                        }
                    }
                }
                UiPrimitiveBatch::GlyphRuns { items, .. } => {
                    let effective_opts = effective_text_options(
                        self.text_options,
                        self.render_options,
                        self.disable_subpixel_text_rendering,
                        &self.text_rendering,
                    );
                    let render_options = self.render_options;
                    for item in *items {
                        let Some(foreground) = item.foreground else {
                            continue;
                        };
                        if item.transform != current_transform {
                            self.set_transform(item.transform);
                            current_transform = item.transform;
                        }
                        if let Some(clip_rect) = item.local_clip {
                            self.push_clip(clip_rect);
                        }
                        let run_bounds = item.glyph_run.bounds();
                        self.note_band_draw(run_bounds);
                        let glyph_run_impl = item
                            .glyph_run
                            .as_any()
                            .downcast_ref::<GlyphRunImpl>()
                            .unwrap_or_else(|| panic!("The glyph run was not created by the Skia backend"));
                        let paint_bounds = if foreground.as_solid_color_brush().is_some() {
                            Rect::default()
                        } else {
                            run_bounds
                        };
                        let paint_wrapper = self.create_fill(foreground, paint_bounds);
                        let baseline = item.glyph_run.baseline_origin();
                        if let Some(mask) = self.item_band_mask(run_bounds, item.transform, force_all) {
                            self.canvas.for_each_draw_mask(mask, |canvas| {
                                glyph_run_impl.draw(
                                    canvas,
                                    effective_opts,
                                    render_options,
                                    baseline,
                                    paint_wrapper.paint(),
                                );
                            });
                        } else {
                            self.canvas.for_each_draw(force_all, |canvas| {
                                glyph_run_impl.draw(
                                    canvas,
                                    effective_opts,
                                    render_options,
                                    baseline,
                                    paint_wrapper.paint(),
                                );
                            });
                        }
                        self.release_fill(paint_wrapper);
                        if item.local_clip.is_some() {
                            self.pop_clip();
                        }
                    }
                }
                UiPrimitiveBatch::Sprites { items, .. } => {
                    for item in *items {
                        if item.transform != current_transform {
                            self.set_transform(item.transform);
                            current_transform = item.transform;
                        }
                        if let Some(clip_rect) = item.local_clip {
                            self.push_clip(clip_rect);
                        }
                        let saved_band_mask =
                            self.override_item_band_mask(item.dest_rect, item.transform, force_all);
                        self.draw_bitmap(item.bitmap, item.opacity, item.source_rect, item.dest_rect);
                        if let Some(prev) = saved_band_mask {
                            self.canvas.set_active_band_mask(prev);
                        }
                        if item.local_clip.is_some() {
                            self.pop_clip();
                        }
                    }
                }
            }
        }

        if current_transform != saved_transform {
            self.set_transform(saved_transform);
        }
    }

    fn as_drawing_context_impl_with_effects(&mut self) -> Option<&mut dyn IDrawingContextImplWithEffects> {
        Some(self)
    }

    fn as_drawing_context_with_acrylic_like_support(
        &mut self,
    ) -> Option<&mut dyn IDrawingContextWithAcrylicLikeSupport> {
        Some(self)
    }

    fn as_drawing_context_impl_with_layer_effects(
        &mut self,
    ) -> Option<&mut dyn ferroui_base::platform::IDrawingContextImplWithLayerEffects> {
        Some(self)
    }

    #[cfg(feature = "media3d")]
    fn as_drawing_context_impl_with_scene_3d(
        &mut self,
    ) -> Option<&mut dyn ferroui_base::platform::IDrawingContextImplWithScene3D> {
        Some(self)
    }

    fn get_feature(&mut self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if feature_type == TypeId::of::<dyn ferroui_base::platform::IPartialPresentationFeature>() {
            let feature = self.session.as_ref()?.partial_presentation()?;
            return Some(Rc::new(feature));
        }

        if feature_type == TypeId::of::<dyn ISkiaApiLeaseFeature>() {
            let recorded_leases = match &self.canvas.source {
                CanvasSource::Recorder { leases: Some(leases), .. }
                | CanvasSource::BandedRecorders { leases: Some(leases), .. } => Some(leases.clone()),
                _ => None,
            };
            if let Some(leases) = recorded_leases {
                let transform = self.canvas.get().local_to_device();
                let feature: Rc<dyn ISkiaApiLeaseFeature> = Rc::new(RecordedLeaseFeature {
                    context_leased: self.leased.clone(),
                    leases,
                    transform,
                    gr_context: self.gr_context.clone(),
                    gpu: self.gpu.clone(),
                    current_opacity: self.current_opacity,
                });
                return Some(Rc::new(feature));
            }

            let surface = self.surface.clone()?;
            // A lease draws to the canvas of the surface directly, whenever
            // it is taken: the canvas follows the transform of the context
            // without delay from here on.
            self.canvas.set_eager();
            let feature: Rc<dyn ISkiaApiLeaseFeature> = Rc::new(SkiaLeaseFeature {
                context_leased: self.leased.clone(),
                surface,
                gr_context: self.gr_context.clone(),
                gpu: self.gpu.clone(),
                current_opacity: self.current_opacity,
            });
            return Some(Rc::new(feature));
        }

        None
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn dispose(&mut self) {
        if self.disposed {
            return;
        }
        self.check_lease();
        self.disposed = true;

        // Before the disposables, which may read the surface.
        self.canvas.finish_transform();

        // Return leased paints.
        for paint in [self.stroke_paint.take(), self.fill_paint.take(), self.box_shadow_paint.take()]
            .into_iter()
            .flatten()
        {
            SkPaintCache::return_reset(paint);
        }

        self.gr_context = None;

        if let Some(frame_end) = self.frame_end.take() {
            frame_end.run();
        }
        for disposable in std::mem::take(&mut self.disposables) {
            disposable();
        }

        match std::mem::replace(&mut self.canvas.source, CanvasSource::Finished) {
            CanvasSource::Recorder { mut recorder, on_finished, leases } => {
                // What the last lease drew is still to be drawn into the recording.
                if let (Some(leases), Some(canvas)) = (&leases, recorder.recording_canvas()) {
                    leases.draw_pending(canvas);
                }
                on_finished(recorder.finish_recording_as_picture(None));
                recycle_picture_recorder(recorder);
            }
            CanvasSource::BandedRecorders { mut recorders, any_narrowed, on_finished, leases, .. } => {
                if let Some(leases) = &leases {
                    leases.draw_pending_all(&mut recorders);
                }
                let mut pictures = Vec::with_capacity(recorders.len());
                for mut recorder in recorders.drain(..) {
                    pictures.push(recorder.finish_recording_as_picture(None));
                    recycle_picture_recorder(recorder);
                }
                on_finished(pictures, any_narrowed);
            }
            CanvasSource::Surface(_) | CanvasSource::Finished => {}
        }
    }
}

/// How many ended picture recorders a thread keeps for the next recordings
/// (up to 8 banded recorders + 2 spare).
const KEPT_PICTURE_RECORDERS: usize = 10;

ferroui_base::ferro_thread_local! {
    static PICTURE_RECORDERS: RefCell<Vec<sk::PictureRecorder>> = const { RefCell::new(Vec::new()) };
}

/// A picture recorder for a new recording: one an ended recording left (`recycle_picture_recorder`),
/// or a new one. A frame that records its drawing allocates no recorder then.
// Only the surface of a pipelined frame layer takes them (Graphite on Metal/Vulkan).
#[cfg_attr(not(any(all(target_vendor = "apple", not(ferro_skia_apple_ganesh)), feature = "graphite-vulkan")), allow(dead_code))]
pub(crate) fn take_picture_recorder() -> sk::PictureRecorder {
    PICTURE_RECORDERS.with(|recorders| recorders.borrow_mut().pop()).unwrap_or_else(sk::PictureRecorder::new)
}

/// Keeps the recorder of an ended recording for a later one, up to [`KEPT_PICTURE_RECORDERS`].
fn recycle_picture_recorder(recorder: sk::PictureRecorder) {
    PICTURE_RECORDERS.with(|recorders| {
        let mut recorders = recorders.borrow_mut();
        if recorders.len() < KEPT_PICTURE_RECORDERS {
            recorders.push(recorder);
        }
    });
}

/// 3D scenes: on Graphite drawn by the Metal executor, elsewhere the CPU reference drawn as an image
/// (`scene3d.rs`, #608).
#[cfg(feature = "media3d")]
impl ferroui_base::platform::IDrawingContextImplWithScene3D for DrawingContextImpl {
    fn draw_scene_3d(&mut self, frame: &ferroui_base::rendering::scene3d::Scene3DFrame) -> bool {
        self.check_lease();
        let mut device = self.transform();
        if let Some(post_transform) = self.post_transform {
            device *= post_transform;
        }
        let antialiased = self.render_options.edge_mode != EdgeMode::Aliased;
        let opacity = self.current_opacity;
        let gr_context = self.gr_context.clone();
        let gpu = self.gpu.clone();
        let force_all = !self.effect_stack.is_empty();
        let mut drew = false;
        self.canvas.for_each_draw(force_all, |canvas| {
            drew |= crate::scene3d::draw_scene_3d(
                canvas,
                gr_context.as_ref(),
                gpu.as_ref(),
                device,
                opacity,
                antialiased,
                frame,
            );
        });
        drew
    }
}

impl IDrawingContextImplWithEffects for DrawingContextImpl {
    fn push_effect(&mut self, clip_rect: Option<Rect>, effect: &dyn IEffect) {
        self.check_lease();
        // A runtime shader effect (#455, E4).
        if let Some(custom) = effect.as_custom_effect() {
            if let Some(pushed) = self.try_push_shader_effect(clip_rect, custom) {
                self.effect_stack.push(pushed);
                return;
            }
        }
        self.effect_stack.push(PushedEffect::Layer);
        let filter = self.create_effect(effect);
        let mut paint = SkPaintCache::get();
        paint.set_image_filter(filter);
        self.note_image_filter();

        match clip_rect {
            Some(clip_rect) => {
                let bounds = to_sk_rect(clip_rect);
                self.canvas.for_each_state(|canvas| {
                    canvas.save_layer(&SaveLayerRec::default().bounds(&bounds).paint(&paint));
                });
            }
            None => {
                self.canvas.for_each_state(|canvas| {
                    canvas.save_layer(&SaveLayerRec::default().paint(&paint));
                });
            }
        }

        SkPaintCache::return_reset(paint);
    }

    fn pop_effect(&mut self) {
        self.check_lease();
        match self.effect_stack.pop() {
            Some(PushedEffect::Shader { inherited_opacity }) => {
                // The layer, through the runtime shader image filter, then
                // the save of the matrix and the clip of the layer.
                self.restore_canvas();
                self.restore_canvas();
                self.current_opacity = inherited_opacity;
            }
            Some(PushedEffect::Overlay { shader, blender, to_device, bounds, inherited_opacity }) => {
                // The overlay over the content, in the coordinates of the
                // layer, blended with the content only (masked by it when
                // its description says so, #580).
                let mut paint = SkPaintCache::get();
                paint.set_shader(shader);
                paint.set_blender(blender);
                self.canvas.for_each_state(|canvas| {
                    canvas.set_matrix(&to_device);
                    canvas.draw_rect(bounds, &paint);
                });
                SkPaintCache::return_reset(paint);
                self.restore_canvas();
                self.restore_canvas();
                self.current_opacity = inherited_opacity;
            }
            Some(PushedEffect::Layer) | None => self.restore_canvas(),
        }
    }
}

/// An effect that is pushed (`push_effect`).
enum PushedEffect {
    /// A save layer, with the image filter of the effect or without one.
    Layer,
    /// A content-sampling shader effect (#455, E4): a save of the canvas
    /// under the matrix of the layer, and the save layer with the runtime
    /// shader image filter; the opacity in effect when it was pushed.
    Shader { inherited_opacity: f64 },
    /// An overlay shader effect: a save of the canvas and the save layer of
    /// the content; the shader of the overlay with its uniforms and its
    /// blender (the blend mode, or the masked blender of #580), drawn over
    /// `bounds` under `to_device` when it is popped; the opacity in effect
    /// when it was pushed.
    Overlay {
        shader: sk::Shader,
        blender: sk::Blender,
        to_device: sk::M44,
        bounds: sk::Rect,
        inherited_opacity: f64,
    },
}

/// The layers of the effects of WinUI's composition: a save layer whose
/// paint has the blend mode, or a colour filter of the matrix.
impl ferroui_base::platform::IDrawingContextImplWithLayerEffects for DrawingContextImpl {
    fn push_blend_layer(&mut self, bounds: Rect, mode: ferroui_base::media::imaging::BitmapBlendingMode) {
        self.check_lease();
        let mut paint = SkPaintCache::get();
        paint.set_blend_mode(crate::skia_sharp_extensions::to_sk_blend_mode(mode));
        let bounds = to_sk_rect(bounds);
        self.canvas.for_each_state(|canvas| {
            canvas.save_layer(&SaveLayerRec::default().bounds(&bounds).paint(&paint));
        });
        SkPaintCache::return_reset(paint);
    }

    fn pop_blend_layer(&mut self) {
        self.check_lease();
        self.restore_canvas();
    }

    fn push_color_matrix_layer(
        &mut self,
        bounds: Rect,
        matrix: &ferroui_base::media::ColorMatrix,
        alpha_mode: ferroui_base::media::ColorMatrixAlphaMode,
    ) {
        self.check_lease();
        let mut paint = SkPaintCache::get();
        paint.set_color_filter(color_matrix_filter(matrix, alpha_mode));
        let bounds = to_sk_rect(bounds);
        self.canvas.for_each_state(|canvas| {
            canvas.save();
            // A colour matrix can make transparent pixels visible: nothing
            // outside the bounds is kept.
            canvas.clip_rect(bounds, sk::ClipOp::Intersect, false);
            canvas.save_layer(&SaveLayerRec::default().bounds(&bounds).paint(&paint));
        });
        SkPaintCache::return_reset(paint);
    }

    fn pop_color_matrix_layer(&mut self) {
        self.check_lease();
        self.restore_canvas();
        self.restore_canvas();
    }

    fn push_multiply_layer(&mut self, bounds: Rect, factors: &ferroui_base::platform::MultiplyLayerFactors) {
        self.check_lease();
        let (width, height) = (factors.size.width.max(1), factors.size.height.max(1));
        let info = sk::ImageInfo::new((width, height), sk::ColorType::RGBA8888, sk::AlphaType::Premul, None);
        // An image of pixels: uploaded to the GPU when drawn.
        crate::composition_effects::note_pixel_image();
        let image = sk::images::raster_from_data(&info, sk::Data::new_copy(&factors.rgba), width as usize * 4);
        let bounds = to_sk_rect(bounds);
        let scaled = factors.scale > 1.0;
        let scaled_paint = scaled.then(|| {
            let scale = factors.scale;
            let matrix = ferroui_base::media::ColorMatrix::scale_and_offset([scale, scale, scale, 1.0], [0.0; 4]);
            let mut paint = SkPaintCache::get();
            paint.set_color_filter(color_matrix_filter(&matrix, ferroui_base::media::ColorMatrixAlphaMode::Premultiplied));
            paint
        });
        self.canvas.for_each_state(|canvas| {
            canvas.save();
            // Nothing outside the bounds is kept.
            canvas.clip_rect(bounds, sk::ClipOp::Intersect, false);
            if let Some(paint) = &scaled_paint {
                canvas.save_layer(&SaveLayerRec::default().bounds(&bounds).paint(paint));
            }
            canvas.save_layer(&SaveLayerRec::default().bounds(&bounds));
        });
        if let Some(paint) = scaled_paint {
            SkPaintCache::return_reset(paint);
        }
        // No image of the factors: the content is drawn unchanged.
        self.multiply_stack.push(MultiplyLayer::Factors { image, bounds, scaled });
    }

    fn pop_multiply_layer(&mut self) {
        self.check_lease();
        let Some(layer) = self.multiply_stack.pop() else { panic!("The multiply layer stack is empty") };
        match layer {
            MultiplyLayer::Factors { image, bounds, scaled } => {
                if let Some(image) = image {
                    // `Modulate`: each premultiplied channel of the layer
                    // times the opaque factor image; the alpha of the layer
                    // is kept.
                    let mut paint = SkPaintCache::get();
                    paint.set_blend_mode(sk::BlendMode::Modulate);
                    let sampling = sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None);
                    let image = crate::gpu::drawable_image(self.gr_context.as_deref(), image, false);
                    self.canvas.for_each_state(|canvas| {
                        canvas.draw_image_rect_with_sampling_options(&image, None, bounds, sampling, &paint);
                    });
                    SkPaintCache::return_reset(paint);
                }
                self.restore_canvas();
                if scaled {
                    self.restore_canvas();
                }
                self.restore_canvas();
            }
            MultiplyLayer::Lighting { shader, blender, bounds } => {
                // The factors evaluated per pixel by the lighting shader,
                // multiplied into the layer by the blender.
                let mut paint = SkPaintCache::get();
                paint.set_shader(shader);
                paint.set_blender(blender);
                self.canvas.for_each_state(|canvas| {
                    canvas.draw_rect(bounds, &paint);
                });
                SkPaintCache::return_reset(paint);
                self.restore_canvas();
                self.restore_canvas();
            }
        }
    }

    /// A save layer whose paint has Skia's matrix convolution: the kernel
    /// turned by half a turn (Skia correlates, SVG and Direct2D convolve),
    /// the bias on Skia's scale of 0 to 255; the hard edges are a crop of
    /// the layer to the bounds that repeats its edge pixels.
    fn push_convolve_matrix_layer(&mut self, bounds: Rect, convolution: &ferroui_base::media::ConvolveMatrix) {
        self.check_lease();
        let kernel = convolution.correlation_kernel();
        let (target_x, target_y) = convolution.target();
        let size = sk::ISize::new(convolution.kernel_width as i32, convolution.kernel_height as i32);
        let bounds = to_sk_rect(bounds);
        let (tile_mode, crop) = if convolution.clamp_edges {
            (sk::TileMode::Clamp, sk::image_filters::CropRect::from(bounds))
        } else {
            (sk::TileMode::Decal, sk::image_filters::CropRect::NO_CROP_RECT)
        };
        let filter = if (size.width * size.height) as usize == kernel.len() {
            sk::image_filters::matrix_convolution(
                size,
                &kernel,
                convolution.gain(),
                convolution.bias * 255.0,
                sk::IPoint::new(target_x as i32, target_y as i32),
                tile_mode,
                !convolution.preserve_alpha,
                None,
                crop,
            )
        } else {
            None
        };
        let mut paint = SkPaintCache::get();
        paint.set_image_filter(filter);
        self.note_image_filter();
        self.canvas.for_each_state(|canvas| {
            canvas.save();
            // Nothing outside the bounds is kept.
            canvas.clip_rect(bounds, sk::ClipOp::Intersect, false);
            canvas.save_layer(&SaveLayerRec::default().bounds(&bounds).paint(&paint));
        });
        SkPaintCache::return_reset(paint);
    }

    fn pop_convolve_matrix_layer(&mut self) {
        self.check_lease();
        self.restore_canvas();
        self.restore_canvas();
    }

    fn draw_lighting(&mut self, rect: Rect, lighting: &ferroui_base::platform::LightingParameters) -> bool {
        self.check_lease();
        let Some(shader) =
            crate::composition_effects::lighting_shader(lighting, crate::composition_effects::LightingOutput::Light)
        else {
            return false;
        };
        // As a bitmap of the light map would be drawn.
        let mut paint = SkPaintCache::get();
        paint.set_shader(shader);
        paint.set_alpha((255.0 * self.current_opacity) as u8);
        paint.set_blend_mode(to_sk_blend_mode(self.render_options.bitmap_blending_mode));
        paint.set_anti_alias(self.render_options.edge_mode != EdgeMode::Aliased);
        let force_all = !self.effect_stack.is_empty();
        let rc = to_sk_rect(rect);
        self.canvas.for_each_draw(force_all, |canvas| {
            canvas.draw_rect(rc, &paint);
        });
        SkPaintCache::return_reset(paint);
        true
    }

    fn push_lighting_multiply_layer(&mut self, bounds: Rect, lighting: &ferroui_base::platform::LightingParameters) -> bool {
        self.check_lease();
        if !self.destination_reads_supported() {
            return false;
        }
        let Some(shader) =
            crate::composition_effects::lighting_shader(lighting, crate::composition_effects::LightingOutput::Factors)
        else {
            return false;
        };
        let Some(blender) = crate::composition_effects::light_multiply_blender() else { return false };
        let bounds = to_sk_rect(bounds);
        self.canvas.for_each_state(|canvas| {
            canvas.save();
            // Nothing outside the bounds is kept.
            canvas.clip_rect(bounds, sk::ClipOp::Intersect, false);
            canvas.save_layer(&SaveLayerRec::default().bounds(&bounds));
        });
        self.multiply_stack.push(MultiplyLayer::Lighting { shader, blender, bounds });
        true
    }

    fn push_pixel_operation(&mut self, bounds: Rect, operation: &ferroui_base::platform::PixelOperation) -> bool {
        self.check_lease();
        if !self.destination_reads_supported() {
            return false;
        }
        // Every program the operation needs, before anything is pushed.
        let Some(programs) = crate::composition_effects::pixel_operation_programs(operation) else { return false };
        let bounds = to_sk_rect(bounds);
        // The result is composed as a bitmap of it would be drawn: with the
        // opacity and the bitmap blending mode in effect; the sources are
        // drawn with full opacity.
        let inherited_opacity = self.current_opacity;
        let mut paint = SkPaintCache::get();
        paint.set_alpha((255.0 * inherited_opacity) as u8);
        paint.set_blend_mode(to_sk_blend_mode(self.render_options.bitmap_blending_mode));
        self.canvas.for_each_state(|canvas| {
            canvas.save();
            // Nothing outside the bounds is kept (an offset of the arithmetic
            // composite would show everywhere else).
            canvas.clip_rect(bounds, sk::ClipOp::Intersect, true);
            canvas.save_layer(&SaveLayerRec::default().bounds(&bounds).paint(&paint));
        });
        SkPaintCache::return_reset(paint);
        self.current_opacity = 1.0;
        self.pixel_operation_stack.push(PixelOperationLayer { programs, bounds, source_open: false, inherited_opacity });
        true
    }

    fn next_pixel_operation_source(&mut self) {
        self.check_lease();
        self.close_pixel_operation_source();
        let Some(layer) = self.pixel_operation_stack.last_mut() else { panic!("The pixel operation stack is empty") };
        // The next source in a layer of its own, composed onto the sources
        // before it by the blender.
        let mut paint = SkPaintCache::get();
        if let crate::composition_effects::PixelOperationPrograms::Blender(blender) = &layer.programs {
            paint.set_blender(blender.clone());
        }
        let bounds = layer.bounds;
        layer.source_open = true;
        self.canvas.for_each_state(|canvas| {
            canvas.save_layer(&SaveLayerRec::default().bounds(&bounds).paint(&paint));
        });
        SkPaintCache::return_reset(paint);
    }

    fn pop_pixel_operation(&mut self) {
        self.check_lease();
        self.close_pixel_operation_source();
        let Some(layer) = self.pixel_operation_stack.pop() else { panic!("The pixel operation stack is empty") };
        self.restore_canvas();
        self.restore_canvas();
        self.current_opacity = layer.inherited_opacity;
    }
}

/// A multiply layer that is pushed.
enum MultiplyLayer {
    /// Of an image of factors (sampled on the CPU): the image, the bounds,
    /// and whether a scaling layer is under it.
    Factors { image: Option<sk::Image>, bounds: sk::Rect, scaled: bool },
    /// Of the lighting shader: the shader of the factors and the blender
    /// that multiplies by them.
    Lighting { shader: sk::Shader, blender: sk::Blender, bounds: sk::Rect },
}

/// A pixel operation that is pushed.
struct PixelOperationLayer {
    programs: crate::composition_effects::PixelOperationPrograms,
    bounds: sk::Rect,
    /// Whether the layer of a next source is open.
    source_open: bool,
    /// The opacity in effect when it was pushed, restored when it is popped.
    inherited_opacity: f64,
}

ferroui_base::ferro_thread_local! {
    /// Whether the clips of rounded rectangles are coverage shaders on
    /// raster surfaces too (the tests compare them with Skia's clips).
    static COVERAGE_CLIPS_ON_RASTER: Cell<bool> = Cell::new(false);
    /// How many clips of rounded rectangles were coverage shaders, and how
    /// many were handed to a GPU surface's clip stack under a transform, with
    /// radii or with other rounded clips it cannot apply analytically (the
    /// clips Ganesh draws as a software mask, rasterized on the CPU and
    /// uploaded).
    static ROUNDED_CLIPS: Cell<(u64, u64)> = Cell::new((0, 0));
}

/// Makes the clips of rounded rectangles coverage shaders on raster
/// surfaces too; returns the previous setting.
#[allow(dead_code)]
pub(crate) fn set_coverage_clips_on_raster(value: bool) -> bool {
    COVERAGE_CLIPS_ON_RASTER.with(|cell| cell.replace(value))
}

/// The clips of rounded rectangles of this thread: (coverage shaders,
/// clips a GPU surface would draw as software masks).
#[allow(dead_code)]
pub(crate) fn rounded_clip_counts() -> (u64, u64) {
    ROUNDED_CLIPS.with(Cell::get)
}

impl DrawingContextImpl {
    /// Computes the per-item Y-strip band mask (`#1364`) when recording into
    /// [`CanvasSource::BandedRecorders`], returning `None` when unbanded or when `force_all`.
    #[inline]
    fn item_band_mask(&self, local_rect: Rect, item_transform: Matrix, force_all: bool) -> Option<u8> {
        if force_all {
            return None;
        }
        let bands = self.canvas.band_y_bounds()?;
        let mut device = item_transform;
        if let Some(post_transform) = self.post_transform {
            device *= post_transform;
        }
        let world = local_rect.transform_to_aabb(device);
        let ltrb = ferroui_base::platform::LtrbRect::new(
            world.x,
            world.y,
            world.x + world.width,
            world.y + world.height,
        );
        Some(ferroui_base::rendering::composition::server::compute_band_mask(ltrb, bands))
    }

    /// Temporarily overrides `active_mask` on [`CanvasSource::BandedRecorders`] for a batched
    /// item delegated to `draw_rectangle`/`draw_bitmap`, returning the previous mask to restore.
    #[inline]
    fn override_item_band_mask(&mut self, local_rect: Rect, item_transform: Matrix, force_all: bool) -> Option<u8> {
        let mask = self.item_band_mask(local_rect, item_transform, force_all)?;
        if let CanvasSource::BandedRecorders { recorders, active_mask, any_narrowed, .. } = &mut self.canvas.source {
            let full_mask = ((1u16 << recorders.len().min(8)) - 1) as u8;
            if (mask & full_mask) != full_mask {
                *any_narrowed = true;
            }
            let prev = *active_mask;
            *active_mask = mask;
            return Some(prev);
        }
        None
    }

    /// Clips to `rrect` (anti-aliased) with `op`.
    ///
    /// Ganesh applies a rounded rectangle of its clip stack analytically
    /// only in device space and only for the radii its effects take, at most
    /// four elements a draw, and it merges the elements of the stack: two
    /// rounded clips that share an edge (a card and the picture in it)
    /// become one rounded rectangle with different corners, which no effect
    /// takes. Any of those is a software mask on a target without MSAA,
    /// rasterized on the CPU and uploaded as an A8 texture each time the
    /// clip moves on the device (Graphite similarly rasterizes such clips
    /// into an atlas). So on a GPU surface a rounded clip is an element of
    /// the clip stack only when it is upright, its radii are not complex,
    /// and no other rounded element is in the stack; otherwise it is a clip
    /// shader, the coverage of the rounded rectangle evaluated per pixel
    /// (`composition_effects::rounded_rect_coverage`), which is not merged
    /// and has no limit. A clip shader makes the programs of the draws under
    /// it programs of their own, so the single upright clips, the common
    /// case, stay elements. The raster backend keeps Skia's clip, the
    /// reference.
    fn clip_rounded_rect(&mut self, rrect: &sk::RRect, op: sk::ClipOp) {
        let (level, matrix) = {
            let canvas = self.canvas.get();
            (canvas.save_count(), canvas.local_to_device_as_3x3())
        };
        self.rounded_clip_elements.retain(|saved| *saved <= level);
        let rounded = !matches!(rrect.get_type(), sk::rrect::Type::Empty | sk::rrect::Type::Rect);
        let element = matrix.rect_stays_rect()
            && rrect.get_type() != sk::rrect::Type::Complex
            && self.rounded_clip_elements.is_empty();
        let gpu = self.gr_context.is_some();
        if rounded && !element && (gpu || COVERAGE_CLIPS_ON_RASTER.with(Cell::get)) {
            if let Some(shader) = crate::composition_effects::rounded_rect_coverage(rrect, &matrix) {
                self.canvas.for_each_state(|canvas| {
                    canvas.clip_shader(shader.clone(), op);
                });
                ROUNDED_CLIPS.with(|counts| counts.set((counts.get().0 + 1, counts.get().1)));
                return;
            }
            if gpu {
                ROUNDED_CLIPS.with(|counts| counts.set((counts.get().0, counts.get().1 + 1)));
            }
        }
        self.canvas.for_each_state(|canvas| {
            canvas.clip_rrect(rrect, op, true);
        });
        if rounded {
            self.rounded_clip_elements.push(level);
        }
    }

    /// How many stages [`prewarm_runtime_effects_stage`](Self::prewarm_runtime_effects_stage) has.
    pub(crate) const PREWARM_STAGES: usize = 7;

    /// Makes the GPU programs of the runtime effects before an interactive
    /// frame needs them: every stage of
    /// [`prewarm_runtime_effects_stage`](Self::prewarm_runtime_effects_stage)
    /// at once. Returns how many SkSL programs compiled.
    /// Whether a shader of this context may read its destination: the runtime blenders of the
    /// multiply layer of the lights and of the pixel operations. Not on a GPU surface of the iOS
    /// simulator: Skia turns framebuffer fetch on for the Apple GPU family the simulator's Metal
    /// device reports, the simulator's Metal compiler rejects it ("reading from a rendertarget is
    /// not supported"), and Graphite then fails on the pipeline it could not make. There the
    /// compositor draws these effects with its CPU path, as the drawing contexts without the
    /// capability do (docs/porting/gpu-rendering.md).
    fn destination_reads_supported(&self) -> bool {
        !(cfg!(all(target_os = "ios", target_abi = "sim")) && self.gpu.is_some())
    }

    pub(crate) fn prewarm_runtime_effects(&mut self) -> usize {
        let compiled = crate::composition_effects::compile_all();
        if compiled == 0 {
            return 0;
        }
        for stage in 0..Self::PREWARM_STAGES {
            self.prewarm_runtime_effects_stage(stage);
        }
        compiled
    }

    /// One stage of the prewarm of the runtime effects (caller compiles the
    /// SkSL programs once via `composition_effects::compile_all()`): draws one
    /// effect, in the forms the drawing context draws it, into the top left 4
    /// by 4 device pixels of the target, cleared to transparent afterwards.
    /// The stages are the lighting, the multiply layer of the lights, a
    /// coverage clip (a rounded clip inside another) over a fill, a rounded
    /// fill, a circle and an image, and each pixel operation. A GPU render
    /// target runs them all with its second frame
    /// (`skia_gpu_render_target::prewarm_frame`).
    fn prewarm_runtime_effects_stage(&mut self, stage: usize) {
        use ferroui_base::media::immutable::ImmutableSolidColorBrush;
        use ferroui_base::platform::{IDrawingContextImplWithLayerEffects, LightingParameters, PixelOperation, PositionedLight};
        use ferroui_base::rendering::composition::effects::BlendEffectMode;
        use ferroui_base::rendering::composition::server::{LightAttenuation, LightColor, LightSource, LightingMaterial};

        self.check_lease();
        if stage >= Self::PREWARM_STAGES {
            return;
        }
        let saved_opacity = std::mem::replace(&mut self.current_opacity, 1.0);
        let corner = sk::Rect::from_wh(4.0, 4.0);
        self.canvas.get().save();
        self.canvas.get().reset_matrix();
        self.canvas.get().clip_rect(corner, sk::ClipOp::Intersect, false);

        let pixel = Rect::new(0.0, 0.0, 1.0, 1.0);
        let brush = ImmutableSolidColorBrush::new(Color::from_rgb(255, 255, 255));
        let lighting = LightingParameters {
            constant: LightColor::new(0.1, 0.1, 0.1),
            lights: vec![PositionedLight {
                source: LightSource::Point {
                    color: LightColor::WHITE,
                    position: ferroui_base::Vector3D::new(0.5, 0.5, 10.0),
                    attenuation: LightAttenuation::NONE,
                },
                to_light_space: Matrix::IDENTITY,
            }],
            material: LightingMaterial { ambient: 1.0, diffuse: 1.0, specular: 0.5, shine: 16.0 },
        };
        let grid = Rect::new(0.0, 0.0, 4.0, 4.0);
        let operation = |stage: usize| match stage {
            3 => PixelOperation::Blend { mode: BlendEffectMode::Subtract, noise_grid: grid, noise_size: ferroui_base::PixelSize::new(4, 4) },
            4 => PixelOperation::Blend { mode: BlendEffectMode::Dissolve, noise_grid: grid, noise_size: ferroui_base::PixelSize::new(4, 4) },
            5 => PixelOperation::Arithmetic { k: [0.5, 0.5, 0.5, 0.0] },
            _ => PixelOperation::MaskInvert,
        };
        match stage {
            0 => {
                self.draw_lighting(pixel, &lighting);
            }
            1 => {
                if self.push_lighting_multiply_layer(pixel, &lighting) {
                    self.draw_rectangle(Some(&brush), None, RoundedRect::from_rect(pixel), &BoxShadows::default());
                    self.pop_multiply_layer();
                }
            }
            2 => {
                // A rounded clip inside another: the inner one is a coverage
                // shader.
                let rounded = RoundedRect::from_radius(Rect::new(0.0, 0.0, 4.0, 4.0), 1.0);
                self.push_clip_rounded(rounded);
                self.push_clip_rounded(rounded);
                self.draw_rectangle(Some(&brush), None, RoundedRect::from_rect(pixel), &BoxShadows::default());
                self.draw_rectangle(
                    Some(&brush),
                    None,
                    RoundedRect::from_radius(Rect::new(0.0, 0.0, 2.0, 2.0), 0.5),
                    &BoxShadows::default(),
                );
                // A circle and an image, sampled as the bitmaps of the
                // drawing context are.
                let mut paint = SkPaintCache::get();
                paint.set_anti_alias(true);
                paint.set_color(sk::Color::WHITE);
                self.canvas.get().draw_circle((1.0, 1.0), 1.0, &paint);
                let info = sk::ImageInfo::new((2, 2), sk::ColorType::RGBA8888, sk::AlphaType::Premul, None);
                if let Some(image) = sk::images::raster_from_data(&info, sk::Data::new_copy(&[255u8; 16]), 8) {
                    let image = crate::gpu::drawable_image(self.gr_context.as_deref(), image, false);
                    for filter in [sk::FilterMode::Nearest, sk::FilterMode::Linear] {
                        let sampling = sk::SamplingOptions::new(filter, sk::MipmapMode::None);
                        self.canvas.get().draw_image_rect_with_sampling_options(
                            &image,
                            None,
                            sk::Rect::from_wh(2.0, 2.0),
                            sampling,
                            &paint,
                        );
                    }
                }
                SkPaintCache::return_reset(paint);
                self.pop_clip();
                self.pop_clip();
            }
            _ => {
                if self.push_pixel_operation(pixel, &operation(stage)) {
                    self.draw_rectangle(Some(&brush), None, RoundedRect::from_rect(pixel), &BoxShadows::default());
                    self.next_pixel_operation_source();
                    self.draw_rectangle(Some(&brush), None, RoundedRect::from_rect(pixel), &BoxShadows::default());
                    self.pop_pixel_operation();
                }
            }
        }

        // What the stage drew goes; the frame goes on from what was there.
        self.canvas.get().clear(sk::Color::TRANSPARENT);
        // The transform of the context is read back from the canvas.
        self.restore_canvas();
        self.current_opacity = saved_opacity;
    }

    /// Composes the layer of the latest next source of a pixel operation,
    /// if one is open.
    fn close_pixel_operation_source(&mut self) {
        let Some(layer) = self.pixel_operation_stack.last_mut() else { return };
        if !std::mem::replace(&mut layer.source_open, false) {
            return;
        }
        if let crate::composition_effects::PixelOperationPrograms::Dissolve { noise, select } = &layer.programs {
            // What the noise keeps of the foreground, opaque; the rest is
            // cleared, so the background shows there.
            let mut paint = SkPaintCache::get();
            paint.set_shader(noise.clone());
            paint.set_blender(select.clone());
            let bounds = layer.bounds;
            self.canvas.for_each_state(|canvas| {
                canvas.draw_rect(bounds, &paint);
            });
            SkPaintCache::return_reset(paint);
        }
        self.restore_canvas();
    }
}

impl IDrawingContextWithAcrylicLikeSupport for DrawingContextImpl {
    fn draw_rectangle_with_material(&mut self, material: &dyn IExperimentalAcrylicMaterial, rect: RoundedRect) {
        if rect.rect.height <= 0.0 || rect.rect.width <= 0.0 {
            return;
        }
        self.check_lease();

        let rc = to_sk_rect(rect.rect);

        // The kept fill paint may carry the colour of a solid fill.
        self.fill_state = None;
        let paint = self.fill_paint.take().map(reset_paint).unwrap_or_default();
        let fill = self.create_acrylic_paint(paint, material);
        let force_all = !self.effect_stack.is_empty();

        if rect.is_rounded() {
            let rr = sk_round_rect(&rc, &rect);
            self.canvas.for_each_draw(force_all, |canvas| {
                canvas.draw_rrect(rr, fill.paint());
            });
        } else {
            self.canvas.for_each_draw(force_all, |canvas| {
                canvas.draw_rect(rc, fill.paint());
            });
        }

        self.release_fill(fill);
    }
}

/// The colour filter of a colour matrix. Skia's matrix filter works on
/// unpremultiplied colours, as the straight alpha mode does; the
/// premultiplied mode is a runtime colour filter, whose input is
/// premultiplied.
fn color_matrix_filter(
    matrix: &ferroui_base::media::ColorMatrix,
    alpha_mode: ferroui_base::media::ColorMatrixAlphaMode,
) -> sk::ColorFilter {
    use ferroui_base::media::ColorMatrixAlphaMode;
    if alpha_mode == ColorMatrixAlphaMode::Premultiplied {
        return sk::color_filters::matrix_row_major(&matrix.to_row_major_4x5(), None);
    }
    ferroui_base::ferro_thread_local! {
        static PREMULTIPLIED_MATRIX: Option<sk::RuntimeEffect> = sk::RuntimeEffect::make_for_color_filter(
            "uniform float4 r0; uniform float4 r1; uniform float4 r2; uniform float4 r3; uniform float4 r4;\n\
             half4 main(half4 c) {\n\
                 float4 o = clamp(float4(c.r) * r0 + float4(c.g) * r1 + float4(c.b) * r2 + float4(c.a) * r3 + r4, 0.0, 1.0);\n\
                 return half4(min(o.rgb, float3(o.a)), o.a);\n\
             }",
            None,
        )
        .ok();
    }
    let mut uniforms = Vec::with_capacity(80);
    for row in matrix.rows {
        for value in row {
            uniforms.extend_from_slice(&value.to_ne_bytes());
        }
    }
    PREMULTIPLIED_MATRIX
        .with(|effect| effect.as_ref().and_then(|effect| effect.make_color_filter(sk::Data::new_copy(&uniforms), None)))
        // Without runtime effects the matrix is applied to straight colours.
        .unwrap_or_else(|| sk::color_filters::matrix_row_major(&matrix.to_row_major_4x5(), None))
}

/// The number of gradient stops a gradient brush is configured with on the stack; more take the heap.
const GRADIENT_STOPS_ON_STACK: usize = 16;
type GradientColors = smallvec::SmallVec<[sk::Color4f; GRADIENT_STOPS_ON_STACK]>;
type GradientOffsets = smallvec::SmallVec<[f32; GRADIENT_STOPS_ON_STACK]>;

/// The values `draw_bitmap` sets on its paint, which has no others: the image draws only read it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ImagePaintState {
    color: sk::Color,
    blend_mode: sk::BlendMode,
    anti_alias: bool,
}

impl ImagePaintState {
    /// Sets the values on `paint` whose values are `known` (none known: every value).
    fn apply(self, paint: &mut sk::Paint, known: Option<Self>) {
        if known.map(|known| known.color) != Some(self.color) {
            paint.set_color(self.color);
        }
        if known.map(|known| known.blend_mode) != Some(self.blend_mode) {
            paint.set_blend_mode(self.blend_mode);
        }
        if known.map(|known| known.anti_alias) != Some(self.anti_alias) {
            paint.set_anti_alias(self.anti_alias);
        }
    }
}

/// What the end of a frame does when its drawing context is disposed, before the disposables: typed, so that the
/// drawing context of a frame needs no boxed closure and no vector of them.
pub(crate) enum FrameEnd {
    /// A frame of a [`SurfaceRenderTarget`]: its version goes up, a surface the frame was drawn on directly
    /// (not recorded) is told the frame ended, and standalone offscreen GPU targets flush their context so
    /// retired upload textures are reclaimed immediately after each frame.
    Surface {
        version: Rc<Cell<i32>>,
        drawn: Option<Rc<dyn crate::gpu::ISkiaSurface>>,
        flush_gpu: Option<Rc<dyn ISkiaGpu>>,
    },
    /// A frame of a GPU render target: its rendering session ends.
    Session(Rc<dyn ISkiaGpuRenderSession>),
}

impl FrameEnd {
    fn run(self) {
        match self {
            Self::Surface { version, drawn, flush_gpu } => {
                version.set(version.get() + 1);
                if let Some(drawn) = drawn {
                    drawn.end_drawn_frame();
                }
                if let Some(gpu) = flush_gpu {
                    if let Some(gr) = gpu.try_get_gr_context() {
                        gr.value().flush();
                        gr.dispose();
                    }
                }
            }
            Self::Session(session) => session.dispose(),
        }
    }
}

/// The values a solid fill sets on a paint that is otherwise a reset paint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SolidFillState {
    anti_alias: bool,
    color: sk::Color,
}

impl SolidFillState {
    /// Sets the values on `paint` whose values are `known` (none known: every value).
    fn apply(self, paint: &mut sk::Paint, known: Option<Self>) {
        if known.map(|known| known.anti_alias) != Some(self.anti_alias) {
            paint.set_anti_alias(self.anti_alias);
        }
        if known.map(|known| known.color) != Some(self.color) {
            paint.set_color(self.color);
        }
    }
}

/// The values an undashed solid stroke sets on a paint that is otherwise a reset paint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SolidStrokeState {
    fill: SolidFillState,
    width: f32,
    cap: sk::PaintCap,
    join: sk::PaintJoin,
    miter: f32,
}

impl SolidStrokeState {
    /// Sets the stroke values on `paint` whose values are `known` (none known: every value, the
    /// style too). The fill values were set by [`SolidFillState::apply`].
    fn apply(self, paint: &mut sk::Paint, known: Option<Self>) {
        let Some(known) = known else {
            paint.set_stroke(true);
            paint.set_stroke_width(self.width);
            paint.set_stroke_cap(self.cap);
            paint.set_stroke_join(self.join);
            paint.set_stroke_miter(self.miter);
            return;
        };
        if known.width != self.width {
            paint.set_stroke_width(self.width);
        }
        if known.cap != self.cap {
            paint.set_stroke_cap(self.cap);
        }
        if known.join != self.join {
            paint.set_stroke_join(self.join);
        }
        if known.miter != self.miter {
            paint.set_stroke_miter(self.miter);
        }
    }
}

/// Whether the pen may draw dashes: it has a dash style. (A style without dashes draws none, and
/// takes the general path of strokes; reading its dashes here would allocate them.)
fn has_dashes(pen: &dyn IPen) -> bool {
    pen.dash_style().is_some()
}

fn reset_paint(mut paint: sk::Paint) -> sk::Paint {
    paint.reset();
    paint
}

/// Skia paint wrapper: a configured paint and what has to stay alive (and be
/// released) with it.
pub(crate) struct PaintWrapper {
    paint: sk::Paint,
    /// The paint differs from a reset paint in its anti-aliasing and its colour only, which are
    /// these: the paint of a solid colour fill that nothing changed since ([`Self::release_fill`]).
    solid: Option<SolidFillState>,
    /// The paint differs from a reset paint in these values only: the paint of an undashed solid
    /// stroke that nothing changed since ([`Self::release_stroke`]).
    stroke: Option<SolidStrokeState>,
    // We are saving memory allocations here: up to three disposables without
    // a collection.
    disposable1: Option<Box<dyn FnOnce()>>,
    disposable2: Option<Box<dyn FnOnce()>>,
    disposable3: Option<Box<dyn FnOnce()>>,
}

impl PaintWrapper {
    pub fn new(paint: sk::Paint) -> Self {
        Self { paint, solid: None, stroke: None, disposable1: None, disposable2: None, disposable3: None }
    }

    /// The wrapper of a paint whose anti-aliasing and colour are `state`, and that differs from a
    /// reset paint in nothing else.
    fn solid_fill(paint: sk::Paint, state: SolidFillState) -> Self {
        Self { paint, solid: Some(state), stroke: None, disposable1: None, disposable2: None, disposable3: None }
    }

    /// The configured paint.
    pub fn paint(&self) -> &sk::Paint {
        &self.paint
    }

    /// The paint, to configure further.
    /// Anything set through it (a shader, a blend mode, a filter, a path effect) makes the paint
    /// one whose values are not known: it is reset when it is released.
    pub fn paint_mut(&mut self) -> &mut sk::Paint {
        self.solid = None;
        self.stroke = None;
        &mut self.paint
    }

    /// Adds a new disposable to the wrapper.
    ///
    /// # Panics
    /// Panics when the wrapper already holds three disposables.
    pub fn add_disposable(&mut self, disposable: Box<dyn FnOnce()>) {
        if self.disposable1.is_none() {
            self.disposable1 = Some(disposable);
        } else if self.disposable2.is_none() {
            self.disposable2 = Some(disposable);
        } else if self.disposable3.is_none() {
            self.disposable3 = Some(disposable);
        } else {
            panic!(
                "PaintWrapper disposable object limit reached. You need to add extra struct fields to support more disposables."
            );
        }
    }

    /// Releases the disposables and hands back the paint, reset.
    pub fn dispose(mut self) -> sk::Paint {
        self.paint.reset();
        self.release_disposables();
        self.paint
    }

    /// Releases the disposables and hands back the paint for the next fill: reset, unless it
    /// is the paint of a solid colour fill, which differs from a reset paint in the two
    /// values that every fill sets first (FerroUI addition, desktop-performance.md,
    /// section 9.31). A paint from here is given to [`DrawingContextImpl::create_paint`] only,
    /// or reset.
    pub fn release_fill(mut self) -> (sk::Paint, Option<SolidFillState>) {
        if self.solid.is_none() {
            self.paint.reset();
        }
        self.release_disposables();
        (self.paint, self.solid)
    }

    /// Releases the disposables and hands back the paint for the next stroke: reset, unless it
    /// is the paint of an undashed solid stroke, whose values are handed back with it, so that
    /// the next stroke sets only those that differ.
    pub fn release_stroke(mut self) -> (sk::Paint, Option<SolidStrokeState>) {
        if self.stroke.is_none() {
            self.paint.reset();
        }
        self.release_disposables();
        (self.paint, self.stroke)
    }

    fn release_disposables(&mut self) {
        for disposable in [self.disposable1.take(), self.disposable2.take(), self.disposable3.take()]
            .into_iter()
            .flatten()
        {
            disposable();
        }
    }
}

/// Applies a local-space box-shadow offset before `old_transform` (row-vector convention:
/// `T * old_transform`), so shadow offsets follow DPI scaling and rotation just like blur and
/// spread (#2427).
#[inline]
pub(crate) fn shadow_offset_transform(old_transform: Matrix, offset_x: f64, offset_y: f64) -> Matrix {
    Matrix::create_translation(offset_x, offset_y) * old_transform
}

#[cfg(test)]
mod shadow_offset_tests {
    use super::shadow_offset_transform;
    use ferroui_base::Matrix;

    #[test]
    fn shadow_offset_scales_with_dpi_transform() {
        let scale3 = Matrix::create_scale(3.0, 3.0);
        let shifted = shadow_offset_transform(scale3, 0.0, 10.0);
        assert_eq!(shifted.m11, 3.0);
        assert_eq!(shifted.m22, 3.0);
        assert_eq!(shifted.m31, 0.0);
        assert_eq!(shifted.m32, 30.0);
    }

    #[test]
    fn shadow_offset_applies_in_local_space_before_rotation_and_translation() {
        let base = Matrix::create_scale(2.0, 2.0) * Matrix::create_translation(15.0, 25.0);
        let shifted = shadow_offset_transform(base, 4.0, 10.0);
        assert_eq!(shifted.m31, 23.0);
        assert_eq!(shifted.m32, 45.0);
    }
}
