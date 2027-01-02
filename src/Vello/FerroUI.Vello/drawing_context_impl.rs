use crate::geometry_impl::{try_get_geometry_impl, GeometryImpl};
use crate::glyph_run_impl::GlyphRunImpl;
use crate::helpers::drawing_context_helper::try_create_dashes;
use crate::helpers::path_helper;
use crate::i_drawable_bitmap_impl::try_get_drawable_bitmap;
use crate::scene::{
    IVelloSceneSink, VelloSceneBrush, VelloSceneGlyph, VelloSceneGlyphRun, VelloSceneImage, VelloScenePaint,
    VelloScenePixelRect,
};
use crate::surface_render_target::{SurfaceRenderTarget, SurfaceRenderTargetCreateInfo};
use crate::vello_extensions::{
    ellipse_path, rounded_rect_path, to_affine, to_blend_mode, to_color, to_color_with_opacity, to_extend, to_fill,
    to_kurbo_point, to_kurbo_rect, with_flattened_rounded_rect, with_flattened_rounded_rect_ring,
};
use crate::vello_options::VelloRenderingMode;
use crate::vello_platform::VelloPlatform;
use crate::vello_region_impl::VelloRegionImpl;
use crate::vello_typeface::{bold_simulation_outline_width, OBLIQUE_SKEW};
use ferroui_rendering_contracts::media::{
    BaselinePixelAlignment, BoxShadow, BoxShadows, Color, Colors, EdgeMode, FontSimulations, IBrush, IGradientBrush,
    IPen, ITileBrush, PenLineCap, PenLineJoin, RenderOptions, TextHintingMode, TextOptions, TextRenderingMode,
    TileMode,
};
use ferroui_rendering_contracts::media::imaging::BitmapBlendingMode;
use ferroui_rendering_contracts::platform::{
    IBitmapImpl, IDrawingContextImpl, IDrawingContextLayerImpl, IGeometryImpl, IGlyphRunImpl,
    IPlatformRenderInterfaceRegion,
};
use ferroui_rendering_contracts::rendering::utilities::TileBrushCalculator;
use ferroui_rendering_contracts::utilities::MathUtilities;
use ferroui_rendering_contracts::{Matrix, PixelSize, Point, Rect, RelativeUnit, RoundedRect, Vector};
use kurbo::{Affine, BezPath, Shape, Stroke};
use peniko::color::{AlphaColor, Srgb};
use peniko::{BlendMode, Compose, Extend, Fill, Gradient, ImageData, ImageQuality, InterpolationAlphaSpace, Mix};
use std::any::{Any, TypeId};
use std::rc::Rc;

mod acrylic;
pub(crate) mod box_shadows;
mod effects;
#[allow(unused_imports)]
pub(crate) use effects::cpu_layer_count;
mod fragments;
#[cfg(feature = "media3d")]
mod scene_3d;
mod scene_brushes;

/// Context create info.
pub struct CreateInfo {
    /// The scene the context records into: of the size of the target, in
    /// the rendering mode of the target.
    pub sink: Box<dyn IVelloSceneSink>,

    /// What the target holds from the frames before, when it holds
    /// anything: it stays under the scene.
    pub backdrop: Option<VelloBackdrop>,

    /// Receives the scene when the context is disposed, to render it into
    /// the target.
    pub on_finished: Box<dyn FnOnce(&mut dyn IVelloSceneSink)>,

    /// Makes DPI to be applied as a hidden matrix transform.
    pub scale_drawing_to_dpi: bool,

    /// Dpi for intermediate surfaces.
    pub dpi: Vector,

    /// The rendering modes of intermediate surfaces, in the order they are
    /// tried.
    pub rendering_modes: Vec<VelloRenderingMode>,
}

/// What a target holds when a drawing context is created for it, and how
/// the scene of the context keeps it.
///
/// A scene replaces the pixels of its target. What the target held is kept
/// in one of two ways:
///
/// * **The scene is composed over the target** by the renderer
///   ([`IVelloSceneSink::retain_target`]), when the target can be drawn
///   over where it is ([`composes_over_target`](Self::composes_over_target))
///   and the first thing the context is asked for is a clear to
///   transparent inside clips that are rectangles of pixels: what the
///   compositor does to redraw the dirty part of a layer. Those rectangles
///   are cleared in the target and nothing is copied: the cost of a frame
///   is the cost of what changed.
/// * **The scene starts with the content as a paint**
///   ([`brush`](Self::brush)), in every other case: the first thing that is
///   drawn is drawn over what the target held. This is exact for whatever
///   follows (a clear inside a rounded clip takes out what the target
///   held, which a scene composed over its target could not), and costs a
///   copy of the target.
///
/// A clear outside every clip and layer starts the scene over: the content
/// is not kept.
pub struct VelloBackdrop {
    /// Whether the scene of the context can be composed over what the
    /// target holds: the one that renders the scene composes over the
    /// target itself (the pixels of a surface in memory with the CPU sink,
    /// a texture of the device with a sink of the device).
    pub composes_over_target: bool,

    /// The content as a brush whose pixels lie on the pixels of the target,
    /// or `None` when the target holds nothing after all. Asked for only
    /// when the scene is not composed over the target.
    pub brush: Box<dyn FnOnce() -> Option<VelloSceneBrush>>,
}

impl VelloBackdrop {
    /// The backdrop of a target that cannot be drawn over where it is: an
    /// image of what it holds.
    pub fn image(image: ImageData) -> Self {
        Self {
            composes_over_target: false,
            brush: Box::new(move || {
                Some(VelloSceneBrush::Image(VelloSceneImage {
                    image,
                    x_extend: Extend::Pad,
                    y_extend: Extend::Pad,
                    quality: ImageQuality::Low,
                    alpha: 1.0,
                }))
            }),
        }
    }
}

/// An intermediate surface of a drawing context: what a tile brush or the
/// content of a scene brush is drawn into before a shape is painted with
/// it. For a scene that is drawn on a device it is a texture of the device
/// ([`DeviceSurfaceRenderTarget`](crate::gpu::DeviceSurfaceRenderTarget)),
/// drawn and painted with there; otherwise pixels in memory.
pub(crate) enum IntermediateSurface {
    /// Pixels in memory.
    Memory(SurfaceRenderTarget),
    /// A texture of the device of the scene.
    #[cfg(any(feature = "hybrid", feature = "gpu"))]
    Device(crate::gpu::DeviceSurfaceRenderTarget),
}

impl IntermediateSurface {
    pub(crate) fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl> {
        match self {
            IntermediateSurface::Memory(surface) => IDrawingContextLayerImpl::create_drawing_context(surface),
            #[cfg(any(feature = "hybrid", feature = "gpu"))]
            IntermediateSurface::Device(surface) => IDrawingContextLayerImpl::create_drawing_context(surface),
        }
    }

    /// The surface as a bitmap of the contract.
    pub(crate) fn bitmap(&self) -> &dyn IBitmapImpl {
        match self {
            IntermediateSurface::Memory(surface) => surface,
            #[cfg(any(feature = "hybrid", feature = "gpu"))]
            IntermediateSurface::Device(surface) => surface,
        }
    }

    /// The surface as a brush for the scene of `context`, with its size in
    /// pixels: the texture where the scene is drawn on its device, an image
    /// of the pixels otherwise.
    pub(crate) fn brush(
        &self,
        context: &mut DrawingContextImpl,
        extend: (Extend, Extend),
        quality: ImageQuality,
        alpha: f32,
    ) -> Option<(VelloSceneBrush, PixelSize)> {
        let _ = &context;
        match self {
            IntermediateSurface::Memory(surface) => {
                let image = crate::i_drawable_bitmap_impl::IDrawableBitmapImpl::image(surface)?;
                let size = PixelSize::new(image.width as i32, image.height as i32);
                let (x_extend, y_extend) = extend;
                Some((VelloSceneBrush::Image(VelloSceneImage { image, x_extend, y_extend, quality, alpha }), size))
            }
            #[cfg(any(feature = "hybrid", feature = "gpu"))]
            IntermediateSurface::Device(surface) => {
                Some((surface.brush(context, extend, quality, alpha)?, IBitmapImpl::pixel_size(surface)))
            }
        }
    }

    pub(crate) fn dispose(&self) {
        IBitmapImpl::dispose(self.bitmap());
    }
}

/// A clip recorded before the scene decided whether to start with a backdrop.
enum PushedClip {
    Path { path: BezPath, fill_rule: Fill, transform: Affine, anti_alias: bool },
    Rect { rect: kurbo::Rect, transform: Affine, anti_alias: bool },
    RoundedRect { rect: RoundedRect, transform: Affine, anti_alias: bool },
}

/// What the context remembers of a clip that is open.
struct ClipRecord {
    /// The clip as rectangles of pixels of the scene, when it is that: a
    /// region, or a rectangle whose transform leaves its sides on whole
    /// pixels.
    rects: Option<Vec<VelloScenePixelRect>>,
    /// The clip as it was pushed, while the scene may have to start over
    /// with the content of the target under it.
    pushed: Option<PushedClip>,
}

/// What a pushed state has to end in the scene when it is popped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SavedKind {
    /// A clip.
    Clip,
    /// A layer.
    Layer,
    /// Nothing: a state that only saved the transform.
    Nothing,
    /// An effect: its layer, and its scene when it has one of its own.
    Effect,
    /// A layer with an effect (a colour matrix, a multiply, a
    /// convolution): the scene its content is recorded into.
    ColorMatrix,
    /// A source of a pixel operation: the scene of the device it is
    /// recorded into.
    #[cfg(any(feature = "hybrid", feature = "gpu", feature = "hybrid-webgl"))]
    PixelSource,
    /// An explicitly isolated blend group, including saved multiplied opacity.
    CompositingLayer,
}

/// Vello based drawing context.
///
/// The immediate calls of the contract are recorded into the scene of the
/// frame ([`IVelloSceneSink`]); the scene is rendered when the context is
/// disposed. The states the contract pushes and pops are a stack beside the
/// scene, as the canvas of Skia keeps one: a pop restores the transform that
/// was current at the push.
pub struct DrawingContextImpl {
    sink: Option<Box<dyn IVelloSceneSink>>,
    on_finished: Option<Box<dyn FnOnce(&mut dyn IVelloSceneSink)>>,
    disposables: Vec<Box<dyn FnOnce()>>,
    // TODO: Get rid of this value, it's currently used to calculate
    // intermediate sizes for tile brushes but does so ignoring the current
    // transform.
    intermediate_surface_dpi: Vector,
    rendering_modes: Vec<VelloRenderingMode>,
    state_stack: Vec<(Matrix, SavedKind)>,
    /// For each state of `state_stack`, what is remembered of it when it is
    /// a clip, while the content of the target is kept.
    clip_records: Vec<Option<ClipRecord>>,
    /// Conservative device-pixel bounding box of the intersection of the
    /// target and all active clips; used for O(1) quick-reject culling.
    clip_bounds_stack: Vec<kurbo::Rect>,
    /// What the target holds, until it is decided how the scene keeps it
    /// ([`VelloBackdrop`]).
    backdrop: Option<VelloBackdrop>,
    /// Whether the scene is composed over what the target holds.
    retains_target: bool,
    /// Whether anything was drawn into the scene of the target.
    drawn: bool,
    mask_stack: Vec<(Affine, PaintWrapper)>,
    opacity_stack: Vec<(f64, bool)>,
    compositing_opacity_stack: Vec<f64>,
    render_options_stack: Vec<RenderOptions>,
    text_options_stack: Vec<TextOptions>,
    post_transform: Option<Matrix>,
    current_opacity: f64,
    current_transform: Matrix,
    disposed: bool,
    use_opacity_save_layer: bool,
    render_options: RenderOptions,
    text_options: TextOptions,
    /// The effects that are pushed.
    effect_stack: Vec<effects::EffectFrame>,
    /// The layers with an effect that are pushed, innermost last.
    color_matrix_stack: Vec<effects::ColorMatrixFrame>,
    /// The pixel operations that are pushed (on the device), innermost
    /// last.
    #[cfg_attr(not(any(feature = "hybrid", feature = "gpu")), allow(dead_code))]
    pixel_operation_stack: Vec<effects::PixelOperationFrame>,
    /// The clips that are open in the scene of the context.
    open_clips: usize,
    /// The pixel of the target that is the top left pixel of the scene of
    /// the context: not the first one while an effect is recorded into a
    /// scene of its own.
    sink_origin: kurbo::Vec2,
    /// The fragment that is being made ([`fragments`]).
    fragment: Option<fragments::FragmentRecording>,
    /// When the context was created, while the phases of a frame are timed
    /// ([`crate::perf`]).
    created: Option<std::time::Instant>,
    /// Optional callback to recycle `sink` after `on_finished` completes so the
    /// render target can reuse `Scene` / wide-tile buffers across frames.
    sink_recycler: Option<Box<dyn FnOnce(Box<dyn IVelloSceneSink>)>>,
    /// Scratch glyph buffer reused across `draw_glyph_run` calls to avoid
    /// allocating a fresh `Vec<VelloSceneGlyph>` on every text run.
    glyph_scratch: Vec<VelloSceneGlyph>,
}

impl DrawingContextImpl {
    /// Creates a new drawing context.
    ///
    /// `disposables` run in order after drawing has finished, when the
    /// context is disposed.
    pub fn new(create_info: CreateInfo, disposables: Vec<Box<dyn FnOnce()>>) -> Self {
        Self::new_with_opacity_save_layer(create_info, disposables, None)
    }

    /// Creates a new drawing context with an explicit `use_opacity_save_layer`
    /// setting from [`VelloOptions`](crate::VelloOptions) without consulting `FerroLocator`.
    pub fn with_use_opacity_save_layer(
        create_info: CreateInfo,
        disposables: Vec<Box<dyn FnOnce()>>,
        use_opacity_save_layer: bool,
    ) -> Self {
        Self::new_with_opacity_save_layer(create_info, disposables, Some(use_opacity_save_layer))
    }

    pub(crate) fn new_with_opacity_save_layer(
        create_info: CreateInfo,
        disposables: Vec<Box<dyn FnOnce()>>,
        use_opacity_save_layer: Option<bool>,
    ) -> Self {
        let default_dpi = VelloPlatform::default_dpi();
        let post_transform = if create_info.scale_drawing_to_dpi && !create_info.dpi.nearly_equals(default_dpi) {
            Some(Matrix::create_scale(create_info.dpi.x / default_dpi.x, create_info.dpi.y / default_dpi.y))
        } else {
            None
        };

        // The textures of effect images whose last handle was dropped
        // (#455, E6) go with this frame.
        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        crate::gpu::effect_passes::release_dropped_effect_images();

        // Explicit setting from VelloOptions -> PlatformRenderInterface -> RenderTarget,
        // else the process-wide options the backend was initialized with (zero FerroLocator read).
        let use_opacity_save_layer = use_opacity_save_layer
            .unwrap_or_else(|| VelloPlatform::options().is_some_and(|options| options.use_opacity_save_layer));

        let initial_clip = kurbo::Rect::new(
            0.0,
            0.0,
            f64::from(create_info.sink.width()),
            f64::from(create_info.sink.height()),
        );

        let context = Self {
            sink: Some(create_info.sink),
            on_finished: Some(create_info.on_finished),
            disposables,
            intermediate_surface_dpi: create_info.dpi,
            rendering_modes: create_info.rendering_modes,
            state_stack: Vec::new(),
            clip_records: Vec::new(),
            clip_bounds_stack: vec![initial_clip],
            backdrop: create_info.backdrop,
            retains_target: false,
            drawn: false,
            mask_stack: Vec::new(),
            opacity_stack: Vec::new(),
            compositing_opacity_stack: Vec::new(),
            render_options_stack: Vec::new(),
            text_options_stack: Vec::new(),
            post_transform,
            current_opacity: 1.0,
            current_transform: Matrix::IDENTITY,
            disposed: false,
            use_opacity_save_layer,
            render_options: RenderOptions::default(),
            text_options: TextOptions::default(),
            effect_stack: Vec::new(),
            color_matrix_stack: Vec::new(),
            pixel_operation_stack: Vec::new(),
            open_clips: 0,
            sink_origin: kurbo::Vec2::ZERO,
            fragment: None,
            created: crate::perf::frame_start(),
            sink_recycler: None,
            glyph_scratch: Vec::new(),
        };
        crate::perf::count(crate::perf::Phase::Context, 0);

        context
    }

    /// Registers a callback that receives the scene sink back after `on_finished` runs,
    /// allowing the target to reset and reuse `Scene` / wide-tile buffers across frames.
    pub(crate) fn with_sink_recycler(
        mut self,
        recycler: Box<dyn FnOnce(Box<dyn IVelloSceneSink>)>,
    ) -> Self {
        self.sink_recycler = Some(recycler);
        self
    }

    /// The scene, to draw into: what the target held is under whatever is
    /// drawn now.
    ///
    /// # Panics
    /// Panics when the drawing context has been disposed.
    fn sink(&mut self) -> &mut dyn IVelloSceneSink {
        if self.backdrop.is_some() {
            self.start_with_backdrop();
        }
        self.drawn = true;
        self.scene()
    }

    /// The scene, to ask it something or to open a clip in it: nothing is
    /// decided about what the target held.
    ///
    /// # Panics
    /// Panics when the drawing context has been disposed.
    fn scene(&mut self) -> &mut dyn IVelloSceneSink {
        match &mut self.sink {
            Some(sink) => &mut **sink,
            None => panic!("The drawing context has been disposed"),
        }
    }

    /// Starts the scene with what the target held as a paint, under the
    /// clips that are open (see [`VelloBackdrop`]).
    fn start_with_backdrop(&mut self) {
        let Some(backdrop) = self.backdrop.take() else {
            return;
        };

        // The clips that are open were pushed into a scene that holds
        // nothing else: the scene starts over with the content, and the
        // clips are opened again above it.
        let clips: Vec<PushedClip> =
            self.clip_records.iter_mut().filter_map(|record| record.as_mut()?.pushed.take()).collect();

        let replay_clips = |scene: &mut dyn IVelloSceneSink, clips: &[PushedClip]| {
            let allow_pre_flatten = scene.rendering_mode() != VelloRenderingMode::Gpu;
            for clip in clips {
                match clip {
                    PushedClip::Rect { rect, transform, anti_alias } => {
                        scene.push_clip_rect(*rect, *transform, *anti_alias);
                    }
                    PushedClip::RoundedRect { rect, transform, anti_alias } => {
                        with_flattened_rounded_rect(*rect, *transform, allow_pre_flatten, |path, path_transform| {
                            scene.push_clip(path, Fill::NonZero, path_transform, *anti_alias);
                        });
                    }
                    PushedClip::Path { path, fill_rule, transform, anti_alias } => {
                        scene.push_clip(path, *fill_rule, *transform, *anti_alias);
                    }
                }
            }
        };

        let scene = self.scene();
        if !clips.is_empty() {
            scene.reset();
        }
        if !scene.draw_retained_backdrop() {
            let Some(brush) = (backdrop.brush)() else {
                replay_clips(scene, &clips);
                return;
            };
            let target_rect = kurbo::Rect::new(0.0, 0.0, scene.width() as f64, scene.height() as f64);
            let paint = VelloScenePaint { brush, transform: Affine::IDENTITY };
            scene.fill_rect(target_rect, Affine::IDENTITY, &paint, BlendMode::default(), false);
        }
        replay_clips(scene, &clips);
    }

    /// Whether the clips that are open are remembered: while the content of
    /// the target is kept or may be.
    fn records_clips(&self) -> bool {
        self.backdrop.is_some() || self.retains_target
    }

    /// Whether `rects` contains a rectangle covering the entire target `(0, 0)..(width, height)`.
    fn rects_cover_target(rects: &[VelloScenePixelRect], width: u16, height: u16) -> bool {
        rects.iter().any(|r| r.x0 == 0 && r.y0 == 0 && r.x1 >= width && r.y1 >= height)
    }

    /// Whether O(1) clip-bounds quick-reject culling is safe for the current state
    /// (disabled inside effects, masks, swapped scenes, and fragment recording).
    #[inline]
    pub(super) fn can_quick_reject(&self) -> bool {
        self.effect_stack.is_empty()
            && self.color_matrix_stack.is_empty()
            && self.pixel_operation_stack.is_empty()
            && self.mask_stack.is_empty()
            && self.fragment.is_none()
            && self.sink_origin == kurbo::Vec2::ZERO
    }

    /// Current conservative device-pixel clip bounds.
    #[inline]
    pub(super) fn current_clip_bounds(&self) -> kurbo::Rect {
        self.clip_bounds_stack.last().copied().unwrap_or(kurbo::Rect::ZERO)
    }

    /// Returns `true` when `local_rect` transformed into device pixels lies strictly
    /// outside the active clip bounds (with a 1px AA margin), so drawing it has no effect.
    #[inline]
    fn is_clipped_out(&self, local_rect: Rect) -> bool {
        if !self.can_quick_reject() {
            return false;
        }
        let clip = self.current_clip_bounds();
        if clip.x1 <= clip.x0 || clip.y1 <= clip.y0 {
            return true;
        }
        if !(local_rect.x.is_finite()
            && local_rect.y.is_finite()
            && local_rect.width.is_finite()
            && local_rect.height.is_finite())
        {
            return false;
        }
        let transform = self.device_transform();
        if !transform.is_finite() {
            return false;
        }
        let dev = transform.transform_rect_bbox(to_kurbo_rect(local_rect));
        dev.x1 + 1.0 <= clip.x0 || dev.x0 - 1.0 >= clip.x1 || dev.y1 + 1.0 <= clip.y0 || dev.y0 - 1.0 >= clip.y1
    }

    #[inline]
    fn pen_padding(pen: Option<&dyn IPen>) -> f64 {
        pen.map_or(0.0, |p| {
            let thickness = p.thickness();
            if thickness > 0.0 && thickness.is_finite() {
                let miter = p.miter_limit();
                let factor = if miter.is_finite() { miter.clamp(1.0, 10.0) } else { 1.0 };
                thickness * 0.5 * factor + 1.0
            } else {
                0.0
            }
        })
    }

    fn push_clip_bounds(&mut self, device_bounds: Option<kurbo::Rect>) {
        let current = self.current_clip_bounds();
        let next = match device_bounds {
            Some(bounds) if bounds.x0.is_finite() && bounds.y0.is_finite() && bounds.x1.is_finite() && bounds.y1.is_finite() => {
                let x0 = current.x0.max(bounds.x0);
                let y0 = current.y0.max(bounds.y0);
                let x1 = current.x1.min(bounds.x1);
                let y1 = current.y1.min(bounds.y1);
                if x1 > x0 && y1 > y0 {
                    kurbo::Rect::new(x0, y0, x1, y1)
                } else {
                    kurbo::Rect::ZERO
                }
            }
            _ => current,
        };
        self.clip_bounds_stack.push(next);
    }

    /// The pixels the open clips leave, when everything that is open is a
    /// clip of rectangles of pixels.
    fn clipped_pixel_rects(&self) -> Option<Vec<VelloScenePixelRect>> {
        if self.clip_records.len() != self.state_stack.len() || self.clip_records.is_empty() {
            return None;
        }

        let mut rects: Option<Vec<VelloScenePixelRect>> = None;
        for record in &self.clip_records {
            let clip = record.as_ref()?.rects.as_ref()?;
            rects = Some(match rects {
                None => clip.clone(),
                Some(rects) => rects
                    .iter()
                    .flat_map(|rect| clip.iter().filter_map(move |other| rect.intersect(*other)))
                    .collect(),
            });
        }
        rects
    }

    /// A rectangle in the pixels of the scene as whole pixels, when its
    /// sides are on whole pixels.
    fn whole_pixels(rect: kurbo::Rect, width: u16, height: u16) -> Option<VelloScenePixelRect> {
        let on_pixel = |value: f64| value.is_finite() && (value - value.round()).abs() < 1e-6;
        if !(on_pixel(rect.x0) && on_pixel(rect.y0) && on_pixel(rect.x1) && on_pixel(rect.y1)) {
            return None;
        }
        let clamp = |value: f64, limit: u16| value.round().clamp(0.0, f64::from(limit)) as u16;
        Some(VelloScenePixelRect {
            x0: clamp(rect.x0.min(rect.x1), width),
            y0: clamp(rect.y0.min(rect.y1), height),
            x1: clamp(rect.x0.max(rect.x1), width),
            y1: clamp(rect.y0.max(rect.y1), height),
        })
    }

    /// The rendering mode the context draws in.
    pub fn rendering_mode(&mut self) -> VelloRenderingMode {
        self.scene().rendering_mode()
    }

    /// Whether the scene of the context is drawn on `device` and paints
    /// with its textures.
    #[cfg(any(feature = "hybrid", feature = "gpu"))]
    pub(crate) fn draws_on_device(&mut self, device: &std::sync::Arc<crate::gpu::VelloWgpuDevice>) -> bool {
        let scene = self.scene();
        scene.capabilities().device_textures && scene.device().is_some_and(|own| std::sync::Arc::ptr_eq(own, device))
    }

    /// The render options in effect.
    pub fn render_options(&self) -> RenderOptions {
        self.render_options
    }

    /// Replaces the render options in effect.
    pub fn set_render_options(&mut self, value: RenderOptions) {
        self.render_options = value;
    }

    /// The text options in effect.
    pub fn text_options(&self) -> TextOptions {
        self.text_options
    }

    /// Replaces the text options in effect.
    pub fn set_text_options(&mut self, value: TextOptions) {
        self.text_options = value;
    }

    /// The transform from the space the contract draws in to the pixels of
    /// the target.
    fn device_transform(&self) -> Affine {
        let transform = match self.post_transform {
            Some(post_transform) => to_affine(self.current_transform * post_transform),
            None => to_affine(self.current_transform),
        };

        self.pixel_transform() * transform
    }

    /// The transform from the pixels of the target to the pixels of the
    /// scene of the context.
    fn pixel_transform(&self) -> Affine {
        Affine::translate(-self.sink_origin)
    }

    fn anti_alias(&self) -> bool {
        self.edge_anti_alias(self.render_options.edge_mode != EdgeMode::Aliased)
    }

    /// Whether an edge is anti-aliased when the contract asks for it to be
    /// or not to be: as asked, and always in a rendering mode whose
    /// renderer has no aliased edges at all. A renderer that has them for
    /// rectangles on the axes only (classic `vello`, whose sink snaps such
    /// rectangles to pixels) is asked as the contract asks: its sink draws
    /// every other shape anti-aliased.
    fn edge_anti_alias(&self, anti_alias: bool) -> bool {
        anti_alias
            || !self.sink.as_ref().is_some_and(|sink| {
                let capabilities = sink.capabilities();
                capabilities.aliased_edges || capabilities.aliased_rectangles
            })
    }

    /// The whole target as a rectangle, in pixels.
    fn target_rect(&mut self) -> kurbo::Rect {
        let (width, height) = (self.scene().width() as f64, self.scene().height() as f64);
        kurbo::Rect::new(0.0, 0.0, width, height)
    }

    /// Saves the transform with what the pop has to end in the scene.
    fn save(&mut self, kind: SavedKind) {
        self.save_with(kind, None);
    }

    /// [`save`](Self::save) with what is remembered of a clip.
    fn save_with(&mut self, kind: SavedKind, record: Option<ClipRecord>) {
        if kind == SavedKind::Clip {
            self.open_clips += 1;
        }
        // The records are kept beside the states for as long as every state
        // since the first has one or none: a context that keeps nothing of
        // its target has none.
        if self.clip_records.len() == self.state_stack.len() && (record.is_some() || !self.clip_records.is_empty()) {
            self.clip_records.push(record);
        }
        self.state_stack.push((self.current_transform, kind));
    }

    /// Ends the innermost pushed state. The transform of the context is the
    /// one that was current when the state was pushed.
    fn restore(&mut self) {
        if self.clip_records.len() == self.state_stack.len() {
            self.clip_records.pop();
        }
        let (transform, kind) =
            self.state_stack.pop().unwrap_or_else(|| panic!("The state stack of the drawing context is empty"));

        match kind {
            SavedKind::Clip => {
                self.open_clips -= 1;
                if self.clip_bounds_stack.len() > 1 {
                    self.clip_bounds_stack.pop();
                }
                self.scene().pop_clip();
            }
            SavedKind::Layer => self.sink().pop_layer(),
            SavedKind::Nothing => {}
            SavedKind::Effect => self.end_effect(),
            SavedKind::ColorMatrix => self.end_color_matrix(),
            #[cfg(any(feature = "hybrid", feature = "gpu", feature = "hybrid-webgl"))]
            SavedKind::PixelSource => self.end_pixel_source(),
            SavedKind::CompositingLayer => {
                self.sink().pop_layer();
                self.current_opacity = self.compositing_opacity_stack.pop()
                    .expect("The compositing opacity stack is empty");
            }
        }

        self.current_transform = transform;
    }

    /// Opens a rectangle clip without allocating a `BezPath`, preserving
    /// `ClipShape::Rect` fast paths in all sinks.
    fn push_clip_rect_with(&mut self, rect: Rect, anti_alias: bool) {
        let (transform, anti_alias) = (self.device_transform(), self.edge_anti_alias(anti_alias));
        let krect = to_kurbo_rect(rect);

        let dev_bounds = transform.is_finite().then(|| {
            let b = transform.transform_rect_bbox(krect);
            if anti_alias { b.inflate(1.0, 1.0) } else { b }
        });

        let record = self.records_clips().then(|| {
            let (width, height) = (self.scene().width(), self.scene().height());
            let [_, b, c, _, _, _] = transform.as_coeffs();
            let rects = (b == 0.0 && c == 0.0)
                .then(|| Self::whole_pixels(transform.transform_rect_bbox(krect), width, height))
                .flatten()
                .map(|rect| vec![rect]);
            ClipRecord {
                rects,
                pushed: self.backdrop.is_some().then_some(PushedClip::Rect { rect: krect, transform, anti_alias }),
            }
        });

        self.scene().push_clip_rect(krect, transform, anti_alias);
        self.push_clip_bounds(dev_bounds);
        self.save_with(SavedKind::Clip, record);
    }

    fn push_clip_path(&mut self, path: &BezPath, fill_rule: Fill, anti_alias: bool) {
        let (transform, anti_alias) = (self.device_transform(), self.edge_anti_alias(anti_alias));

        let dev_bounds = transform.is_finite().then(|| {
            let bbox = path.bounding_box();
            if bbox.x1 < bbox.x0 || bbox.y1 < bbox.y0 {
                kurbo::Rect::ZERO
            } else {
                let b = transform.transform_rect_bbox(bbox);
                if anti_alias { b.inflate(1.0, 1.0) } else { b }
            }
        });

        let record = self.records_clips().then(|| ClipRecord {
            rects: None,
            pushed: self
                .backdrop
                .is_some()
                .then(|| PushedClip::Path { path: path.clone(), fill_rule, transform, anti_alias }),
        });

        self.scene().push_clip(path, fill_rule, transform, anti_alias);
        self.push_clip_bounds(dev_bounds);
        self.save_with(SavedKind::Clip, record);
    }

    fn push_clip_rounded_with(&mut self, clip: RoundedRect) {
        let (transform, anti_alias) = (self.device_transform(), self.edge_anti_alias(true));
        let krect = to_kurbo_rect(clip.rect);

        let dev_bounds = transform.is_finite().then(|| {
            let b = transform.transform_rect_bbox(krect);
            if anti_alias { b.inflate(1.0, 1.0) } else { b }
        });

        let record = self.records_clips().then(|| ClipRecord {
            rects: None,
            pushed: self.backdrop.is_some().then_some(PushedClip::RoundedRect { rect: clip, transform, anti_alias }),
        });

        let scene = self.scene();
        let allow_pre_flatten = scene.rendering_mode() != VelloRenderingMode::Gpu;
        with_flattened_rounded_rect(clip, transform, allow_pre_flatten, |path, path_transform| {
            scene.push_clip(path, Fill::NonZero, path_transform, anti_alias);
        });
        self.push_clip_bounds(dev_bounds);
        self.save_with(SavedKind::Clip, record);
    }

    /// Draws an image with its pixels on the pixels of the target, whatever
    /// the transform of the context is.
    pub(crate) fn draw_image_in_device_space(&mut self, image: ImageData, blend_mode: BlendMode) {
        let (width, height) = (image.width as f64, image.height as f64);
        let brush = VelloSceneBrush::Image(VelloSceneImage {
            image,
            x_extend: Extend::Pad,
            y_extend: Extend::Pad,
            quality: ImageQuality::Low,
            alpha: 1.0,
        });

        self.draw_brush_in_device_space(brush, width, height, blend_mode);
    }

    /// Fills the rectangle of `width` by `height` pixels at the first pixel
    /// of the target with a brush whose pixels lie on the pixels of the
    /// target, whatever the transform of the context is.
    pub(crate) fn draw_brush_in_device_space(
        &mut self,
        brush: VelloSceneBrush,
        width: f64,
        height: f64,
        blend_mode: BlendMode,
    ) {
        let pixel_transform = self.pixel_transform();
        let rect = kurbo::Rect::new(0.0, 0.0, width, height);
        let paint = VelloScenePaint { brush, transform: Affine::IDENTITY };

        self.sink().fill_rect(rect, pixel_transform, &paint, blend_mode, false);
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

    /// Configures the paint wrapper for using a gradient brush.
    ///
    /// The gradients are those of the Skia backend, kind by kind: the same
    /// points, radii and transforms, on the gradient kinds of peniko.
    /// `opacity` is the opacity the brush is drawn with.
    fn configure_gradient_brush(
        paint_wrapper: &mut PaintWrapper,
        target_rect: Rect,
        gradient_brush: &dyn IGradientBrush,
        opacity: f32,
    ) {
        let extend = to_extend(gradient_brush.spread_method());
        let mut stops: Vec<_> = gradient_brush
            .gradient_stops()
            .iter()
            .map(|stop| (stop.offset(), to_color(stop.color())))
            .collect();
        if stops.is_empty() {
            // A gradient without stops: the Skia backend, which cannot
            // build one, draws with the paint as it is, white at the
            // opacity of the brush.
            paint_wrapper.paint = Some(VelloScenePaint::solid(AlphaColor::WHITE.multiply_alpha(opacity)));
            return;
        }

        // Vello requires ascending offsets. Preserve the authored order of
        // equal offsets, which determines the colors on either side of a hard stop.
        use ferroui_system::collections::SharedSort;
        stops.sort_shared_by(|left, right| left.0.total_cmp(&right.0));

        // Skia interpolates the colors of the stops before it
        // premultiplies them.
        let finish = |mut gradient: Gradient, extend: Extend| {
            gradient.extend = extend;
            gradient.interpolation_alpha_space = InterpolationAlphaSpace::Unpremultiplied;
            gradient
        };

        let mut underlay = None;

        let (mut gradient, transform) = if let Some(linear_gradient) = gradient_brush.as_linear_gradient_brush() {
            let start = to_kurbo_point(linear_gradient.start_point().to_pixels_rect(target_rect));
            let end = to_kurbo_point(linear_gradient.end_point().to_pixels_rect(target_rect));

            let transform = Self::combine(
                Self::get_relative_transform(gradient_brush, target_rect),
                Self::get_absolute_transform(gradient_brush, target_rect),
            );

            (finish(Gradient::new_linear(start, end), extend), transform)
        } else if let Some(radial_gradient) = gradient_brush.as_radial_gradient_brush() {
            let center_point = radial_gradient.center().to_pixels_rect(target_rect);
            let center = to_kurbo_point(center_point);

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

            if origin_point == center_point {
                // When the origin is the same as the center the radial
                // gradient acts the same as D2D.
                (finish(Gradient::new_radial(center, radius_x as f32), extend), transform)
            } else {
                // When the origin is different to the center use a two point
                // conical gradient to match the behaviour of D2D.
                if radius_x != radius_y {
                    // Adjust the origin point for the radius x/y
                    // transformation by reversing it.
                    origin_point = origin_point
                        .with_y((origin_point.y - center_point.y) * radius_x / radius_y + center_point.y);
                }

                let origin = to_kurbo_point(origin_point);

                // The gradient leaves the area that no gradient circle reaches unpainted, which
                // only happens when the origin is outside the circle. Everywhere else the
                // gradient covers the whole area, and a backdrop would show through its
                // transparent parts.
                let origin_offset_x = origin_point.x - center_point.x;
                let origin_offset_y = origin_point.y - center_point.y;
                let origin_is_outside =
                    origin_offset_x * origin_offset_x + origin_offset_y * origin_offset_y >= radius_x * radius_x;

                let end_offset = stops[stops.len() - 1].0 as f32;

                let mut start = origin;
                let mut radius_start = 0f32;
                let mut end = center;
                let mut radius_end = radius_x as f32;
                let reverse =
                    (center_point.x != origin_point.x || center_point.y != origin_point.y) && end_offset == 1.0;

                if reverse {
                    // Reverse the order of the stops to match D2D.
                    (start, radius_start, end, radius_end) = (end, radius_end, start, radius_start);

                    stops.reverse();
                    for (offset, _) in &mut stops {
                        *offset = 1.0 - *offset;
                        if MathUtilities::is_zero(*offset) {
                            *offset = 0.0;
                        }
                    }
                }

                // Fill that unpainted area with the colour the gradient clamps to, like D2D
                // does: the gradient is drawn over that color.
                if origin_is_outside {
                    underlay = Some(stops[0].1);
                }

                let gradient = Gradient::new_two_point_radial(start, radius_start, end, radius_end);
                (finish(gradient, extend), transform)
            }
        } else if let Some(conic_gradient) = gradient_brush.as_conic_gradient_brush() {
            let center_point = conic_gradient.center().to_pixels_rect(target_rect);

            // The angle 0 of a sweep gradient is to the right of the center
            // point but we are matching CSS where the vertical point above
            // the center is 0.
            let angle = (conic_gradient.angle() - 90.0).to_radians();
            let rotation = Matrix::create_rotation_at(angle, center_point);

            let transform = Self::combine(
                Some(rotation),
                Self::combine(
                    Self::get_relative_transform(gradient_brush, target_rect),
                    Self::get_absolute_transform(gradient_brush, target_rect),
                ),
            );

            let gradient = Gradient::new_sweep(to_kurbo_point(center_point), 0.0, std::f32::consts::TAU);
            (finish(gradient, Extend::Pad), transform)
        } else {
            // A gradient of a kind the contract does not have draws nothing.
            return;
        };

        gradient.stops.extend(stops.into_iter().map(|(offset, color)| peniko::ColorStop::from((offset as f32, color))));
        let transform = transform.map(to_affine).unwrap_or(Affine::IDENTITY);

        match underlay {
            // The color and the gradient over it are composed as one, then
            // the opacity of the brush applies to both.
            Some(underlay) => {
                paint_wrapper.underlay = Some(underlay);
                paint_wrapper.layer_opacity = (opacity < 1.0).then_some(opacity);
                paint_wrapper.paint = Some(VelloScenePaint { brush: VelloSceneBrush::Gradient(gradient), transform });
            }
            None => {
                let gradient = if opacity < 1.0 { gradient.multiply_alpha(opacity) } else { gradient };
                paint_wrapper.paint = Some(VelloScenePaint { brush: VelloSceneBrush::Gradient(gradient), transform });
            }
        }
    }

    /// How a tile brush continues in x and y.
    fn get_tile_modes(mode: TileMode) -> (Extend, Extend) {
        (
            if mode == TileMode::FlipX || mode == TileMode::FlipXY { Extend::Reflect } else { Extend::Repeat },
            if mode == TileMode::FlipY || mode == TileMode::FlipXY { Extend::Reflect } else { Extend::Repeat },
        )
    }

    /// Configures the paint wrapper for using a tile brush.
    ///
    /// The tile is rendered into an intermediate surface whose pixels become
    /// the image of the paint.
    fn configure_tile_brush(
        &mut self,
        paint_wrapper: &mut PaintWrapper,
        target_box: Rect,
        tile_brush: &dyn ITileBrush,
        tile_brush_image: &dyn IBitmapImpl,
        opacity: f32,
    ) {
        let dpi = self.intermediate_surface_dpi;
        let image_pixel_size = tile_brush_image.pixel_size();
        let image_size = image_pixel_size.to_size_with_dpi_vector(dpi);

        let calc = TileBrushCalculator::from_brush(tile_brush, image_size, target_box.size());
        let intermediate_size = PixelSize::from_size_with_dpi_vector(calc.intermediate_size(), dpi);
        if intermediate_size.width < 1 || intermediate_size.height < 1 {
            return;
        }

        let tile_mode = tile_brush.tile_mode();

        let tile_transform = if tile_mode != TileMode::None {
            Matrix::create_translation(-calc.destination_rect().x, -calc.destination_rect().y)
        } else {
            Matrix::IDENTITY
        };

        // The Skia backend samples the tile with its default sampling: the
        // nearest pixel.
        let (x_extend, y_extend) = Self::get_tile_modes(tile_mode);

        // From the pixels of the tile to the space of the shape: the
        // position of a relative destination, the pixels as logical units,
        // the origin of the tiling.
        let mut paint_transform = Matrix::create_scale(96.0 / dpi.x, 96.0 / dpi.y) * tile_transform;

        if tile_brush.destination_rect().unit == RelativeUnit::Relative {
            paint_transform = Matrix::create_translation(target_box.x, target_box.y) * paint_transform;
        }

        // Both brush transforms act on the tile once it sits in target
        // space, the relative one first.
        if let Some(relative_transform) = Self::get_relative_transform(tile_brush, target_box) {
            paint_transform = paint_transform * relative_transform;
        }

        if let Some(transform) = Self::get_absolute_transform(tile_brush, target_box) {
            paint_transform = paint_transform * transform;
        }

        // Direct ImageBrush fast path: when the source rect covers the whole image and no
        // intermediate clipping or tile padding is required, sample the source bitmap directly
        // without allocating and rasterizing a CPU/offscreen intermediate SurfaceRenderTarget.
        if let Some(drawable) = try_get_drawable_bitmap(tile_brush_image) {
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
                let direct_paint_axis_aligned = paint_transform.m12.abs() < 1e-6 && paint_transform.m21.abs() < 1e-6;
                let can_use_direct = fits_without_intermediate
                    && (is_unit_inter_scale && (tile_mode != TileMode::None || direct_paint_axis_aligned)
                        || (tile_mode == TileMode::None && direct_paint_axis_aligned));
                if can_use_direct {
                    if let Some(image) = drawable.image() {
                        let direct_matrix = Matrix::create_scale(96.0 / dpi.x, 96.0 / dpi.y)
                            * inter_xform
                            * Matrix::create_scale(dpi.x / 96.0, dpi.y / 96.0)
                            * paint_transform;
                        let direct_affine = to_affine(direct_matrix);
                        let (w, h) = (image.width as f64, image.height as f64);
                        let quality = if is_unit_inter_scale {
                            ImageQuality::Low
                        } else {
                            crate::vello_extensions::to_sampling(
                                self.render_options.bitmap_interpolation_mode,
                                false,
                            )
                            .0
                        };
                        let brush = VelloSceneBrush::Image(VelloSceneImage {
                            image,
                            x_extend,
                            y_extend,
                            quality,
                            alpha: opacity,
                        });
                        if tile_mode == TileMode::None {
                            paint_wrapper.clip = Some((kurbo::Rect::new(0.0, 0.0, w, h), direct_affine));
                        }
                        paint_wrapper.paint = Some(VelloScenePaint { brush, transform: direct_affine });
                        return;
                    }
                }
            }
        }

        crate::perf::count(
            crate::perf::Phase::BrushSurface,
            intermediate_size.width as u64 * intermediate_size.height as u64 * 4,
        );
        let intermediate = self.create_render_target(intermediate_size, true);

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

        let brush = intermediate.brush(self, (x_extend, y_extend), ImageQuality::Low, opacity);
        intermediate.dispose();
        let Some((brush, tile_size)) = brush else {
            return;
        };

        let paint_transform = to_affine(paint_transform);

        if tile_mode == TileMode::None {
            // A tile that is not repeated paints nothing beside itself. An
            // image of peniko has no such extend mode (Skia's is "decal"):
            // the shape is clipped to the tile instead.
            paint_wrapper.clip = Some((
                kurbo::Rect::new(0.0, 0.0, tile_size.width as f64, tile_size.height as f64),
                paint_transform,
            ));
        }

        paint_wrapper.paint = Some(VelloScenePaint { brush, transform: paint_transform });
    }

    /// Creates a paint wrapper for the given brush.
    fn create_paint(&mut self, brush: &dyn IBrush, target_rect: Rect) -> PaintWrapper {
        let opacity = brush.opacity() * if self.use_opacity_save_layer { 1.0 } else { self.current_opacity };
        let mut paint_wrapper = PaintWrapper::new();

        if let Some(solid) = brush.as_solid_color_brush() {
            paint_wrapper.paint = Some(VelloScenePaint::solid(to_color_with_opacity(solid.color(), opacity)));

            return paint_wrapper;
        }

        // The opacity of a paint of Skia is the alpha of its color: a byte.
        let opacity = ((255.0 * opacity) as u8) as f32 / 255.0;

        if let Some(gradient) = brush.as_gradient_brush() {
            Self::configure_gradient_brush(&mut paint_wrapper, target_rect, gradient, opacity);

            return paint_wrapper;
        }

        let tile_brush = brush.as_tile_brush();
        let mut tile_brush_image: Option<std::sync::Arc<ferroui_rendering_contracts::platform::SharedBitmapImpl>> = None;

        if let Some(scene_brush) = brush.as_scene_brush() {
            // A scene brush without content paints nothing.
            if let Some(content) = scene_brush.create_content() {
                self.configure_scene_brush_content(&mut paint_wrapper, &*content, target_rect, opacity);
                content.dispose();
                return paint_wrapper;
            }
        } else if let Some(image_brush) = brush.as_image_brush() {
            tile_brush_image = image_brush
                .source()
                .and_then(|source| source.get_bitmap())
                .filter(|bitmap| try_get_drawable_bitmap(&**bitmap).is_some());
        }

        // A tile brush without an image paints nothing.
        if let (Some(tile_brush), Some(tile_brush_image)) = (tile_brush, tile_brush_image) {
            self.configure_tile_brush(&mut paint_wrapper, target_rect, tile_brush, &*tile_brush_image, opacity);
        }

        paint_wrapper
    }

    /// Creates a paint wrapper and the stroke style for the given pen, or
    /// `None` when the pen draws nothing.
    fn create_stroke(&mut self, pen: &dyn IPen, target_rect: Rect) -> Option<(PaintWrapper, Stroke)> {
        // A stroke without a thickness is a hairline to a renderer - and for
        // us it means - there is nothing rendered.
        let brush = pen.brush()?;
        if pen.thickness() == 0.0 {
            return None;
        }

        let paint_wrapper = self.create_paint(&*brush, target_rect);

        Some((paint_wrapper, path_helper::create_stroke(pen)))
    }

    /// Draws with a paint wrapper: `draw` is called once for everything the
    /// wrapper paints with, between the clip and the layer the wrapper
    /// needs, and the wrapper is released.
    fn draw_with(
        &mut self,
        paint_wrapper: PaintWrapper,
        draw: &dyn Fn(&mut dyn IVelloSceneSink, &VelloScenePaint, Affine, bool),
    ) {
        let (transform, anti_alias) = (self.device_transform(), self.anti_alias());
        let sink = self.sink();

        if paint_wrapper.paint.is_some() || paint_wrapper.underlay.is_some() {
            if let Some((clip_rect, clip_transform)) = paint_wrapper.clip {
                sink.push_clip_rect(clip_rect, transform * clip_transform, anti_alias);
            }
            if let Some(opacity) = paint_wrapper.layer_opacity {
                sink.push_layer(BlendMode::default(), opacity);
            }

            if let Some(underlay) = paint_wrapper.underlay {
                draw(sink, &VelloScenePaint::solid(underlay), transform, anti_alias);
            }
            if let Some(paint) = &paint_wrapper.paint {
                draw(sink, paint, transform, anti_alias);
            }

            if paint_wrapper.layer_opacity.is_some() {
                sink.pop_layer();
            }
            if paint_wrapper.clip.is_some() {
                sink.pop_clip();
            }
        }

        paint_wrapper.dispose();
    }

    fn fill_path(&mut self, brush: &dyn IBrush, target_rect: Rect, path: &BezPath, fill_rule: Fill) {
        let fill = self.create_paint(brush, target_rect);
        self.draw_with(fill, &|sink, paint, transform, anti_alias| {
            sink.fill(path, fill_rule, transform, paint, BlendMode::default(), anti_alias);
        });
    }

    fn stroke_path(&mut self, pen: &dyn IPen, target_rect: Rect, path: &BezPath) {
        if let Some((paint_wrapper, stroke)) = self.create_stroke(pen, target_rect) {
            self.draw_with(paint_wrapper, &|sink, paint, transform, anti_alias| {
                sink.stroke(path, &stroke, transform, paint, anti_alias);
            });
        }
    }

    /// Fills `path` at `path_transform`, adjusting non-solid paint transforms when
    /// `path` was pre-flattened into device space (`path_transform != orig_transform`).
    #[inline]
    fn fill_with_adjusted_paint(
        sink: &mut dyn IVelloSceneSink,
        path: &BezPath,
        fill_rule: Fill,
        orig_transform: Affine,
        path_transform: Affine,
        paint: &VelloScenePaint,
        anti_alias: bool,
    ) {
        if path_transform != orig_transform && !matches!(paint.brush, VelloSceneBrush::Solid(_)) {
            let adjusted =
                VelloScenePaint { brush: paint.brush.clone(), transform: orig_transform * paint.transform };
            sink.fill(path, fill_rule, path_transform, &adjusted, BlendMode::default(), anti_alias);
        } else {
            sink.fill(path, fill_rule, path_transform, paint, BlendMode::default(), anti_alias);
        }
    }

    /// Fast path for non-dashed rectangular and uniform-circular rounded-rect
    /// borders without calling `kurbo::stroke`.
    fn try_draw_fast_rect_border(&mut self, pen: &dyn IPen, rect: RoundedRect, thickness: f64) -> bool {
        if !(thickness > 0.0 && thickness.is_finite()) || try_create_dashes(Some(pen)).is_some() {
            return false;
        }
        let Some(brush) = pen.brush() else {
            return true;
        };
        let half = thickness * 0.5;
        let r = rect.rect;
        let target_rect = r.inflate(half);

        if !rect.is_rounded() {
            // Only Miter joins with miter_limit >= sqrt(2) produce square outer corners.
            if pen.line_join() != PenLineJoin::Miter || pen.miter_limit() < std::f64::consts::SQRT_2 {
                return false;
            }
            let outer_krect = kurbo::Rect::new(r.x - half, r.y - half, r.x + r.width + half, r.y + r.height + half);
            if thickness >= r.width || thickness >= r.height {
                let fill = self.create_paint(&*brush, target_rect);
                self.draw_with(fill, &|sink, paint, transform, anti_alias| {
                    sink.fill_rect(outer_krect, transform, paint, BlendMode::default(), anti_alias);
                });
                return true;
            }
            let fill = self.create_paint(&*brush, target_rect);
            let transform = self.device_transform();
            let [a, b, c, d, _, f] = transform.as_coeffs();
            let axis_aligned = b == 0.0 && c == 0.0 && a != 0.0 && d != 0.0 && transform.is_finite();
            // Four disjoint axis-aligned `fill_rect` bars produce exact pixels (no corner
            // double-blending seam) whenever the horizontal inner seams land on whole device
            // pixels and the paint has no underlay/layer wrapper.
            let near_int = |v: f64| (v - v.round()).abs() < 1e-4;
            if axis_aligned
                && fill.underlay.is_none()
                && fill.layer_opacity.is_none()
                && near_int(d * (r.y + half) + f)
                && near_int(d * (r.y + r.height - half) + f)
            {
                let top = kurbo::Rect::new(r.x - half, r.y - half, r.x + r.width + half, r.y + half);
                let bottom =
                    kurbo::Rect::new(r.x - half, r.y + r.height - half, r.x + r.width + half, r.y + r.height + half);
                let left = kurbo::Rect::new(r.x - half, r.y + half, r.x + half, r.y + r.height - half);
                let right =
                    kurbo::Rect::new(r.x + r.width - half, r.y + half, r.x + r.width + half, r.y + r.height - half);
                self.draw_with(fill, &|sink, paint, transform, anti_alias| {
                    sink.fill_rect(top, transform, paint, BlendMode::default(), anti_alias);
                    sink.fill_rect(bottom, transform, paint, BlendMode::default(), anti_alias);
                    sink.fill_rect(left, transform, paint, BlendMode::default(), anti_alias);
                    sink.fill_rect(right, transform, paint, BlendMode::default(), anti_alias);
                });
                return true;
            }
            let outer =
                RoundedRect::from_rect(Rect::new(r.x - half, r.y - half, r.width + thickness, r.height + thickness));
            let inner =
                RoundedRect::from_rect(Rect::new(r.x + half, r.y + half, r.width - thickness, r.height - thickness));
            self.draw_with(fill, &|sink, paint, transform, anti_alias| {
                let allow_pre_flatten = sink.rendering_mode() != VelloRenderingMode::Gpu;
                with_flattened_rounded_rect_ring(
                    outer,
                    Some(inner),
                    transform,
                    allow_pre_flatten,
                    |path, path_transform| {
                        Self::fill_with_adjusted_paint(
                            sink,
                            path,
                            Fill::NonZero,
                            transform,
                            path_transform,
                            paint,
                            anti_alias,
                        );
                    },
                );
            });
            return true;
        }

        // Uniform circular rounded rectangle (all 4 corners equal and circular, unclamped):
        // the parallel offset of circular arcs of radius `rad` by +/-half is exact circular
        // arcs of radius `rad + half` and `(rad - half).max(0.0)`.
        let rad = rect.radii_top_left.x;
        let corners = [rect.radii_top_left, rect.radii_top_right, rect.radii_bottom_right, rect.radii_bottom_left];
        if !(rad > 0.0
            && corners.iter().all(|v| v.x == rad && v.y == rad)
            && 2.0 * rad <= r.width
            && 2.0 * rad <= r.height)
        {
            return false;
        }
        let outer_rad = Vector::new(rad + half, rad + half);
        let outer = RoundedRect {
            rect: Rect::new(r.x - half, r.y - half, r.width + thickness, r.height + thickness),
            radii_top_left: outer_rad,
            radii_top_right: outer_rad,
            radii_bottom_right: outer_rad,
            radii_bottom_left: outer_rad,
        };
        let inner = (thickness < r.width && thickness < r.height).then(|| {
            let inner_rect = Rect::new(r.x + half, r.y + half, r.width - thickness, r.height - thickness);
            let inner_rad = (rad - half).max(0.0);
            if inner_rad > 0.0 {
                let v = Vector::new(inner_rad, inner_rad);
                RoundedRect {
                    rect: inner_rect,
                    radii_top_left: v,
                    radii_top_right: v,
                    radii_bottom_right: v,
                    radii_bottom_left: v,
                }
            } else {
                RoundedRect::from_rect(inner_rect)
            }
        });
        let fill = self.create_paint(&*brush, target_rect);
        self.draw_with(fill, &|sink, paint, transform, anti_alias| {
            let allow_pre_flatten = sink.rendering_mode() != VelloRenderingMode::Gpu;
            with_flattened_rounded_rect_ring(outer, inner, transform, allow_pre_flatten, |path, path_transform| {
                Self::fill_with_adjusted_paint(sink, path, Fill::NonZero, transform, path_transform, paint, anti_alias);
            });
        });
        true
    }

    /// Creates a new render target compatible with this drawing context: a
    /// texture of the device for a scene that is drawn on one, pixels in
    /// memory otherwise.
    ///
    /// `use_scaled_drawing` auto-scales the drawing to the DPI.
    fn create_render_target(&mut self, pixel_size: PixelSize, use_scaled_drawing: bool) -> IntermediateSurface {
        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        {
            let scene = self.scene();
            let mode = scene.rendering_mode();
            if let Some(device) = scene.device().cloned() {
                if crate::gpu::DeviceSurfaceRenderTarget::is_available(mode, &device) {
                    return IntermediateSurface::Device(
                        crate::gpu::DeviceSurfaceRenderTarget::new(
                            device,
                            mode,
                            pixel_size,
                            self.intermediate_surface_dpi,
                            self.rendering_modes.clone(),
                            use_scaled_drawing,
                        )
                        .with_use_opacity_save_layer(self.use_opacity_save_layer),
                    );
                }
            }
        }

        IntermediateSurface::Memory(self.create_memory_render_target(pixel_size, use_scaled_drawing))
    }

    fn create_memory_render_target(&self, pixel_size: PixelSize, use_scaled_drawing: bool) -> SurfaceRenderTarget {
        SurfaceRenderTarget::new(SurfaceRenderTargetCreateInfo {
            width: pixel_size.width,
            height: pixel_size.height,
            dpi: self.intermediate_surface_dpi,
            rendering_modes: self.rendering_modes.clone(),
            use_scaled_drawing,
        })
        .with_use_opacity_save_layer(self.use_opacity_save_layer)
    }

    /// Draws a surface of the device of the scene as a paint with its
    /// texture. A texture has no levels of a mipmap: a mode with mipmaps is
    /// sampled bilinearly.
    #[cfg(any(feature = "hybrid", feature = "gpu"))]
    fn draw_device_surface(
        &mut self,
        surface: &crate::gpu::DeviceSurfaceRenderTarget,
        opacity: f64,
        source_rect: Rect,
        dest_rect: Rect,
    ) {
        if source_rect.width <= 0.0 || source_rect.height <= 0.0 || dest_rect.width <= 0.0 || dest_rect.height <= 0.0 {
            return;
        }

        let image_transform = Affine::translate((dest_rect.x, dest_rect.y))
            * Affine::scale_non_uniform(dest_rect.width / source_rect.width, dest_rect.height / source_rect.height)
            * Affine::translate((-source_rect.x, -source_rect.y));
        let is_upscaling = dest_rect.width > source_rect.width || dest_rect.height > source_rect.height;
        let (quality, _) =
            crate::vello_extensions::to_sampling(self.render_options.bitmap_interpolation_mode, is_upscaling);
        let alpha = ((255.0 * opacity * self.current_opacity) as u8) as f32 / 255.0;
        let blend_mode = to_blend_mode(self.render_options.bitmap_blending_mode);
        let (transform, anti_alias) = (self.device_transform(), self.anti_alias());

        let Some(brush) = surface.brush(self, (Extend::Pad, Extend::Pad), quality, alpha) else {
            return;
        };
        let paint = VelloScenePaint { brush, transform: image_transform };
        self.sink().fill_rect(to_kurbo_rect(dest_rect), transform, &paint, blend_mode, anti_alias);
    }

    /// Draws `texture` (premultiplied RGBA of the device the scene is drawn on) as a bitmap: its
    /// `source_rect` onto `dest_rect`.
    #[cfg(any(feature = "hybrid", feature = "gpu"))]
    fn draw_device_texture(
        &mut self,
        texture: std::sync::Arc<crate::gpu::VelloDeviceTexture>,
        opacity: f64,
        source_rect: Rect,
        dest_rect: Rect,
    ) {
        if source_rect.width <= 0.0 || source_rect.height <= 0.0 || dest_rect.width <= 0.0 || dest_rect.height <= 0.0 {
            return;
        }
        let image_transform = Affine::translate((dest_rect.x, dest_rect.y))
            * Affine::scale_non_uniform(dest_rect.width / source_rect.width, dest_rect.height / source_rect.height)
            * Affine::translate((-source_rect.x, -source_rect.y));
        let is_upscaling = dest_rect.width > source_rect.width || dest_rect.height > source_rect.height;
        let (quality, _) =
            crate::vello_extensions::to_sampling(self.render_options.bitmap_interpolation_mode, is_upscaling);
        let alpha = ((255.0 * opacity * self.current_opacity) as u8) as f32 / 255.0;
        let blend_mode = to_blend_mode(self.render_options.bitmap_blending_mode);
        let (transform, anti_alias) = (self.device_transform(), self.anti_alias());
        let brush = crate::scene::VelloSceneBrush::Texture(crate::scene::VelloSceneTexture {
            texture,
            x_extend: Extend::Pad,
            y_extend: Extend::Pad,
            quality,
            alpha,
        });
        let paint = VelloScenePaint { brush, transform: image_transform };
        self.sink().fill_rect(to_kurbo_rect(dest_rect), transform, &paint, blend_mode, anti_alias);
    }

    fn geometry_impl(geometry: &dyn IGeometryImpl) -> &dyn GeometryImpl {
        try_get_geometry_impl(geometry)
            .unwrap_or_else(|| panic!("The geometry was not created by the Vello backend"))
    }

    fn region_impl(region: &dyn IPlatformRenderInterfaceRegion) -> &VelloRegionImpl {
        region
            .as_any()
            .downcast_ref::<VelloRegionImpl>()
            .unwrap_or_else(|| panic!("The region was not created by the Vello backend"))
    }

    fn uses_opacity_layer(&self) -> bool {
        self.use_opacity_save_layer || self.render_options.requires_full_opacity_handling == Some(true)
    }
}

impl IDrawingContextImpl for DrawingContextImpl {
    fn transform(&self) -> Matrix {
        self.current_transform
    }

    fn set_transform(&mut self, value: Matrix) {
        self.current_transform = value;
    }

    fn clear(&mut self, color: Color) {
        self.fragment_cleared();
        // Outside every clip and layer a clear replaces all there is: the
        // scene starts over, and nothing of the target is kept.
        if self.state_stack.is_empty() && self.mask_stack.is_empty() {
            self.backdrop = None;
            self.retains_target = false;
            self.clip_records.clear();
            self.scene().reset();
            self.drawn = false;
            if color.a == 0 {
                return;
            }
            let target = self.target_rect();
            let paint = VelloScenePaint::solid(to_color(color));
            // The scene was just reset to transparent, so SrcOver is identical to Copy
            // and avoids creating a destructive blend layer in GPU/Hybrid/WebGL2 sinks.
            self.sink().fill_rect(target, Affine::IDENTITY, &paint, BlendMode::default(), false);
            return;
        }

        let only_clips_open = self.mask_stack.is_empty() && self.state_stack.len() == self.open_clips;
        if only_clips_open {
            let (width, height) = (self.scene().width(), self.scene().height());
            if let Some(rects) = self.clipped_pixel_rects() {
                if !self.drawn && Self::rects_cover_target(&rects, width, height) {
                    // Full-viewport clip covering the entire target before anything is drawn:
                    // discard any retained backdrop completely (prevents full-frame CPU copies,
                    // Hybrid 16.8 MB texture uploads, and WebGL2 redundant blits).
                    self.backdrop = None;
                    self.retains_target = false;
                    for record in self.clip_records.iter_mut().flatten() {
                        record.pushed = None;
                    }
                    if color.a == 0 {
                        return;
                    }
                    let target = self.target_rect();
                    let paint = VelloScenePaint::solid(to_color(color));
                    self.sink().fill_rect(target, Affine::IDENTITY, &paint, BlendMode::default(), false);
                    return;
                }
                if color.a == 0 {
                    // Inside clips that are rectangles of pixels, a clear to
                    // transparent of a target that is kept is a clear of those
                    // pixels of the target: the scene is composed over the rest
                    // (see `VelloBackdrop`).
                    let composes = self.retains_target
                        || (self.backdrop.as_ref().is_some_and(|backdrop| backdrop.composes_over_target)
                            && self.scene().capabilities().retained_targets);
                    if composes {
                        self.backdrop = None;
                        self.retains_target = true;
                        for record in self.clip_records.iter_mut().flatten() {
                            record.pushed = None;
                        }
                        self.scene().retain_target(&rects);
                        // What the scene itself drew there goes as well.
                        if !self.drawn {
                            return;
                        }
                    }
                }
            }
            if self.backdrop.is_none() && !self.drawn {
                if color.a == 0 {
                    // Nothing is under the clear: the target holds nothing that
                    // is kept, and nothing was drawn.
                    return;
                }
                let target = self.target_rect();
                let paint = VelloScenePaint::solid(to_color(color));
                self.sink().fill_rect(target, Affine::IDENTITY, &paint, BlendMode::default(), false);
                return;
            }
        } else if color.a == 0 && self.mask_stack.is_empty() && self.backdrop.is_none() && !self.drawn {
            return;
        }

        // The pixels inside the clip are replaced, not blended.
        let target = self.target_rect();
        let paint = VelloScenePaint::solid(to_color(color));
        self.sink().fill_rect(target, Affine::IDENTITY, &paint, BlendMode::new(Mix::Normal, Compose::Copy), false);
    }

    fn draw_color(
        &mut self,
        color: Color,
        blend: ferroui_rendering_contracts::media::imaging::BitmapBlendingMode,
    ) {
        let target = self.target_rect();
        let color = Color::from_argb(
            (f64::from(color.a) * self.current_opacity) as u8,
            color.r,
            color.g,
            color.b,
        );
        let paint = VelloScenePaint::solid(to_color(color));
        self.sink().fill_rect(
            target,
            Affine::IDENTITY,
            &paint,
            to_blend_mode(blend),
            false,
        );
    }

    fn draw_bitmap(&mut self, source: &dyn IBitmapImpl, opacity: f64, source_rect: Rect, dest_rect: Rect) {
        if source_rect.width <= 0.0 || source_rect.height <= 0.0 || dest_rect.width <= 0.0 || dest_rect.height <= 0.0 {
            return;
        }
        let blend_mode = to_blend_mode(self.render_options.bitmap_blending_mode);
        if !blend_mode.is_destructive() && self.is_clipped_out(dest_rect) {
            return;
        }

        // A surface of the device of the scene is drawn from where it is.
        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        if let Some(surface) = source.as_any().downcast_ref::<crate::gpu::DeviceSurfaceRenderTarget>() {
            if self.draws_on_device(surface.device()) {
                self.draw_device_surface(surface, opacity, source_rect, dest_rect);
                return;
            }
        }

        // A frame of a producer is drawn on its device only, from its converted texture.
        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        if let Some(frame) = source.as_any().downcast_ref::<crate::gpu::VelloSharedFrameBitmap>() {
            if self.draws_on_device(frame.device()) {
                if let Some(texture) = frame.texture() {
                    self.draw_device_texture(texture, opacity, source_rect, dest_rect);
                }
            }
            return;
        }

        // A frame of a producer in a web page is drawn on its context only.
        #[cfg(feature = "hybrid-webgl")]
        if let Some(frame) = source.as_any().downcast_ref::<crate::web_gl::VelloWebGlFrameBitmap>() {
            self.draw_web_gl_frame(frame, opacity, source_rect, dest_rect);
            return;
        }

        // The source rectangle of the image onto the destination rectangle.
        let mut image_transform = Affine::translate((dest_rect.x, dest_rect.y))
            * Affine::scale_non_uniform(dest_rect.width / source_rect.width, dest_rect.height / source_rect.height)
            * Affine::translate((-source_rect.x, -source_rect.y));

        let is_upscaling = dest_rect.width > source_rect.width || dest_rect.height > source_rect.height;
        let (quality, mipmaps) =
            crate::vello_extensions::to_sampling(self.render_options.bitmap_interpolation_mode, is_upscaling);

        let alpha = ((255.0 * opacity * self.current_opacity) as u8) as f32 / 255.0;
        let (transform, anti_alias) = (self.device_transform(), self.anti_alias());

        let immutable = source.as_any().downcast_ref::<crate::immutable_bitmap::ImmutableBitmap>();
        let is_gpu_sink = {
            #[cfg(feature = "hybrid")]
            let hybrid_gpu = self.sink().rendering_mode() == crate::vello_options::VelloRenderingMode::Hybrid
                && self.sink().device().is_some();
            #[cfg(not(feature = "hybrid"))]
            let hybrid_gpu = false;

            #[cfg(feature = "gpu")]
            let compute_gpu = self.sink().rendering_mode() == crate::vello_options::VelloRenderingMode::Gpu
                && self.sink().device().is_some();
            #[cfg(not(feature = "gpu"))]
            let compute_gpu = false;

            #[cfg(feature = "hybrid-webgl")]
            let webgl_gpu = self.sink().web_gl_gpu().is_some();
            #[cfg(not(feature = "hybrid-webgl"))]
            let webgl_gpu = false;

            hybrid_gpu || compute_gpu || webgl_gpu
        };

        if let Some(immutable) = immutable {
            let blob_id = immutable.blob_id();
            let px_size = immutable.pixel_size();
            let (bw, bh) = (px_size.width.max(0) as u32, px_size.height.max(0) as u32);

            // Fast path 1: cached downsampled mip levels hit without materializing cold base pixels.
            if mipmaps && blend_mode == BlendMode::default() {
                if let Some(levels) =
                    crate::helpers::mipmap_helper::try_cached_levels(blob_id, bw, bh, transform * image_transform)
                {
                    crate::helpers::mipmap_helper::fill_rect_with_levels(
                        self.sink(),
                        to_kurbo_rect(dest_rect),
                        transform,
                        image_transform,
                        &levels,
                        alpha,
                        anti_alias,
                    );
                    return;
                }
            }

            // Fast path 2: GPU-resident texture hit avoids CPU decompression of cold backing.
            if is_gpu_sink && !mipmaps {
                #[cfg(feature = "hybrid")]
                if self.sink().rendering_mode() == crate::vello_options::VelloRenderingMode::Hybrid {
                    if let Some(device) = self.sink().device().cloned() {
                        if let Some(_pin) = crate::scene::hybrid_try_pin_cached(&device, blob_id) {
                            if let Some(placeholder) = immutable.gpu_placeholder_image() {
                                let paint = VelloScenePaint {
                                    brush: VelloSceneBrush::Image(VelloSceneImage {
                                        image: placeholder,
                                        x_extend: Extend::Pad,
                                        y_extend: Extend::Pad,
                                        quality,
                                        alpha,
                                    }),
                                    transform: image_transform,
                                };
                                self.sink().fill_rect(
                                    to_kurbo_rect(dest_rect),
                                    transform,
                                    &paint,
                                    blend_mode,
                                    anti_alias,
                                );
                                return;
                            }
                        }
                    }
                }
                #[cfg(feature = "gpu")]
                if self.sink().rendering_mode() == crate::vello_options::VelloRenderingMode::Gpu {
                    if let Some(device) = self.sink().device().cloned() {
                        if let Some(_pin) = crate::scene::gpu_try_pin_cached(&device, blob_id) {
                            if let Some(placeholder) = immutable.gpu_placeholder_image() {
                                let paint = VelloScenePaint {
                                    brush: VelloSceneBrush::Image(VelloSceneImage {
                                        image: placeholder,
                                        x_extend: Extend::Pad,
                                        y_extend: Extend::Pad,
                                        quality,
                                        alpha,
                                    }),
                                    transform: image_transform,
                                };
                                self.sink().fill_rect(
                                    to_kurbo_rect(dest_rect),
                                    transform,
                                    &paint,
                                    blend_mode,
                                    anti_alias,
                                );
                                return;
                            }
                        }
                    }
                }
                #[cfg(feature = "hybrid-webgl")]
                if let Some(gpu) = self.sink().web_gl_gpu() {
                    if gpu.has_cached_image(blob_id) {
                        if let Some(placeholder) = immutable.gpu_placeholder_image() {
                            let paint = VelloScenePaint {
                                brush: VelloSceneBrush::Image(VelloSceneImage {
                                    image: placeholder,
                                    x_extend: Extend::Pad,
                                    y_extend: Extend::Pad,
                                    quality,
                                    alpha,
                                }),
                                transform: image_transform,
                            };
                            self.sink().fill_rect(
                                to_kurbo_rect(dest_rect),
                                transform,
                                &paint,
                                blend_mode,
                                anti_alias,
                            );
                            return;
                        }
                    }
                }
            }
        }

        let drawable_image = try_get_drawable_bitmap(source)
            .unwrap_or_else(|| panic!("The bitmap was not created by the Vello backend"));
        let Some(image) = drawable_image.image() else {
            return;
        };

        // An image that is drawn reduced in a mode with mipmaps is sampled
        // from the two levels of its mipmap that are nearest to the size
        // it is drawn at.
        let mut image = image;
        if mipmaps {
            use crate::helpers::mipmap_helper;

            if let Some(levels) = mipmap_helper::levels(&image, transform * image_transform) {
                if blend_mode == BlendMode::default() {
                    mipmap_helper::fill_rect_with_levels(
                        self.sink(),
                        to_kurbo_rect(dest_rect),
                        transform,
                        image_transform,
                        &levels,
                        alpha,
                        anti_alias,
                    );
                    if is_gpu_sink {
                        if let Some(immutable) = immutable {
                            immutable.note_gpu_uploaded();
                        }
                    }
                    return;
                }

                // Another blending mode composes the image with what is
                // under it inside the rectangle only, which a layer of the
                // two levels would not: one image stands for both.
                if let Some(prefiltered) = levels.blended() {
                    image_transform *=
                        Affine::scale_non_uniform(1.0 / prefiltered.scale_x, 1.0 / prefiltered.scale_y);
                    image = prefiltered.image;
                }
            }
        }

        let paint = VelloScenePaint {
            brush: VelloSceneBrush::Image(VelloSceneImage {
                image,
                x_extend: Extend::Pad,
                y_extend: Extend::Pad,
                quality,
                alpha,
            }),
            transform: image_transform,
        };

        self.sink().fill_rect(to_kurbo_rect(dest_rect), transform, &paint, blend_mode, anti_alias);
        if is_gpu_sink {
            if let Some(immutable) = immutable {
                immutable.note_gpu_uploaded();
            }
        }
    }

    fn draw_bitmap_with_mask(
        &mut self,
        source: &dyn IBitmapImpl,
        opacity_mask: &dyn IBrush,
        opacity_mask_rect: Rect,
        dest_rect: Rect,
    ) {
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
        let Some(pen) = pen else {
            return;
        };
        let bounds = Rect::from_points(p1, p2).normalize();
        if self.is_clipped_out(bounds.inflate(Self::pen_padding(Some(pen)))) {
            return;
        }

        // Fast path for non-dashed horizontal/vertical lines with Flat or Square caps:
        // emit a single `fill_rect` without `BezPath` allocation or `kurbo::stroke`.
        let thickness = pen.thickness();
        if thickness > 0.0
            && thickness.is_finite()
            && (p1.x == p2.x || p1.y == p2.y)
            && matches!(pen.line_cap(), PenLineCap::Flat | PenLineCap::Square)
            && try_create_dashes(Some(pen)).is_none()
        {
            if let Some(brush) = pen.brush() {
                let half = thickness * 0.5;
                let ext = if pen.line_cap() == PenLineCap::Square { half } else { 0.0 };
                let line_rect = if p1.y == p2.y {
                    if p1.x == p2.x && ext == 0.0 {
                        return;
                    }
                    kurbo::Rect::new(p1.x.min(p2.x) - ext, p1.y - half, p1.x.max(p2.x) + ext, p1.y + half)
                } else {
                    kurbo::Rect::new(p1.x - half, p1.y.min(p2.y) - ext, p1.x + half, p1.y.max(p2.y) + ext)
                };
                let fill = self.create_paint(&*brush, bounds);
                self.draw_with(fill, &|sink, paint, transform, anti_alias| {
                    sink.fill_rect(line_rect, transform, paint, BlendMode::default(), anti_alias);
                });
            }
            return;
        }

        let mut path = BezPath::with_capacity(2);
        path.move_to(to_kurbo_point(p1));
        path.line_to(to_kurbo_point(p2));

        self.stroke_path(pen, bounds, &path);
    }

    fn draw_geometry(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, geometry: &dyn IGeometryImpl) {
        let rect = geometry.bounds();
        if rect.width >= 0.0 && rect.height >= 0.0 && self.is_clipped_out(rect.inflate(Self::pen_padding(pen))) {
            return;
        }

        if let Some(rect_geo) = geometry.as_any().downcast_ref::<crate::rectangle_geometry_impl::RectangleGeometryImpl>() {
            let r = rect_geo.rect();
            if let Some(brush) = brush {
                let fill = self.create_paint(brush, r);
                let kurbo_rect = to_kurbo_rect(r);
                self.draw_with(fill, &|sink, paint, transform, anti_alias| {
                    sink.fill_rect(kurbo_rect, transform, paint, BlendMode::default(), anti_alias);
                });
            }
            if let (Some(pen), Some(stroke_path)) = (pen, Self::geometry_impl(geometry).stroke_path()) {
                self.stroke_path(pen, r.inflate(pen.thickness() / 2.0), stroke_path.path());
            }
            return;
        }

        let geometry_impl = Self::geometry_impl(geometry);

        if let (Some(brush), Some(fill_path)) = (brush, geometry_impl.fill_path()) {
            let raw_path = fill_path.path();
            let allow_pre_flatten = self.rendering_mode() != VelloRenderingMode::Gpu;
            if allow_pre_flatten && crate::helpers::flattened_cache::should_cache_flattened(raw_path) {
                let fill = self.create_paint(brush, rect);
                self.draw_with(fill, &|sink, paint, transform, anti_alias| {
                    let [a, b, c, d, x, y] = transform.as_coeffs();
                    let linear = Affine::new([a, b, c, d, 0.0, 0.0]);
                    let flattened = crate::helpers::flattened_cache::get_or_flatten(fill_path.id(), raw_path, linear);
                    // translation * linear * brush is the original transform * brush.
                    let paint = VelloScenePaint { brush: paint.brush.clone(), transform: linear * paint.transform };
                    sink.fill(
                        &flattened,
                        to_fill(fill_path.fill_rule()),
                        Affine::translate((x, y)),
                        &paint,
                        BlendMode::default(),
                        anti_alias,
                    );
                });
            } else {
                self.fill_path(brush, rect, raw_path, to_fill(fill_path.fill_rule()));
            }
        }

        if let (Some(pen), Some(stroke_path)) = (pen, geometry_impl.stroke_path()) {
            self.stroke_path(pen, rect.inflate(pen.thickness() / 2.0), stroke_path.path());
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

        // Arbitrary chosen values, as in the Skia backend: a box that is
        // this large has no shadows.
        let no_box_shadows = BoxShadows::default();
        let box_shadows =
            if rect.rect.height > 8192.0 || rect.rect.width > 8192.0 { &no_box_shadows } else { box_shadows };
        let has_shadows = box_shadows.iter().any(|shadow| shadow != BoxShadow::default());

        let rect_visible = !self.is_clipped_out(rect.rect.inflate(Self::pen_padding(pen)));
        if !rect_visible && !has_shadows {
            return;
        }

        if has_shadows {
            self.draw_box_shadows(&rect, box_shadows, false);
        }

        if !rect_visible {
            return;
        }

        let is_rounded = rect.is_rounded();
        if let Some(brush) = brush {
            if is_rounded {
                let fill = self.create_paint(brush, rect.rect);
                self.draw_with(fill, &|sink, paint, transform, anti_alias| {
                    let allow_pre_flatten = sink.rendering_mode() != VelloRenderingMode::Gpu;
                    with_flattened_rounded_rect(rect, transform, allow_pre_flatten, |path, path_transform| {
                        Self::fill_with_adjusted_paint(
                            sink,
                            path,
                            Fill::NonZero,
                            transform,
                            path_transform,
                            paint,
                            anti_alias,
                        );
                    });
                });
            } else {
                let fill = self.create_paint(brush, rect.rect);
                let kurbo_rect = to_kurbo_rect(rect.rect);
                self.draw_with(fill, &|sink, paint, transform, anti_alias| {
                    sink.fill_rect(kurbo_rect, transform, paint, BlendMode::default(), anti_alias);
                });
            }
        }

        if has_shadows {
            self.draw_box_shadows(&rect, box_shadows, true);
        }

        if let Some(pen) = pen {
            let thickness = pen.thickness();
            if thickness == 0.0 {
                return;
            }
            if !self.try_draw_fast_rect_border(pen, rect, thickness) {
                let path = rounded_rect_path(rect);
                self.stroke_path(pen, rect.rect.inflate(thickness / 2.0), &path);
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

        let bounds = r.bounds().to_pixel_rect().to_rect(1.0);
        if self.is_clipped_out(bounds.inflate(Self::pen_padding(pen))) {
            return;
        }

        let rects = IPlatformRenderInterfaceRegion::rects(r);
        if rects.len() == 1 && pen.is_none() {
            if let Some(brush) = brush {
                let fill = self.create_paint(brush, bounds);
                let kurbo_rect = to_kurbo_rect(bounds);
                self.draw_with(fill, &|sink, paint, transform, anti_alias| {
                    sink.fill_rect(kurbo_rect, transform, paint, BlendMode::default(), anti_alias);
                });
            }
            return;
        }

        let path = r.path();

        if let Some(brush) = brush {
            self.fill_path(brush, bounds, &path, Fill::NonZero);
        }

        if let Some(pen) = pen {
            self.stroke_path(pen, bounds.inflate(pen.thickness() / 2.0), &path);
        }
    }

    fn draw_ellipse(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, rect: Rect) {
        if rect.height <= 0.0 || rect.width <= 0.0 {
            return;
        }
        if self.is_clipped_out(rect.inflate(Self::pen_padding(pen))) {
            return;
        }

        let path = ellipse_path(rect);

        if let Some(brush) = brush {
            self.fill_path(brush, rect, &path, Fill::NonZero);
        }

        if let Some(pen) = pen {
            self.stroke_path(pen, rect.inflate(pen.thickness() / 2.0), &path);
        }
    }

    fn draw_glyph_run(&mut self, foreground: Option<&dyn IBrush>, glyph_run: &dyn IGlyphRunImpl) {
        let Some(foreground) = foreground else {
            return;
        };

        let glyph_run_impl = glyph_run
            .as_any()
            .downcast_ref::<GlyphRunImpl>()
            .unwrap_or_else(|| panic!("The glyph run was not created by the Vello backend"));

        // A font no renderer draws glyphs of (see `VelloFontFace`).
        if !glyph_run_impl.face().is_drawable() {
            return;
        }

        let run_bounds = glyph_run.bounds();
        let em_size = glyph_run.font_rendering_em_size();
        // Inflate conservatively for hinting / synthetic bold / oblique overhang.
        let pad = 2.0 + if glyph_run_impl.face().font_simulations().is_empty() { 0.0 } else { em_size * 0.25 };
        if run_bounds.width > 0.0 && run_bounds.height > 0.0 && self.is_clipped_out(run_bounds.inflate(pad)) {
            return;
        }

        let paint_wrapper = self.create_paint(foreground, run_bounds);

        // Determine the effective text options for text rendering. Start
        // with the current pushed text options.
        let mut effective_text_options = self.text_options;

        // If the text rendering mode is unspecified in the text options, use
        // the one from the render options, and without one there the edge
        // mode, as the glyph run of the Skia backend does.
        if effective_text_options.text_rendering_mode == TextRenderingMode::Unspecified {
            effective_text_options.text_rendering_mode =
                if self.render_options.text_rendering_mode != TextRenderingMode::Unspecified {
                    self.render_options.text_rendering_mode
                } else if self.render_options.edge_mode == EdgeMode::Aliased {
                    TextRenderingMode::Alias
                } else {
                    TextRenderingMode::SubpixelAntialias
                };
        }

        // No renderer of the Vello project draws text for the sub-pixels of
        // a display: the sub-pixel mode is the grey-scale one here, as it
        // is in the Skia backend where sub-pixel text is disabled.
        let anti_alias = effective_text_options.text_rendering_mode != TextRenderingMode::Alias;

        // Sub-pixel positioning is enabled when the edging is not alias,
        // and the baseline is on a row of pixels unless that is disabled.
        // Both are meant in pixels: they apply while the text is upright.
        let transform = self.device_transform();
        let [a, b, c, d, e, f] = transform.as_coeffs();
        let upright = b == 0.0 && c == 0.0 && a > 0.0 && d > 0.0;

        // Hinting and baseline alignment nothing asked for follow the
        // transform to the device, as in the Skia backend (#2217): off under
        // a scale below one, a rotation or a skew.
        let device_text_options = effective_text_options.for_device_transform(a as f32, b as f32, c as f32, d as f32);

        // Hinting as far as the renderer has it: the light and the strong
        // mode are its one, vertical, mode.
        let hint = device_text_options.text_hinting_mode != TextHintingMode::None;

        let snap_baseline =
            upright && device_text_options.baseline_pixel_alignment != BaselinePixelAlignment::Unaligned;
        let whole_pixels = upright && !anti_alias;

        let origin = glyph_run.baseline_origin();
        let snap_x = |x: f64| if whole_pixels { ((a * x + e).round() - e) / a } else { x };
        let baseline_y = if snap_baseline { ((d * origin.y + f).round() - f) / d } else { origin.y };

        // Explicitly unhinted outlines are scalable geometry. The native
        // glyph builders flatten their curves to 0.25 device pixels, while
        // the geometry sinks prepare curves at 0.05: passing these outlines
        // through the same sink keeps drawing, strokes and public extraction
        // in agreement. Default/hinted text retains the native glyph caches,
        // and colour, bitmap or incomplete runs retain their native artwork.
        // Text unhinted only for its transform (above) keeps those caches too.
        if effective_text_options.text_hinting_mode == TextHintingMode::None {
            if let Some(paths) = glyph_run_impl.try_outline_paths() {
                self.draw_with(paint_wrapper, &|sink, paint, transform, _| {
                    let _perf = crate::perf::scope(crate::perf::Phase::GlyphRun, paths.len() as u64);
                    let mut glyph_paint = paint.clone();
                    for (index, (path, (x, _))) in paths.iter().zip(glyph_run_impl.outline_positions()).enumerate() {
                        let Some(path) = path.as_ref().filter(|path| !path.elements().is_empty()) else {
                            continue;
                        };
                        let baseline_x = if whole_pixels { snap_x(origin.x + *x) - *x } else { origin.x };
                        let placement = Affine::translate((baseline_x, baseline_y));
                        // The brush was resolved once against the whole run.
                        // Moving a glyph must not move its gradient or image:
                        // (transform * placement) * (placement^-1 * brush).
                        glyph_paint.transform = placement.inverse() * paint.transform;
                        // Keep each glyph a separate source-over draw: merging
                        // their contours would change translucent overlaps.
                        sink.fill_glyph_outline(
                            path, transform * placement, &glyph_paint, anti_alias,
                            &|device_transform| glyph_run_impl.prepared_outline(index, device_transform),
                        );
                    }
                });
                return;
            }
        }

        let mut glyphs = std::mem::take(&mut self.glyph_scratch);
        glyphs.clear();
        glyphs.extend(
            glyph_run_impl
                .glyph_indices()
                .iter()
                .zip(glyph_run_impl.glyph_positions())
                .map(|(glyph_index, (x, y))| VelloSceneGlyph {
                    id: *glyph_index as u32,
                    x: snap_x(origin.x + *x as f64) as f32,
                    y: (baseline_y + *y as f64) as f32,
                }),
        );

        let face = glyph_run_impl.face();
        let font_simulations = face.font_simulations();

        let scene_glyph_run = VelloSceneGlyphRun {
            font: face.data(),
            font_size: em_size as f32,
            units_per_em: face.units_per_em(),
            normalized_coords: face.normalized_coord_bits(),
            glyphs: &glyphs,
            embolden: if font_simulations.contains(FontSimulations::Bold) {
                bold_simulation_outline_width(em_size) / 2.0
            } else {
                0.0
            },
            skew: if font_simulations.contains(FontSimulations::Oblique) { OBLIQUE_SKEW } else { 0.0 },
            hint,
        };

        self.draw_with(paint_wrapper, &|sink, paint, transform, _| {
            sink.draw_glyph_run(&scene_glyph_run, transform, paint, anti_alias);
        });
        self.glyph_scratch = glyphs;
    }

    fn create_layer(&mut self, size: PixelSize) -> Rc<dyn IDrawingContextLayerImpl> {
        // A layer of a scene that is drawn on a device stays on the device.
        #[cfg(any(feature = "hybrid", feature = "gpu"))]
        {
            let scene = self.scene();
            let mode = scene.rendering_mode();
            if let Some(device) = scene.device().cloned() {
                if crate::gpu::DeviceSurfaceRenderTarget::is_available(mode, &device) {
                    return Rc::new(
                        crate::gpu::DeviceSurfaceRenderTarget::new(
                            device,
                            mode,
                            size,
                            self.intermediate_surface_dpi,
                            self.rendering_modes.clone(),
                            false,
                        )
                        .with_use_opacity_save_layer(self.use_opacity_save_layer),
                    );
                }
            }
        }

        Rc::new(self.create_memory_render_target(size, false))
    }

    fn push_clip(&mut self, clip: Rect) {
        // The edges of a rectangle clip are not anti-aliased, those of a
        // rounded rectangle and of a geometry are, whatever the edge mode
        // is: what the Skia backend asks of its canvas.
        self.push_clip_rect_with(clip, false);
    }

    fn push_clip_rounded(&mut self, clip: RoundedRect) {
        if !clip.is_rounded() {
            self.push_clip_rect_with(clip.rect, true);
        } else {
            self.push_clip_rounded_with(clip);
        }
    }

    fn push_clip_region(&mut self, region: &dyn IPlatformRenderInterfaceRegion) {
        // A region is a set of pixels of the target: it is not transformed
        // and has no edge inside a pixel.
        let (pixel_transform, anti_alias) = (self.pixel_transform(), self.edge_anti_alias(false));
        let region_impl = Self::region_impl(region);
        let region_rects = IPlatformRenderInterfaceRegion::rects(region_impl);
        let origin = self.sink_origin;

        let dev_bounds = if region_rects.is_empty() {
            Some(kurbo::Rect::ZERO)
        } else {
            let b = region_impl.bounds();
            Some(kurbo::Rect::new(
                b.left as f64 - origin.x,
                b.top as f64 - origin.y,
                b.right as f64 - origin.x,
                b.bottom as f64 - origin.y,
            ))
        };

        let make_pixel_rects = |width: u16, height: u16| {
            region_rects
                .iter()
                .map(|rect| {
                    Self::whole_pixels(
                        kurbo::Rect::new(
                            rect.left as f64 - origin.x,
                            rect.top as f64 - origin.y,
                            rect.right as f64 - origin.x,
                            rect.bottom as f64 - origin.y,
                        ),
                        width,
                        height,
                    )
                })
                .collect::<Option<Vec<_>>>()
        };

        // Single-rectangle (and empty) regions use `push_clip_rect` directly so
        // `vello_common` keeps `ClipShape::Rect` instead of poisoning every
        // downstream `fill_rect` and `glifo` atlas glyph with `ClipShape::Path`.
        if region_rects.len() <= 1 {
            let krect = region_rects.first().map_or(kurbo::Rect::ZERO, |r| {
                kurbo::Rect::new(r.left as f64, r.top as f64, r.right as f64, r.bottom as f64)
            });
            let record = self.records_clips().then(|| {
                let (width, height) = (self.scene().width(), self.scene().height());
                ClipRecord {
                    rects: make_pixel_rects(width, height),
                    pushed: self
                        .backdrop
                        .is_some()
                        .then_some(PushedClip::Rect { rect: krect, transform: pixel_transform, anti_alias }),
                }
            });
            self.scene().push_clip_rect(krect, pixel_transform, anti_alias);
            self.push_clip_bounds(dev_bounds);
            self.save_with(SavedKind::Clip, record);
            return;
        }

        let path = region_impl.path();
        let record = self.records_clips().then(|| {
            let (width, height) = (self.scene().width(), self.scene().height());
            ClipRecord {
                rects: make_pixel_rects(width, height),
                pushed: self.backdrop.is_some().then(|| PushedClip::Path {
                    path: path.clone(),
                    fill_rule: Fill::NonZero,
                    transform: pixel_transform,
                    anti_alias,
                }),
            }
        });

        self.scene().push_clip(&path, Fill::NonZero, pixel_transform, anti_alias);
        self.push_clip_bounds(dev_bounds);
        self.save_with(SavedKind::Clip, record);
    }

    fn pop_clip(&mut self) {
        self.restore();
    }

    fn push_layer(&mut self, _bounds: Rect) {
        // The bounds are what the caller draws in: a layer of the scene is
        // as large as what is drawn into it.
        self.sink().push_layer(BlendMode::default(), 1.0);
        self.save(SavedKind::Layer);
    }

    fn pop_layer(&mut self) {
        self.restore();
    }

    fn try_push_compositing_layer(&mut self, blend: BitmapBlendingMode, opacity: f64, bounds: Rect) -> bool {
        if !self.scene().capabilities().blend_layers
            || ![bounds.x, bounds.y, bounds.width, bounds.height, opacity].iter().all(|value| value.is_finite())
            || bounds.width < 0.0 || bounds.height < 0.0 || !(0.0..=1.0).contains(&opacity)
        {
            return false;
        }
        let inherited_opacity = self.current_opacity;
        self.compositing_opacity_stack.push(inherited_opacity);
        self.current_opacity = 1.0;
        self.sink().push_layer(to_blend_mode(blend), (inherited_opacity * opacity).clamp(0.0, 1.0) as f32);
        self.save(SavedKind::CompositingLayer);
        true
    }

    fn pop_compositing_layer(&mut self) {
        self.restore();
    }

    fn push_opacity(&mut self, opacity: f64, _bounds: Option<Rect>) {
        // A unit opacity with no inherited attenuation is a no-op, as it is
        // in recorded render data. In particular, DrawingGroup's structural
        // wrappers must not isolate a child's blend from its actual backdrop.
        let use_opacity_layer = self.uses_opacity_layer() && (opacity != 1.0 || self.current_opacity != 1.0);
        self.opacity_stack.push((self.current_opacity, use_opacity_layer));

        if use_opacity_layer {
            // Take the current multiplied opacity.
            let opacity = self.current_opacity * opacity;

            // Opacity is applied via layering.
            self.current_opacity = 1.0;

            self.sink().push_layer(BlendMode::default(), opacity.clamp(0.0, 1.0) as f32);
            self.save(SavedKind::Layer);
        } else {
            self.current_opacity *= opacity;
        }
    }

    fn pop_opacity(&mut self) {
        let (opacity, used_opacity_layer) =
            self.opacity_stack.pop().unwrap_or_else(|| panic!("The opacity stack is empty"));

        if used_opacity_layer {
            self.restore();
        }

        self.current_opacity = opacity;
    }

    fn push_opacity_mask(&mut self, mask: &dyn IBrush, bounds: Rect) {
        self.sink().push_layer(BlendMode::default(), 1.0);
        self.save(SavedKind::Layer);

        let transform = self.device_transform();
        let mask_paint = self.create_paint(mask, bounds);
        self.mask_stack.push((transform, mask_paint));
    }

    fn pop_opacity_mask(&mut self) {
        let (transform, paint_wrapper) =
            self.mask_stack.pop().unwrap_or_else(|| panic!("The opacity mask stack is empty"));

        // What was drawn since the push is kept where the mask is opaque:
        // the mask is drawn over all of it and composed "destination in".
        let target = self.target_rect();
        let sink = self.sink();
        sink.push_layer(BlendMode::new(Mix::Normal, Compose::DestIn), 1.0);

        if let Some(underlay) = paint_wrapper.underlay {
            sink.fill_rect(target, Affine::IDENTITY, &VelloScenePaint::solid(underlay), BlendMode::default(), false);
        }
        if let Some(paint) = &paint_wrapper.paint {
            // The paint was made for the transform of the push; the rect is
            // in pixels.
            let paint = VelloScenePaint { brush: paint.brush.clone(), transform: transform * paint.transform };
            match paint_wrapper.clip {
                Some((clip_rect, clip_transform)) => {
                    sink.push_clip_rect(clip_rect, transform * clip_transform, false);
                    sink.fill_rect(target, Affine::IDENTITY, &paint, BlendMode::default(), false);
                    sink.pop_clip();
                }
                None => sink.fill_rect(target, Affine::IDENTITY, &paint, BlendMode::default(), false),
            }
        }

        sink.pop_layer();
        paint_wrapper.dispose();

        self.restore();
    }

    fn push_geometry_clip(&mut self, clip: &dyn IGeometryImpl) {
        if let Some(rect_geo) = clip.as_any().downcast_ref::<crate::rectangle_geometry_impl::RectangleGeometryImpl>() {
            self.push_clip_rect_with(rect_geo.rect(), true);
            return;
        }
        match Self::geometry_impl(clip).fill_path() {
            Some(fill_path) => self.push_clip_path(fill_path.path(), to_fill(fill_path.fill_rule()), true),
            None => self.save(SavedKind::Nothing),
        }
    }

    fn pop_geometry_clip(&mut self) {
        self.restore();
    }

    fn push_render_options(&mut self, render_options: RenderOptions) {
        self.render_options_stack.push(self.render_options);

        self.render_options = self.render_options.merge_with(render_options);
    }

    fn pop_render_options(&mut self) {
        self.render_options =
            self.render_options_stack.pop().unwrap_or_else(|| panic!("The render options stack is empty"));
    }

    fn push_text_options(&mut self, text_options: TextOptions) {
        self.text_options_stack.push(self.text_options);

        self.text_options = self.text_options.merge_with(text_options);
    }

    fn pop_text_options(&mut self) {
        self.text_options =
            self.text_options_stack.pop().unwrap_or_else(|| panic!("The text options stack is empty"));
    }

    fn as_drawing_context_impl_with_effects(
        &mut self,
    ) -> Option<&mut dyn ferroui_rendering_contracts::platform::IDrawingContextImplWithEffects> {
        Some(self)
    }

    fn as_drawing_context_with_acrylic_like_support(
        &mut self,
    ) -> Option<&mut dyn ferroui_rendering_contracts::platform::IDrawingContextWithAcrylicLikeSupport> {
        Some(self)
    }

    fn as_drawing_context_impl_with_layer_effects(
        &mut self,
    ) -> Option<&mut dyn ferroui_rendering_contracts::platform::IDrawingContextImplWithLayerEffects> {
        Some(self)
    }

    fn as_drawing_context_impl_with_fragments(
        &mut self,
    ) -> Option<&mut dyn ferroui_rendering_contracts::platform::IDrawingContextImplWithFragments> {
        match self.keeps_fragments() {
            true => Some(self),
            false => None,
        }
    }

    #[cfg(feature = "media3d")]
    fn as_drawing_context_impl_with_scene_3d(
        &mut self,
    ) -> Option<&mut dyn ferroui_rendering_contracts::platform::IDrawingContextImplWithScene3D> {
        Some(self)
    }

    fn get_feature(&mut self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
        None
    }

    fn prefers_primitive_batches(&self) -> bool {
        false
    }

    fn draw_primitive_batches(&mut self, batches: &[ferroui_rendering_contracts::rendering::UiPrimitiveBatch<'_>]) {
        use ferroui_rendering_contracts::rendering::{
            rgba_f32_to_color, UiPrimitiveBatch, UI_QUAD_HAS_BORDER, UI_QUAD_HAS_FILL, UI_QUAD_IS_ROUNDED,
        };

        if batches.is_empty() {
            return;
        }
        let saved_transform = self.transform();
        let mut current_transform = saved_transform;
        let ctx_opacity = if self.uses_opacity_layer() { 1.0 } else { self.current_opacity };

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
                        let local = Rect::new(quad.bounds[0] as f64, quad.bounds[1] as f64, w, h);
                        let rrect = quad.rounded_rect();
                        let is_rounded = (quad.flags & UI_QUAD_IS_ROUNDED) != 0;
                        let border_pad = if (quad.flags & UI_QUAD_HAS_BORDER) != 0 {
                            (quad.border_width as f64) * 0.5
                        } else {
                            0.0
                        };
                        if !self.is_clipped_out(local.inflate(border_pad)) {
                            let transform = self.device_transform();
                            let anti_alias = self.anti_alias();
                            let kurbo_rect = to_kurbo_rect(local);

                            if (quad.flags & UI_QUAD_HAS_FILL) != 0 {
                                let c = rgba_f32_to_color(quad.fill_rgba);
                                let alpha = (c.a as f64 / 255.0) * (quad.opacity as f64) * ctx_opacity;
                                let color = AlphaColor::from_rgba8(
                                    c.r,
                                    c.g,
                                    c.b,
                                    (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
                                );
                                let paint = VelloScenePaint {
                                    brush: VelloSceneBrush::Solid(color),
                                    transform: Affine::IDENTITY,
                                };
                                self.start_with_backdrop();
                                let sink = self.scene();
                                if is_rounded {
                                    let allow_pre_flatten = sink.rendering_mode() != VelloRenderingMode::Gpu;
                                    with_flattened_rounded_rect(rrect, transform, allow_pre_flatten, |path, path_transform| {
                                        Self::fill_with_adjusted_paint(
                                            sink,
                                            path,
                                            Fill::NonZero,
                                            transform,
                                            path_transform,
                                            &paint,
                                            anti_alias,
                                        );
                                    });
                                } else {
                                    sink.fill_rect(
                                        kurbo_rect,
                                        transform,
                                        &paint,
                                        BlendMode::default(),
                                        anti_alias,
                                    );
                                }
                            }

                            if (quad.flags & UI_QUAD_HAS_BORDER) != 0 && quad.border_width > 0.0 {
                                let c = rgba_f32_to_color(quad.border_rgba);
                                let alpha = (c.a as f64 / 255.0) * (quad.opacity as f64) * ctx_opacity;
                                let color = AlphaColor::from_rgba8(
                                    c.r,
                                    c.g,
                                    c.b,
                                    (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
                                );
                                let paint = VelloScenePaint {
                                    brush: VelloSceneBrush::Solid(color),
                                    transform: Affine::IDENTITY,
                                };
                                let thickness = quad.border_width as f64;
                                let half = thickness * 0.5;
                                let rad = rrect.radii_top_left.x;
                                let uniform_circular = !is_rounded
                                    || (rad > 0.0
                                        && [
                                            rrect.radii_top_left,
                                            rrect.radii_top_right,
                                            rrect.radii_bottom_right,
                                            rrect.radii_bottom_left,
                                        ]
                                        .iter()
                                        .all(|v| v.x == rad && v.y == rad)
                                        && 2.0 * rad <= local.width
                                        && 2.0 * rad <= local.height);
                                self.start_with_backdrop();
                                let sink = self.scene();
                                if uniform_circular {
                                    let allow_pre_flatten = sink.rendering_mode() != VelloRenderingMode::Gpu;
                                    let outer = if is_rounded {
                                        let ov = Vector::new(rad + half, rad + half);
                                        RoundedRect {
                                            rect: Rect::new(
                                                local.x - half,
                                                local.y - half,
                                                local.width + thickness,
                                                local.height + thickness,
                                            ),
                                            radii_top_left: ov,
                                            radii_top_right: ov,
                                            radii_bottom_right: ov,
                                            radii_bottom_left: ov,
                                        }
                                    } else {
                                        RoundedRect::from_rect(Rect::new(
                                            local.x - half,
                                            local.y - half,
                                            local.width + thickness,
                                            local.height + thickness,
                                        ))
                                    };
                                    let inner = (thickness < local.width && thickness < local.height).then(|| {
                                        let inner_rect = Rect::new(
                                            local.x + half,
                                            local.y + half,
                                            local.width - thickness,
                                            local.height - thickness,
                                        );
                                        let inner_rad = if is_rounded { (rad - half).max(0.0) } else { 0.0 };
                                        if inner_rad > 0.0 {
                                            let iv = Vector::new(inner_rad, inner_rad);
                                            RoundedRect {
                                                rect: inner_rect,
                                                radii_top_left: iv,
                                                radii_top_right: iv,
                                                radii_bottom_right: iv,
                                                radii_bottom_left: iv,
                                            }
                                        } else {
                                            RoundedRect::from_rect(inner_rect)
                                        }
                                    });
                                    with_flattened_rounded_rect_ring(
                                        outer,
                                        inner,
                                        transform,
                                        allow_pre_flatten,
                                        |path, path_transform| {
                                            Self::fill_with_adjusted_paint(
                                                sink,
                                                path,
                                                Fill::NonZero,
                                                transform,
                                                path_transform,
                                                &paint,
                                                anti_alias,
                                            );
                                        },
                                    );
                                } else {
                                    let stroke = kurbo::Stroke::new(thickness);
                                    let path = rounded_rect_path(rrect);
                                    sink.stroke(&path, &stroke, transform, &paint, anti_alias);
                                }
                            }
                        }

                        if clip.is_some() {
                            self.pop_clip();
                        }
                    }
                }
                other => {
                    let single = match other {
                        UiPrimitiveBatch::Shadows(s) => UiPrimitiveBatch::Shadows(s),
                        UiPrimitiveBatch::GlyphRuns { font_key, items } => {
                            UiPrimitiveBatch::GlyphRuns { font_key: *font_key, items }
                        }
                        UiPrimitiveBatch::Sprites { texture_key, items } => {
                            UiPrimitiveBatch::Sprites { texture_key: *texture_key, items }
                        }
                        UiPrimitiveBatch::Quads(_) => unreachable!(),
                    };
                    if current_transform != saved_transform {
                        self.set_transform(saved_transform);
                    }
                    ferroui_rendering_contracts::rendering::replay_primitive_batches_default(self, &[single]);
                    current_transform = self.transform();
                }
            }
        }

        if current_transform != saved_transform {
            self.set_transform(saved_transform);
        }
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn dispose(&mut self) {
        if self.disposed {
            return;
        }
        self.disposed = true;

        // States the caller left pushed end with the frame, as the canvas of
        // Skia restores them.
        for (_, paint_wrapper) in std::mem::take(&mut self.mask_stack) {
            paint_wrapper.dispose();
        }
        while !self.state_stack.is_empty() {
            self.restore();
        }

        // A target nothing was drawn to keeps what it held.
        if let Some(composes) = self.backdrop.as_ref().map(|backdrop| backdrop.composes_over_target) {
            if composes && self.scene().capabilities().retained_targets {
                self.backdrop = None;
                self.scene().retain_target(&[]);
            } else {
                self.start_with_backdrop();
            }
        }

        // The recording of the scene: the life of the context up to here.
        // The contexts of intermediate surfaces that were drawn meanwhile
        // are counted in it too.
        if let Some(created) = self.created {
            crate::perf::add_time(crate::perf::Phase::Scene, created.elapsed());
        }

        if let (Some(mut sink), Some(on_finished)) = (self.sink.take(), self.on_finished.take()) {
            on_finished(&mut *sink);
            if let Some(recycler) = self.sink_recycler.take() {
                sink.reset();
                recycler(sink);
            }
        }

        for disposable in std::mem::take(&mut self.disposables) {
            disposable();
        }
    }
}

/// A paint and what has to surround the drawing with it.
///
/// The paint wrapper of the Skia backend holds a paint of Skia, which can
/// compose shaders and sample an image as nothing beside itself; a paint of
/// a scene of this backend is one brush, so what such a paint of Skia does
/// in one is listed here and drawn in steps
/// ([`DrawingContextImpl::draw_with`]).
pub(crate) struct PaintWrapper {
    /// The paint, or `None` when the brush paints nothing.
    paint: Option<VelloScenePaint>,
    /// A color that is drawn before the paint, under it.
    underlay: Option<AlphaColor<Srgb>>,
    /// The opacity the underlay and the paint are composed with as one.
    layer_opacity: Option<f32>,
    /// What the paint is limited to, as a rectangle and its transform into the
    /// space of the shape (so the sink can take `push_clip_rect`).
    clip: Option<(kurbo::Rect, Affine)>,
}

impl PaintWrapper {
    fn new() -> Self {
        Self { paint: None, underlay: None, layer_opacity: None, clip: None }
    }

    /// Releases what the paint holds.
    fn dispose(self) {}
}
