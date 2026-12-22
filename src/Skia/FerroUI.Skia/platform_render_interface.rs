use crate::ensure_default_factories_registered;
use ferroui_base::media::imaging::BitmapInterpolationMode;
use ferroui_base::media::{FillRule, GeometryCombineMode, GlyphRun, GlyphTypeface};
use ferroui_base::media::text_formatting::GlyphInfo;
use ferroui_base::platform::{
    AlphaFormat, IBitmapImpl, IGeometryImpl, IGlyphRunImpl, IPlatformGraphicsContext,
    IPlatformRenderInterface, IPlatformRenderInterfaceContext, IPlatformRenderInterfaceRegion,
    IRenderTargetBitmapImpl, IStreamGeometryBuilder, IWriteableBitmapImpl, PixelFormat,
    SharedBitmapImpl,
};
use ferroui_base::{PixelSize, Point, Rect, Vector};
use ferroui_skia_core::gpu::ISkiaGpuFactory;
use std::io::{self, Read};
use std::ops::Deref;
use std::rc::Rc;
use std::sync::Arc;

/// Skia platform render interface.
///
/// Thin facade over [`ferroui_skia_core::PlatformRenderInterface`] that automatically registers
/// the GPU driver factories compiled into `ferroui-skia` on first construction.
pub struct PlatformRenderInterface {
    inner: ferroui_skia_core::PlatformRenderInterface,
}

impl PlatformRenderInterface {
    /// Creates the render interface.
    pub fn new(max_resource_bytes: Option<i64>, use_stencil_buffers: Option<bool>) -> Self {
        ensure_default_factories_registered();
        Self {
            inner: ferroui_skia_core::PlatformRenderInterface::new(
                max_resource_bytes,
                use_stencil_buffers,
            ),
        }
    }

    /// Creates the render interface with an explicit list of GPU factories instead of querying the
    /// process-wide factory registry.
    pub fn with_gpu_factories(
        max_resource_bytes: Option<i64>,
        use_stencil_buffers: Option<bool>,
        factories: Vec<Arc<dyn ISkiaGpuFactory>>,
    ) -> Self {
        Self {
            inner: ferroui_skia_core::PlatformRenderInterface::with_gpu_factories(
                max_resource_bytes,
                use_stencil_buffers,
                factories,
            ),
        }
    }

    /// Returns the underlying core render interface.
    pub fn inner(&self) -> &ferroui_skia_core::PlatformRenderInterface {
        &self.inner
    }

    /// Whether this Skia render interface has Graphite Dawn (WebGPU) support registered (`#2416`).
    #[cfg(feature = "dawn-interop")]
    pub fn supports_dawn_backend(&self) -> bool {
        self.inner.supports_dawn_backend()
    }
}

impl Default for PlatformRenderInterface {
    fn default() -> Self {
        Self::new(None, None)
    }
}

impl Deref for PlatformRenderInterface {
    type Target = ferroui_skia_core::PlatformRenderInterface;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl IPlatformRenderInterface for PlatformRenderInterface {
    fn supports_compositing_layers(&self) -> bool {
        self.inner.supports_compositing_layers()
    }

    fn create_ellipse_geometry(&self, rect: Rect) -> Arc<dyn IGeometryImpl> {
        self.inner.create_ellipse_geometry(rect)
    }

    fn create_line_geometry(&self, p1: Point, p2: Point) -> Arc<dyn IGeometryImpl> {
        self.inner.create_line_geometry(p1, p2)
    }

    fn create_rectangle_geometry(&self, rect: Rect) -> Arc<dyn IGeometryImpl> {
        self.inner.create_rectangle_geometry(rect)
    }

    fn create_stream_geometry_builder(
        &self,
        source: Option<&dyn IGeometryImpl>,
    ) -> Box<dyn IStreamGeometryBuilder> {
        self.inner.create_stream_geometry_builder(source)
    }

    fn create_geometry_group(
        &self,
        fill_rule: FillRule,
        children: &[Arc<dyn IGeometryImpl>],
    ) -> Arc<dyn IGeometryImpl> {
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

    fn create_glyph_run(
        &self,
        glyph_typeface: &Rc<GlyphTypeface>,
        font_rendering_em_size: f64,
        glyph_infos: &[GlyphInfo],
        baseline_origin: Point,
    ) -> Arc<dyn IGlyphRunImpl> {
        self.inner
            .create_glyph_run(glyph_typeface, font_rendering_em_size, glyph_infos, baseline_origin)
    }

    fn create_render_target_bitmap(
        &self,
        size: PixelSize,
        dpi: Vector,
    ) -> Arc<dyn IRenderTargetBitmapImpl> {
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

    fn load_bitmap_from_file(&self, file_name: &str) -> io::Result<Arc<SharedBitmapImpl>> {
        self.inner.load_bitmap_from_file(file_name)
    }

    fn load_bitmap(&self, stream: &mut dyn Read) -> io::Result<Arc<SharedBitmapImpl>> {
        self.inner.load_bitmap(stream)
    }

    fn load_writeable_bitmap_to_width(
        &self,
        stream: &mut dyn Read,
        width: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> io::Result<Arc<dyn IWriteableBitmapImpl>> {
        self.inner.load_writeable_bitmap_to_width(stream, width, interpolation_mode)
    }

    fn load_writeable_bitmap_to_height(
        &self,
        stream: &mut dyn Read,
        height: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> io::Result<Arc<dyn IWriteableBitmapImpl>> {
        self.inner.load_writeable_bitmap_to_height(stream, height, interpolation_mode)
    }

    fn load_writeable_bitmap_from_file(
        &self,
        file_name: &str,
    ) -> io::Result<Arc<dyn IWriteableBitmapImpl>> {
        self.inner.load_writeable_bitmap_from_file(file_name)
    }

    fn load_writeable_bitmap(
        &self,
        stream: &mut dyn Read,
    ) -> io::Result<Arc<dyn IWriteableBitmapImpl>> {
        self.inner.load_writeable_bitmap(stream)
    }

    fn load_bitmap_to_width(
        &self,
        stream: &mut dyn Read,
        width: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> io::Result<Arc<SharedBitmapImpl>> {
        self.inner.load_bitmap_to_width(stream, width, interpolation_mode)
    }

    fn load_bitmap_to_height(
        &self,
        stream: &mut dyn Read,
        height: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> io::Result<Arc<SharedBitmapImpl>> {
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
        graphics_api_context: Option<Rc<dyn IPlatformGraphicsContext>>,
    ) -> Rc<dyn IPlatformRenderInterfaceContext> {
        self.inner.create_backend_context(graphics_api_context)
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
