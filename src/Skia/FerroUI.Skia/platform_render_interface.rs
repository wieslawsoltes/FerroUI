use crate::combined_geometry_impl::CombinedGeometryImpl;
use crate::ellipse_geometry_impl::EllipseGeometryImpl;
use crate::geometry_group_impl::GeometryGroupImpl;
use crate::gpu::ISkiaGpu;
use crate::immutable_bitmap::ImmutableBitmap;
use crate::line_geometry_impl::LineGeometryImpl;
#[cfg(feature = "metal")]
use crate::metal::IMetalDevice;
use crate::rectangle_geometry_impl::RectangleGeometryImpl;
use crate::render_target_bitmap_impl::RenderTargetBitmapImpl;
use crate::skia_backend_context::SkiaContext;
use crate::skia_region_impl::SkiaRegionImpl;
use crate::skia_sharp_extensions::to_pixel_format;
use crate::simple_geometry_impl::SimpleGeometryImpl;
use crate::stream_geometry_builder::StreamGeometryBuilder;
use crate::writeable_bitmap_impl::WriteableBitmapImpl;
use ferroui_base::media::imaging::BitmapInterpolationMode;
use ferroui_base::media::{FillRule, GeometryCombineMode};
use ferroui_base::platform::{
    AlphaFormat, IBitmapImpl, IGeometryImpl, IOptionalFeatureProvider, IPlatformGraphicsContext,
    IPlatformRenderInterface, IPlatformRenderInterfaceContext, IPlatformRenderInterfaceRegion,
    IRenderTargetBitmapImpl, IStreamGeometryBuilder, IWriteableBitmapImpl, PixelFormat, PixelFormats,
};
use ferroui_base::{PixelSize, Point, Rect, Vector};
use crate::geometry_impl::FillPath;
use crate::glyph_run_impl::GlyphRunImpl;
use crate::skia_typeface::SkiaTypeface;
use ferroui_base::media::text_formatting::GlyphInfo;
use ferroui_base::media::{GlyphRun, GlyphTypeface};
use ferroui_base::platform::IGlyphRunImpl;
#[cfg(feature = "opengl")]
use ferroui_opengl::IGlContext;
#[cfg(feature = "vulkan-interop")]
use ferroui_vulkan::IVulkanPlatformGraphicsContext;
#[cfg(feature = "dawn-interop")]
use ferroui_dawn::IDawnPlatformGraphicsContext;
use skia_safe::{ColorType, FontHinting, PathBuilder};
use std::fs::File;
use std::io::{self, Read};
use std::rc::Rc;
use std::sync::Arc;

/// Skia platform render interface.
pub struct PlatformRenderInterface {
    #[cfg_attr(not(any(feature = "opengl", feature = "metal", feature = "vulkan-interop", feature = "dawn-interop")), allow(dead_code))]
    max_resource_bytes: Option<i64>,
    #[cfg_attr(not(any(feature = "opengl", feature = "metal", feature = "vulkan-interop")), allow(dead_code))]
    use_stencil_buffers: Option<bool>,
    default_pixel_format: PixelFormat,
}

impl PlatformRenderInterface {
    /// Creates the render interface.
    ///
    /// `max_resource_bytes` limits the GPU memory Skia caches and
    /// `use_stencil_buffers` opts into stencil-based path rendering; both
    /// only matter for GPU contexts.
    pub fn new(max_resource_bytes: Option<i64>, use_stencil_buffers: Option<bool>) -> Self {
        // Skia's caches and the GPU contexts in the memory diagnostics of the developer tools (#1909).
        #[cfg(ferro_memory_diagnostics)]
        crate::memory_counters::register();
        #[cfg(feature = "async-bitmap-decode")]
        ferroui_base::platform::set_backend_bitmap_decoder(&BITMAP_DECODER);
        Self { max_resource_bytes, use_stencil_buffers, default_pixel_format: to_pixel_format(ColorType::N32) }
    }

    /// Creates the Skia GPU for a platform graphics context.
    ///
    /// # Panics
    /// Panics when the graphics context is of a kind the backend cannot
    /// render with.
    fn create_gpu(&self, graphics_context: &Rc<dyn IPlatformGraphicsContext>) -> Rc<dyn ISkiaGpu> {
        let features: &dyn IOptionalFeatureProvider = &**graphics_context;

        if let Some(skia_gpu) = features.try_get::<dyn ISkiaGpu>() {
            return skia_gpu;
        }

        #[cfg(feature = "opengl")]
        if let Some(gl) = features.try_get::<dyn IGlContext>() {
            return Self::create_gl_gpu(gl, self.max_resource_bytes, self.use_stencil_buffers);
        }

        #[cfg(feature = "metal")]
        if let Some(metal) = features.try_get::<dyn IMetalDevice>() {
            return Self::create_metal_gpu(metal, self.max_resource_bytes, self.use_stencil_buffers);
        }

        #[cfg(feature = "vulkan-interop")]
        if let Some(vulkan) = features.try_get::<dyn IVulkanPlatformGraphicsContext>() {
            return Self::create_vulkan_gpu(vulkan, self.max_resource_bytes, self.use_stencil_buffers);
        }

        #[cfg(feature = "dawn-interop")]
        if let Some(dawn) = features.try_get::<dyn IDawnPlatformGraphicsContext>() {
            return Self::create_dawn_gpu(dawn, self.max_resource_bytes);
        }

        panic!("Graphics context of type is not supported");
    }

    /// Whether this Skia render interface build has Graphite Dawn (WebGPU) support compiled in
    /// (`#2416`).
    #[cfg(feature = "dawn-interop")]
    pub fn supports_dawn_backend(&self) -> bool {
        cfg!(feature = "graphite-dawn")
    }

    #[cfg(feature = "graphite-dawn")]
    fn create_dawn_gpu(
        dawn: Rc<dyn IDawnPlatformGraphicsContext>,
        max_resource_bytes: Option<i64>,
    ) -> Rc<dyn ISkiaGpu> {
        crate::gpu::dawn::GraphiteDawnSkiaGpu::try_new(dawn, max_resource_bytes)
            .unwrap_or_else(|| panic!("Unable to create a Skia Graphite Dawn GPU context"))
    }

    #[cfg(all(feature = "dawn-interop", not(feature = "graphite-dawn")))]
    fn create_dawn_gpu(
        _dawn: Rc<dyn IDawnPlatformGraphicsContext>,
        _max_resource_bytes: Option<i64>,
    ) -> Rc<dyn ISkiaGpu> {
        panic!("Graphics context of type is not supported (enable feature `graphite-dawn`)");
    }

    /// Ganesh on Vulkan; with the feature `graphite-vulkan` Graphite first (#1365, #2404), unless
    /// `SkiaOptions::gpu_backend`, `FERROUI_SKIA_BACKEND=ganesh`, or legacy
    /// `FERROUI_SKIA_VULKAN=ganesh` asks for Ganesh, and Ganesh when Skia makes no Graphite context
    /// for the device: the fallback is a GPU, never the CPU.
    #[cfg(ferro_skia_vulkan)]
    fn create_vulkan_gpu(
        vulkan: Rc<dyn IVulkanPlatformGraphicsContext>,
        max_resource_bytes: Option<i64>,
        use_stencil_buffers: Option<bool>,
    ) -> Rc<dyn ISkiaGpu> {
        #[cfg(feature = "graphite-vulkan")]
        {
            let preference = crate::SkiaOptions::current().effective_gpu_backend();
            if crate::gpu::vulkan::selects_graphite_preference(preference) {
                if let Some(gpu) = crate::gpu::vulkan::GraphiteVulkanSkiaGpu::try_new(vulkan.clone(), max_resource_bytes) {
                    return gpu;
                }
            }
        }
        crate::gpu::vulkan::VulkanSkiaGpu::new(vulkan, max_resource_bytes, use_stencil_buffers)
    }

    #[cfg(all(feature = "vulkan-interop", not(ferro_skia_vulkan)))]
    fn create_vulkan_gpu(
        _vulkan: Rc<dyn IVulkanPlatformGraphicsContext>,
        _max_resource_bytes: Option<i64>,
        _use_stencil_buffers: Option<bool>,
    ) -> Rc<dyn ISkiaGpu> {
        panic!("Graphics context of type is not supported");
    }

    #[cfg(ferro_skia_ganesh_gl)]
    fn create_gl_gpu(
        gl: Rc<dyn IGlContext>,
        max_resource_bytes: Option<i64>,
        use_stencil_buffers: Option<bool>,
    ) -> Rc<dyn ISkiaGpu> {
        crate::gpu::open_gl::GlSkiaGpu::new(gl, max_resource_bytes, use_stencil_buffers)
    }

    #[cfg(all(feature = "opengl", not(ferro_skia_ganesh_gl)))]
    fn create_gl_gpu(
        _gl: Rc<dyn IGlContext>,
        _max_resource_bytes: Option<i64>,
        _use_stencil_buffers: Option<bool>,
    ) -> Rc<dyn ISkiaGpu> {
        panic!("Graphics context of type is not supported");
    }

    #[cfg(all(target_vendor = "apple", feature = "metal"))]
    fn create_metal_gpu(
        metal: Rc<dyn IMetalDevice>,
        max_resource_bytes: Option<i64>,
        use_stencil_buffers: Option<bool>,
    ) -> Rc<dyn ISkiaGpu> {
        crate::gpu::metal::SkiaMetalGpu::new(metal, max_resource_bytes, use_stencil_buffers)
    }

    #[cfg(all(feature = "metal", not(target_vendor = "apple")))]
    fn create_metal_gpu(
        _metal: Rc<dyn IMetalDevice>,
        _max_resource_bytes: Option<i64>,
        _use_stencil_buffers: Option<bool>,
    ) -> Rc<dyn ISkiaGpu> {
        panic!("Graphics context of type is not supported");
    }
}

impl Default for PlatformRenderInterface {
    fn default() -> Self {
        Self::new(None, None)
    }
}

impl IPlatformRenderInterface for PlatformRenderInterface {
    fn supports_compositing_layers(&self) -> bool {
        true
    }

    fn create_ellipse_geometry(&self, rect: Rect) -> Arc<dyn IGeometryImpl> {
        EllipseGeometryImpl::new(rect)
    }

    fn create_line_geometry(&self, p1: Point, p2: Point) -> Arc<dyn IGeometryImpl> {
        LineGeometryImpl::new(p1, p2)
    }

    fn create_rectangle_geometry(&self, rect: Rect) -> Arc<dyn IGeometryImpl> {
        RectangleGeometryImpl::new(rect)
    }

    fn create_stream_geometry_builder(&self, source: Option<&dyn IGeometryImpl>) -> Box<dyn IStreamGeometryBuilder> {
        Box::new(StreamGeometryBuilder::new(source))
    }

    fn create_geometry_group(&self, fill_rule: FillRule, children: &[Arc<dyn IGeometryImpl>]) -> Arc<dyn IGeometryImpl> {
        GeometryGroupImpl::new(fill_rule, children)
    }

    fn create_combined_geometry(
        &self,
        combine_mode: GeometryCombineMode,
        g1: Arc<dyn IGeometryImpl>,
        g2: Arc<dyn IGeometryImpl>,
    ) -> Arc<dyn IGeometryImpl> {
        CombinedGeometryImpl::force_create(combine_mode, &*g1, &*g2)
    }

    fn build_glyph_run_geometry(&self, glyph_run: &GlyphRun) -> Arc<dyn IGeometryImpl> {
        let glyph_typeface = SkiaTypeface::try_get(&**glyph_run.glyph_typeface().platform_typeface())
            .unwrap_or_else(|| panic!("PlatformImpl can't be null."));

        let font_rendering_em_size = glyph_run.font_rendering_em_size() as f32;
        let mut sk_font = glyph_typeface.create_sk_font(font_rendering_em_size);

        sk_font.set_hinting(FontHinting::None);

        let mut path = PathBuilder::new();

        let baseline_origin = glyph_run.baseline_origin();
        let (mut current_x, current_y) = (baseline_origin.x, baseline_origin.y);

        let glyph_infos = glyph_run.glyph_infos();

        for glyph_info in glyph_infos.borrow().iter() {
            if let Some(glyph_path) = sk_font.get_path(glyph_info.glyph_index) {
                if !glyph_path.is_empty() {
                    path.add_path_with_offset(&glyph_path, (current_x as f32, current_y as f32), None);
                }
            }

            current_x += glyph_info.glyph_advance;
        }

        SimpleGeometryImpl::new(path.detach(), FillPath::SameAsStroke, None)
    }

    fn create_glyph_run(
        &self,
        glyph_typeface: &Rc<GlyphTypeface>,
        font_rendering_em_size: f64,
        glyph_infos: &[GlyphInfo],
        baseline_origin: Point,
    ) -> std::sync::Arc<dyn IGlyphRunImpl> {
        std::sync::Arc::new(GlyphRunImpl::new(glyph_typeface, font_rendering_em_size, glyph_infos, baseline_origin))
    }

    fn create_render_target_bitmap(&self, size: PixelSize, dpi: Vector) -> std::sync::Arc<dyn IRenderTargetBitmapImpl> {
        if size.width < 1 {
            panic!("Width can't be less than 1");
        }

        if size.height < 1 {
            panic!("Height can't be less than 1");
        }

        std::sync::Arc::new(RenderTargetBitmapImpl::new(size, dpi))
    }

    fn create_writeable_bitmap(
        &self,
        size: PixelSize,
        dpi: Vector,
        format: PixelFormat,
        alpha_format: AlphaFormat,
    ) -> std::sync::Arc<dyn IWriteableBitmapImpl> {
        WriteableBitmapImpl::new(size, dpi, format, alpha_format)
    }

    fn load_bitmap_from_file(&self, file_name: &str) -> io::Result<std::sync::Arc<ferroui_base::platform::SharedBitmapImpl>> {
        let mut stream = File::open(file_name)?;
        self.load_bitmap(&mut stream)
    }

    fn load_bitmap(&self, stream: &mut dyn Read) -> io::Result<std::sync::Arc<ferroui_base::platform::SharedBitmapImpl>> {
        Ok(std::sync::Arc::new(ImmutableBitmap::from_stream(stream)?))
    }

    fn load_writeable_bitmap_to_width(
        &self,
        stream: &mut dyn Read,
        width: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> io::Result<std::sync::Arc<dyn IWriteableBitmapImpl>> {
        Ok(WriteableBitmapImpl::from_stream_to_size(stream, width, true, interpolation_mode)?)
    }

    fn load_writeable_bitmap_to_height(
        &self,
        stream: &mut dyn Read,
        height: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> io::Result<std::sync::Arc<dyn IWriteableBitmapImpl>> {
        Ok(WriteableBitmapImpl::from_stream_to_size(stream, height, false, interpolation_mode)?)
    }

    fn load_writeable_bitmap_from_file(&self, file_name: &str) -> io::Result<std::sync::Arc<dyn IWriteableBitmapImpl>> {
        let mut stream = File::open(file_name)?;
        self.load_writeable_bitmap(&mut stream)
    }

    fn load_writeable_bitmap(&self, stream: &mut dyn Read) -> io::Result<std::sync::Arc<dyn IWriteableBitmapImpl>> {
        Ok(WriteableBitmapImpl::from_stream(stream)?)
    }

    fn load_bitmap_to_width(
        &self,
        stream: &mut dyn Read,
        width: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> io::Result<std::sync::Arc<ferroui_base::platform::SharedBitmapImpl>> {
        Ok(std::sync::Arc::new(ImmutableBitmap::from_stream_to_size(stream, width, true, interpolation_mode)?))
    }

    fn load_bitmap_to_height(
        &self,
        stream: &mut dyn Read,
        height: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> io::Result<std::sync::Arc<ferroui_base::platform::SharedBitmapImpl>> {
        Ok(std::sync::Arc::new(ImmutableBitmap::from_stream_to_size(stream, height, false, interpolation_mode)?))
    }

    fn resize_bitmap(
        &self,
        bitmap_impl: &dyn IBitmapImpl,
        destination_size: PixelSize,
        interpolation_mode: BitmapInterpolationMode,
    ) -> std::sync::Arc<ferroui_base::platform::SharedBitmapImpl> {
        match bitmap_impl.as_any().downcast_ref::<ImmutableBitmap>() {
            Some(ibmp) => std::sync::Arc::new(
                ImmutableBitmap::resized(ibmp, destination_size, interpolation_mode)
                    .unwrap_or_else(|error| panic!("Unable to resize the bitmap: {error}")),
            ),
            None => panic!("Invalid source bitmap type."),
        }
    }

    fn load_bitmap_from_pixels(
        &self,
        format: PixelFormat,
        alpha_format: AlphaFormat,
        data: &[u8],
        size: PixelSize,
        dpi: Vector,
        stride: i32,
    ) -> std::sync::Arc<ferroui_base::platform::SharedBitmapImpl> {
        crate::composition_effects::note_pixel_image();
        std::sync::Arc::new(
            ImmutableBitmap::from_pixels(size, dpi, stride, format, alpha_format, data)
                .unwrap_or_else(|error| panic!("{error}")),
        )
    }

    fn create_backend_context(
        &self,
        graphics_api_context: Option<Rc<dyn IPlatformGraphicsContext>>,
    ) -> Rc<dyn IPlatformRenderInterfaceContext> {
        match graphics_api_context {
            None => Rc::new(SkiaContext::new(None)),
            Some(graphics_context) => Rc::new(SkiaContext::new(Some(self.create_gpu(&graphics_context)))),
        }
    }

    fn supports_individual_round_rects(&self) -> bool {
        true
    }

    fn supports_open_gl(&self) -> bool {
        cfg!(ferro_skia_ganesh_gl)
    }

    fn supports_vulkan(&self) -> bool {
        cfg!(any(ferro_skia_vulkan, feature = "graphite-vulkan"))
    }

    fn supports_dawn(&self) -> bool {
        cfg!(feature = "graphite-dawn")
    }

    fn default_alpha_format(&self) -> AlphaFormat {
        AlphaFormat::Premul
    }

    fn default_pixel_format(&self) -> PixelFormat {
        self.default_pixel_format
    }

    fn is_supported_bitmap_pixel_format(&self, format: PixelFormat) -> bool {
        format == PixelFormats::RGB565 || format == PixelFormats::BGRA8888 || format == PixelFormats::RGBA8888
    }

    fn supports_regions(&self) -> bool {
        true
    }

    fn create_region(&self) -> Rc<dyn IPlatformRenderInterfaceRegion> {
        Rc::new(SkiaRegionImpl::new())
    }
}

/// The render interface the image workers load bitmaps with (#1908): the codecs and the scaling of
/// the bitmaps of the backend run on the CPU without state of their own, and its bitmaps are shared
/// between threads, so an image is decoded on a worker straight into the bitmap the UI thread then
/// takes. Its loading uses none of the options of a render interface (the limits of the GPU, the
/// pixel format of the platform), so one for the process serves every thread.
#[cfg(feature = "async-bitmap-decode")]
static BITMAP_LOADING: PlatformRenderInterface = PlatformRenderInterface {
    max_resource_bytes: None,
    use_stencil_buffers: None,
    default_pixel_format: PixelFormats::BGRA8888,
};

/// The decoder of the image workers: the loading of [`BITMAP_LOADING`].
#[cfg(feature = "async-bitmap-decode")]
static BITMAP_DECODER: ferroui_base::platform::BitmapDecoder =
    ferroui_base::platform::BitmapDecoder::RenderInterface(&BITMAP_LOADING);
