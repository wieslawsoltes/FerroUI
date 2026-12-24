//! A surface that draws nothing (`GATE_SURFACE=none`): the commit of the UI thread, the walk of the
//! render thread, its batches and its bounds, up to the call that would draw, and nothing of what
//! draws. Nearly all of the render thread on a raster framebuffer is the rasterizer, which no window
//! on a GPU runs; here a change of the framework is not hidden behind it.
//!
//! What the elements are made of comes from the backend of the build (geometries, glyph runs with
//! their true bounds, bitmaps, regions), so that everything before the drawing is what a window
//! does. Only the target, its layers and their drawing contexts are empty. They answer the
//! compositor as those of a window on the GPU do: the frame is drawn into a layer, the dirty
//! rectangles are drawn one at a time, and effects are supported.

use ferroui_base::media::effects::IEffect;
use ferroui_base::media::imaging::{BitmapBlendingMode, BitmapEncoderOptions, BitmapInterpolationMode};
use ferroui_base::media::text_formatting::GlyphInfo;
use ferroui_base::media::{
    BoxShadows, Color, ColorMatrix, ColorMatrixAlphaMode, ConvolveMatrix, FillRule, GeometryCombineMode, GlyphRun,
    GlyphTypeface, IBrush, IExperimentalAcrylicMaterial, IPen, RenderOptions, TextOptions,
};
use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::platform::{
    AlphaFormat, IBitmapImpl, IDrawingContextImpl, IDrawingContextImplWithEffects, IDrawingContextImplWithLayerEffects,
    IDrawingContextLayerImpl, IDrawingContextWithAcrylicLikeSupport, IGeometryImpl, IGlyphRunImpl,
    IOptionalFeatureProvider, IPlatformGraphicsContext, IPlatformRenderInterface, IPlatformRenderInterfaceContext,
    IPlatformRenderInterfaceRegion, IRenderTarget, IRenderTargetBitmapImpl, IStreamGeometryBuilder,
    IWriteableBitmapImpl, LightingParameters, MultiplyLayerFactors, PixelFormat, PixelOperation,
    RenderTargetDrawingContextProperties, RenderTargetProperties, RenderTargetSceneInfo, SharedBitmapImpl,
};
use ferroui_base::{Matrix, PixelSize, Point, Rect, RoundedRect, Vector};
use std::any::{Any, TypeId};
use std::cell::Cell;
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::Arc;

/// The surface of the window: it counts the frames it was given.
pub struct NothingSurface {
    frames: Arc<AtomicU32>,
}

impl NothingSurface {
    pub fn new(frames: Arc<AtomicU32>) -> Self {
        Self { frames }
    }
}

impl IPlatformRenderSurface for NothingSurface {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The render interface of the build as it is, or, with `GATE_SURFACE=none`, with a context whose
/// targets draw nothing.
pub fn chosen(inner: Rc<dyn IPlatformRenderInterface>) -> Rc<dyn IPlatformRenderInterface> {
    if super::surface() == "none" { Rc::new(NothingInterface { inner }) } else { inner }
}

/// The render interface of the build, with a context whose targets draw nothing.
struct NothingInterface {
    inner: Rc<dyn IPlatformRenderInterface>,
}

impl IPlatformRenderInterface for NothingInterface {
    fn create_ellipse_geometry(&self, rect: Rect) -> Arc<dyn IGeometryImpl> {
        self.inner.create_ellipse_geometry(rect)
    }

    fn create_line_geometry(&self, p1: Point, p2: Point) -> Arc<dyn IGeometryImpl> {
        self.inner.create_line_geometry(p1, p2)
    }

    fn create_rectangle_geometry(&self, rect: Rect) -> Arc<dyn IGeometryImpl> {
        self.inner.create_rectangle_geometry(rect)
    }

    fn create_stream_geometry_builder(&self, source: Option<&dyn IGeometryImpl>) -> Box<dyn IStreamGeometryBuilder> {
        self.inner.create_stream_geometry_builder(source)
    }

    fn create_geometry_group(&self, fill_rule: FillRule, children: &[Arc<dyn IGeometryImpl>]) -> Arc<dyn IGeometryImpl> {
        self.inner.create_geometry_group(fill_rule, children)
    }

    fn create_combined_geometry(
        &self,
        combine_mode: GeometryCombineMode,
        g1: Arc<dyn IGeometryImpl>,
        g2: Arc<dyn IGeometryImpl>,
    ) -> Arc<dyn IGeometryImpl> {
        self.inner.create_combined_geometry(combine_mode, g1, g2)
    }

    fn build_glyph_run_geometry(&self, glyph_run: &GlyphRun) -> Arc<dyn IGeometryImpl> {
        self.inner.build_glyph_run_geometry(glyph_run)
    }

    fn try_build_glyph_run_geometry(&self, glyph_run: &GlyphRun) -> Option<Arc<dyn IGeometryImpl>> {
        self.inner.try_build_glyph_run_geometry(glyph_run)
    }

    fn create_glyph_run(
        &self,
        glyph_typeface: &Rc<GlyphTypeface>,
        font_rendering_em_size: f64,
        glyph_infos: &[GlyphInfo],
        baseline_origin: Point,
    ) -> Arc<dyn IGlyphRunImpl> {
        self.inner.create_glyph_run(glyph_typeface, font_rendering_em_size, glyph_infos, baseline_origin)
    }

    fn create_render_target_bitmap(&self, size: PixelSize, dpi: Vector) -> Arc<dyn IRenderTargetBitmapImpl> {
        self.inner.create_render_target_bitmap(size, dpi)
    }

    fn create_writeable_bitmap(
        &self,
        size: PixelSize,
        dpi: Vector,
        format: PixelFormat,
        alpha_format: AlphaFormat,
    ) -> Arc<dyn IWriteableBitmapImpl> {
        self.inner.create_writeable_bitmap(size, dpi, format, alpha_format)
    }

    fn load_bitmap_from_file(&self, file_name: &str) -> Result<Arc<SharedBitmapImpl>> {
        self.inner.load_bitmap_from_file(file_name)
    }

    fn load_bitmap(&self, stream: &mut dyn Read) -> Result<Arc<SharedBitmapImpl>> {
        self.inner.load_bitmap(stream)
    }

    fn load_writeable_bitmap_to_width(
        &self,
        stream: &mut dyn Read,
        width: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> Result<Arc<dyn IWriteableBitmapImpl>> {
        self.inner.load_writeable_bitmap_to_width(stream, width, interpolation_mode)
    }

    fn load_writeable_bitmap_to_height(
        &self,
        stream: &mut dyn Read,
        height: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> Result<Arc<dyn IWriteableBitmapImpl>> {
        self.inner.load_writeable_bitmap_to_height(stream, height, interpolation_mode)
    }

    fn load_writeable_bitmap_from_file(&self, file_name: &str) -> Result<Arc<dyn IWriteableBitmapImpl>> {
        self.inner.load_writeable_bitmap_from_file(file_name)
    }

    fn load_writeable_bitmap(&self, stream: &mut dyn Read) -> Result<Arc<dyn IWriteableBitmapImpl>> {
        self.inner.load_writeable_bitmap(stream)
    }

    fn load_bitmap_to_width(
        &self,
        stream: &mut dyn Read,
        width: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> Result<Arc<SharedBitmapImpl>> {
        self.inner.load_bitmap_to_width(stream, width, interpolation_mode)
    }

    fn load_bitmap_to_height(
        &self,
        stream: &mut dyn Read,
        height: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> Result<Arc<SharedBitmapImpl>> {
        self.inner.load_bitmap_to_height(stream, height, interpolation_mode)
    }

    fn resize_bitmap(
        &self,
        bitmap_impl: &dyn IBitmapImpl,
        destination_size: PixelSize,
        interpolation_mode: BitmapInterpolationMode,
    ) -> Arc<SharedBitmapImpl> {
        self.inner.resize_bitmap(bitmap_impl, destination_size, interpolation_mode)
    }

    fn load_bitmap_from_pixels(
        &self,
        format: PixelFormat,
        alpha_format: AlphaFormat,
        data: &[u8],
        size: PixelSize,
        dpi: Vector,
        stride: i32,
    ) -> Arc<SharedBitmapImpl> {
        self.inner.load_bitmap_from_pixels(format, alpha_format, data, size, dpi, stride)
    }

    fn create_backend_context(
        &self,
        _graphics_api_context: Option<Rc<dyn IPlatformGraphicsContext>>,
    ) -> Rc<dyn IPlatformRenderInterfaceContext> {
        Rc::new(NothingContext)
    }

    fn supports_individual_round_rects(&self) -> bool {
        self.inner.supports_individual_round_rects()
    }

    fn supports_open_gl(&self) -> bool {
        self.inner.supports_open_gl()
    }

    fn supports_vulkan(&self) -> bool {
        self.inner.supports_vulkan()
    }

    fn supports_dawn(&self) -> bool {
        self.inner.supports_dawn()
    }

    fn supports_compositing_layers(&self) -> bool {
        self.inner.supports_compositing_layers()
    }

    fn default_alpha_format(&self) -> AlphaFormat {
        self.inner.default_alpha_format()
    }

    fn default_pixel_format(&self) -> PixelFormat {
        self.inner.default_pixel_format()
    }

    fn is_supported_bitmap_pixel_format(&self, format: PixelFormat) -> bool {
        self.inner.is_supported_bitmap_pixel_format(format)
    }

    fn supports_regions(&self) -> bool {
        self.inner.supports_regions()
    }

    fn create_region(&self) -> Rc<dyn IPlatformRenderInterfaceRegion> {
        self.inner.create_region()
    }
}

/// The context of the render thread.
struct NothingContext;

impl IOptionalFeatureProvider for NothingContext {
    fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
        None
    }
}

impl IPlatformRenderInterfaceContext for NothingContext {
    fn create_render_target(&self, surfaces: &[Arc<dyn IPlatformRenderSurface>]) -> Rc<dyn IRenderTarget> {
        let surface = surfaces.iter().find_map(|surface| (**surface).as_any().downcast_ref::<NothingSurface>());
        let surface = surface.expect("the window of the gate has the surface that draws nothing");
        Rc::new(NothingTarget { frames: surface.frames.clone(), is_begun: Cell::new(false) })
    }

    fn create_offscreen_render_target(
        &self,
        pixel_size: PixelSize,
        scaling: Vector,
        _enable_text_antialiasing: bool,
    ) -> Rc<dyn IDrawingContextLayerImpl> {
        Rc::new(NothingLayer::new(pixel_size, scaling * 96.0))
    }

    fn is_lost(&self) -> bool {
        false
    }

    fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize> {
        None
    }

    fn dispose(&self) {}
}

/// The target of the window.
struct NothingTarget {
    frames: Arc<AtomicU32>,
    /// A drawing context was made: only then a target on a GPU knows what draws it.
    is_begun: Cell<bool>,
}

impl IRenderTarget for NothingTarget {
    fn properties(&self) -> RenderTargetProperties {
        RenderTargetProperties::default()
    }

    fn create_drawing_context(
        &self,
        _scene_info: &RenderTargetSceneInfo,
    ) -> (Box<dyn IDrawingContextImpl>, RenderTargetDrawingContextProperties) {
        self.is_begun.set(true);
        let context = NothingDrawingContext { frames: Some(self.frames.clone()), transform: Matrix::IDENTITY };
        (Box::new(context), RenderTargetDrawingContextProperties::default())
    }

    fn prepare_frame_ahead(&self, _scene_info: &RenderTargetSceneInfo) -> bool {
        true
    }

    fn clips_regions_per_draw(&self) -> bool {
        self.is_begun.get()
    }

    fn dispose(&self) {}
}

/// A layer: a size and a version.
struct NothingLayer {
    pixel_size: PixelSize,
    dpi: Vector,
    version: AtomicI32,
}

impl NothingLayer {
    fn new(pixel_size: PixelSize, dpi: Vector) -> Self {
        Self { pixel_size, dpi, version: AtomicI32::new(1) }
    }
}

impl IBitmapImpl for NothingLayer {
    fn dpi(&self) -> Vector {
        self.dpi
    }

    fn pixel_size(&self) -> PixelSize {
        self.pixel_size
    }

    fn version(&self) -> i32 {
        self.version.load(Ordering::Relaxed)
    }

    fn save(&self, _stream: &mut dyn Write, _options: &BitmapEncoderOptions) -> Result<()> {
        Err(Error::new(ErrorKind::Unsupported, "nothing was drawn"))
    }

    fn dispose(&self) {}

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDrawingContextLayerImpl for NothingLayer {
    fn blit(&self, _context: &mut dyn IDrawingContextImpl) {}

    fn can_blit(&self) -> bool {
        true
    }

    fn blit_replacing(&self, _context: &mut dyn IDrawingContextImpl) -> bool {
        true
    }

    fn is_corrupted(&self) -> bool {
        false
    }

    fn create_drawing_context(&self) -> Box<dyn IDrawingContextImpl> {
        self.version.fetch_add(1, Ordering::Relaxed);
        Box::new(NothingDrawingContext { frames: None, transform: Matrix::IDENTITY })
    }

    fn create_shared_snapshot(&self) -> Arc<SharedBitmapImpl> {
        Arc::new(NothingLayer::new(self.pixel_size, self.dpi))
    }
}

/// A drawing context that keeps its transform, which is read back, and does nothing else.
struct NothingDrawingContext {
    /// The count of the frames, for the context of the window: the frame is presented when its
    /// context ends.
    frames: Option<Arc<AtomicU32>>,
    transform: Matrix,
}

impl IDrawingContextImpl for NothingDrawingContext {
    fn transform(&self) -> Matrix {
        self.transform
    }

    fn set_transform(&mut self, value: Matrix) {
        self.transform = value;
    }

    fn clear(&mut self, _color: Color) {}

    fn draw_color(&mut self, _color: Color, _blend: BitmapBlendingMode) {}

    fn draw_bitmap(&mut self, _source: &dyn IBitmapImpl, _opacity: f64, _source_rect: Rect, _dest_rect: Rect) {}

    fn draw_bitmap_with_mask(
        &mut self,
        _source: &dyn IBitmapImpl,
        _opacity_mask: &dyn IBrush,
        _opacity_mask_rect: Rect,
        _dest_rect: Rect,
    ) {
    }

    fn draw_line(&mut self, _pen: Option<&dyn IPen>, _p1: Point, _p2: Point) {}

    fn draw_geometry(&mut self, _brush: Option<&dyn IBrush>, _pen: Option<&dyn IPen>, _geometry: &dyn IGeometryImpl) {}

    fn draw_rectangle(
        &mut self,
        _brush: Option<&dyn IBrush>,
        _pen: Option<&dyn IPen>,
        _rect: RoundedRect,
        _box_shadows: &BoxShadows,
    ) {
    }

    fn draw_region(
        &mut self,
        _brush: Option<&dyn IBrush>,
        _pen: Option<&dyn IPen>,
        _region: &dyn IPlatformRenderInterfaceRegion,
    ) {
    }

    fn draw_ellipse(&mut self, _brush: Option<&dyn IBrush>, _pen: Option<&dyn IPen>, _rect: Rect) {}

    fn draw_glyph_run(&mut self, _foreground: Option<&dyn IBrush>, _glyph_run: &dyn IGlyphRunImpl) {}

    fn create_layer(&mut self, size: PixelSize) -> Rc<dyn IDrawingContextLayerImpl> {
        Rc::new(NothingLayer::new(size, Vector::new(96.0, 96.0)))
    }

    fn push_clip(&mut self, _clip: Rect) {}

    fn push_clip_rounded(&mut self, _clip: RoundedRect) {}

    fn push_clip_region(&mut self, _region: &dyn IPlatformRenderInterfaceRegion) {}

    fn pop_clip(&mut self) {}

    fn push_layer(&mut self, _bounds: Rect) {}

    fn pop_layer(&mut self) {}

    fn try_push_compositing_layer(&mut self, _blend: BitmapBlendingMode, _opacity: f64, _bounds: Rect) -> bool {
        true
    }

    fn pop_compositing_layer(&mut self) {}

    fn push_opacity(&mut self, _opacity: f64, _bounds: Option<Rect>) {}

    fn pop_opacity(&mut self) {}

    fn push_opacity_mask(&mut self, _mask: &dyn IBrush, _bounds: Rect) {}

    fn pop_opacity_mask(&mut self) {}

    fn push_geometry_clip(&mut self, _clip: &dyn IGeometryImpl) {}

    fn pop_geometry_clip(&mut self) {}

    fn push_render_options(&mut self, _render_options: RenderOptions) {}

    fn pop_render_options(&mut self) {}

    fn push_text_options(&mut self, _text_options: TextOptions) {}

    fn pop_text_options(&mut self) {}

    fn get_feature(&mut self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
        None
    }

    fn as_drawing_context_impl_with_effects(&mut self) -> Option<&mut dyn IDrawingContextImplWithEffects> {
        Some(self)
    }

    fn as_drawing_context_impl_with_layer_effects(&mut self) -> Option<&mut dyn IDrawingContextImplWithLayerEffects> {
        Some(self)
    }

    fn as_drawing_context_with_acrylic_like_support(&mut self) -> Option<&mut dyn IDrawingContextWithAcrylicLikeSupport> {
        Some(self)
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn dispose(&mut self) {
        if let Some(frames) = self.frames.take() {
            frames.fetch_add(1, Ordering::SeqCst);
        }
    }
}

impl IDrawingContextImplWithEffects for NothingDrawingContext {
    fn push_effect(&mut self, _clip_rect: Option<Rect>, _effect: &dyn IEffect) {}

    fn pop_effect(&mut self) {}
}

impl IDrawingContextImplWithLayerEffects for NothingDrawingContext {
    fn push_blend_layer(&mut self, _bounds: Rect, _mode: BitmapBlendingMode) {}

    fn pop_blend_layer(&mut self) {}

    fn push_color_matrix_layer(&mut self, _bounds: Rect, _matrix: &ColorMatrix, _alpha_mode: ColorMatrixAlphaMode) {}

    fn pop_color_matrix_layer(&mut self) {}

    fn push_multiply_layer(&mut self, _bounds: Rect, _factors: &MultiplyLayerFactors) {}

    fn pop_multiply_layer(&mut self) {}

    fn push_convolve_matrix_layer(&mut self, _bounds: Rect, _convolution: &ConvolveMatrix) {}

    fn pop_convolve_matrix_layer(&mut self) {}

    fn draw_lighting(&mut self, _rect: Rect, _lighting: &LightingParameters) -> bool {
        true
    }

    fn push_lighting_multiply_layer(&mut self, _bounds: Rect, _lighting: &LightingParameters) -> bool {
        true
    }

    fn push_pixel_operation(&mut self, _bounds: Rect, _operation: &PixelOperation) -> bool {
        true
    }
}

impl IDrawingContextWithAcrylicLikeSupport for NothingDrawingContext {
    fn draw_rectangle_with_material(&mut self, _material: &dyn IExperimentalAcrylicMaterial, _rect: RoundedRect) {}
}
