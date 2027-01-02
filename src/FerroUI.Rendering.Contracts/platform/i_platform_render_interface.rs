use super::surfaces::IPlatformRenderSurface;
use super::{
    AlphaFormat, IBitmapImpl, IDrawingContextLayerImpl, IGeometryImpl, IOptionalFeatureProvider,
    IPlatformGraphicsContext, IPlatformRenderInterfaceRegion, IRenderTarget, IRenderTargetBitmapImpl,
    IStreamGeometryBuilder, IWriteableBitmapImpl, PixelFormat,
};
use crate::media::imaging::BitmapInterpolationMode;
use crate::media::{FillRule, GeometryCombineMode};
use crate::{PixelSize, Point, Rect, Vector};
use std::io::Read;
use std::rc::Rc;
use std::sync::Arc;

/// Whether the render interface of the application can render with OpenGL
/// ([`IPlatformRenderInterface::supports_open_gl`]); `true` before one is registered.
pub fn render_interface_supports_open_gl() -> bool {
    use crate::{FerroLocator, LocatorExtensions};
    FerroLocator::current()
        .get_service::<dyn IPlatformRenderInterface>()
        .is_none_or(|render_interface| render_interface.supports_open_gl())
}

/// Whether the render interface of the application can render with Vulkan
/// ([`IPlatformRenderInterface::supports_vulkan`]); `true` before one is registered.
pub fn render_interface_supports_vulkan() -> bool {
    use crate::{FerroLocator, LocatorExtensions};
    FerroLocator::current()
        .get_service::<dyn IPlatformRenderInterface>()
        .is_none_or(|render_interface| render_interface.supports_vulkan())
}

/// Whether the render interface of the application can render with Dawn/WebGPU
/// ([`IPlatformRenderInterface::supports_dawn`]); `true` before one is registered.
pub fn render_interface_supports_dawn() -> bool {
    use crate::{FerroLocator, LocatorExtensions};
    FerroLocator::current()
        .get_service::<dyn IPlatformRenderInterface>()
        .is_none_or(|render_interface| render_interface.supports_dawn())
}

/// Human-readable name of the currently registered render interface
/// ([`IPlatformRenderInterface::backend_name`]), or `"None"` if none is registered.
pub fn render_interface_backend_name() -> &'static str {
    use crate::{FerroLocator, LocatorExtensions};
    FerroLocator::current()
        .get_service::<dyn IPlatformRenderInterface>()
        .map_or("None", |render_interface| render_interface.backend_name())
}

/// Defines the main platform-specific interface for the rendering subsystem.
///
/// This is the contract a rendering backend implements; it is registered in
/// the service locator and everything that needs platform rendering objects
/// goes through it.
pub trait IPlatformRenderInterface: 'static {
    /// Creates an ellipse geometry implementation.
    fn create_ellipse_geometry(&self, rect: Rect) -> Arc<dyn IGeometryImpl>;

    /// Creates a line geometry implementation.
    fn create_line_geometry(&self, p1: Point, p2: Point) -> Arc<dyn IGeometryImpl>;

    /// Creates a rectangle geometry implementation.
    fn create_rectangle_geometry(&self, rect: Rect) -> Arc<dyn IGeometryImpl>;

    /// Creates a builder used to define a stream geometry.
    ///
    /// `source` is a geometry created by this render interface whose figures
    /// the new geometry starts with, or `None` to start with an empty
    /// geometry. `source` itself isn't modified.
    fn create_stream_geometry_builder(&self, source: Option<&dyn IGeometryImpl>) -> Box<dyn IStreamGeometryBuilder>;

    /// Creates a geometry group implementation.
    fn create_geometry_group(&self, fill_rule: FillRule, children: &[Arc<dyn IGeometryImpl>]) -> Arc<dyn IGeometryImpl>;

    /// Creates a geometry that combines two geometries.
    fn create_combined_geometry(
        &self,
        combine_mode: GeometryCombineMode,
        g1: Arc<dyn IGeometryImpl>,
        g2: Arc<dyn IGeometryImpl>,
    ) -> Arc<dyn IGeometryImpl>;

    /// Builds a glyph run geometry.
    fn build_glyph_run_geometry(&self, glyph_run: &crate::media::GlyphRun) -> Arc<dyn IGeometryImpl>;

    /// Builds all glyph contours without silently omitting unavailable glyphs.
    ///
    /// Returns `None` if the backend cannot verify a complete monochrome
    /// outline, or if any glyph requires bitmap or colour-font rendering.
    /// Whitespace with an available empty outline is supported. This capability
    /// is separate from `build_glyph_run_geometry`, whose traditional contract
    /// permits partial outlines for effects and clipping.
    fn try_build_glyph_run_geometry(&self, _glyph_run: &crate::media::GlyphRun) -> Option<Arc<dyn IGeometryImpl>> {
        None
    }

    /// Creates a platform implementation of a glyph run.
    ///
    /// * `glyph_typeface` — the glyph typeface.
    /// * `font_rendering_em_size` — the font rendering em size.
    /// * `glyph_infos` — the list of glyphs.
    /// * `baseline_origin` — the baseline origin of the run. Can be zero.
    fn create_glyph_run(
        &self,
        glyph_typeface: &Rc<crate::media::GlyphTypeface>,
        font_rendering_em_size: f64,
        glyph_infos: &[crate::media::text_formatting::GlyphInfo],
        baseline_origin: Point,
    ) -> std::sync::Arc<dyn super::IGlyphRunImpl>;

    /// Creates a render target bitmap.
    ///
    /// `dpi` is the DPI of the bitmap; 96 means one pixel per logical unit.
    fn create_render_target_bitmap(&self, size: PixelSize, dpi: Vector) -> std::sync::Arc<dyn IRenderTargetBitmapImpl>;

    /// Creates a writeable bitmap.
    fn create_writeable_bitmap(
        &self,
        size: PixelSize,
        dpi: Vector,
        format: PixelFormat,
        alpha_format: AlphaFormat,
    ) -> std::sync::Arc<dyn IWriteableBitmapImpl>;

    /// Loads a bitmap from a file.
    fn load_bitmap_from_file(&self, file_name: &str) -> std::io::Result<std::sync::Arc<crate::platform::SharedBitmapImpl>>;

    /// Loads a bitmap from a stream.
    fn load_bitmap(&self, stream: &mut dyn Read) -> std::io::Result<std::sync::Arc<crate::platform::SharedBitmapImpl>>;

    /// Loads a writeable bitmap from a stream, decoded to the given width.
    fn load_writeable_bitmap_to_width(
        &self,
        stream: &mut dyn Read,
        width: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> std::io::Result<std::sync::Arc<dyn IWriteableBitmapImpl>>;

    /// Loads a writeable bitmap from a stream, decoded to the given height.
    fn load_writeable_bitmap_to_height(
        &self,
        stream: &mut dyn Read,
        height: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> std::io::Result<std::sync::Arc<dyn IWriteableBitmapImpl>>;

    /// Loads a writeable bitmap from a file.
    fn load_writeable_bitmap_from_file(&self, file_name: &str) -> std::io::Result<std::sync::Arc<dyn IWriteableBitmapImpl>>;

    /// Loads a writeable bitmap from a stream.
    fn load_writeable_bitmap(&self, stream: &mut dyn Read) -> std::io::Result<std::sync::Arc<dyn IWriteableBitmapImpl>>;

    /// Loads a bitmap from a stream, decoded to the given width.
    fn load_bitmap_to_width(
        &self,
        stream: &mut dyn Read,
        width: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> std::io::Result<std::sync::Arc<crate::platform::SharedBitmapImpl>>;

    /// Loads a bitmap from a stream, decoded to the given height.
    fn load_bitmap_to_height(
        &self,
        stream: &mut dyn Read,
        height: i32,
        interpolation_mode: BitmapInterpolationMode,
    ) -> std::io::Result<std::sync::Arc<crate::platform::SharedBitmapImpl>>;

    /// Creates a resized copy of a bitmap.
    fn resize_bitmap(
        &self,
        bitmap_impl: &dyn IBitmapImpl,
        destination_size: PixelSize,
        interpolation_mode: BitmapInterpolationMode,
    ) -> std::sync::Arc<crate::platform::SharedBitmapImpl>;

    /// Loads a bitmap from raw pixel data.
    ///
    /// `data` holds `stride * size.height` bytes in the given formats.
    fn load_bitmap_from_pixels(
        &self,
        format: PixelFormat,
        alpha_format: AlphaFormat,
        data: &[u8],
        size: PixelSize,
        dpi: Vector,
        stride: i32,
    ) -> std::sync::Arc<crate::platform::SharedBitmapImpl>;

    /// Creates a backend-specific render context from a platform graphics
    /// context (`None` selects software rendering).
    fn create_backend_context(
        &self,
        graphics_api_context: Option<Rc<dyn IPlatformGraphicsContext>>,
    ) -> Rc<dyn IPlatformRenderInterfaceContext>;

    /// Whether the backend supports individual corner radii on rounded
    /// rectangles.
    fn supports_individual_round_rects(&self) -> bool;

    /// Whether the backend can render with an OpenGL graphics context. A platform
    /// asks before it takes an OpenGL rendering mode (#567): a backend built
    /// without OpenGL could only fail on the render thread.
    fn supports_open_gl(&self) -> bool {
        true
    }

    /// Whether the backend can render with a Vulkan graphics context (#2403).
    /// Platforms query this independently of [`supports_open_gl`](Self::supports_open_gl) so
    /// pure Graphite-Vulkan builds initialize Vulkan without compiling OpenGL.
    fn supports_vulkan(&self) -> bool {
        false
    }

    /// Whether the backend can render with a Dawn/WebGPU graphics context (#2403, #2413).
    /// Platforms query this independently of [`supports_open_gl`](Self::supports_open_gl).
    fn supports_dawn(&self) -> bool {
        false
    }

    /// Whether drawing contexts created by this backend support isolated
    /// compositing layers for all drawing primitives. Recording contexts use
    /// this capability before accepting a compositing-layer push.
    fn supports_compositing_layers(&self) -> bool {
        false
    }

    /// The default alpha format of the backend.
    fn default_alpha_format(&self) -> AlphaFormat;

    /// The default pixel format of the backend.
    fn default_pixel_format(&self) -> PixelFormat;

    /// Whether bitmaps can be created in the given pixel format.
    fn is_supported_bitmap_pixel_format(&self, format: PixelFormat) -> bool;

    /// Whether the backend supports regions.
    fn supports_regions(&self) -> bool;

    /// Human-readable name of the rendering backend (for example `"ProGPU"`,
    /// `"ProGPU.Rust"`, `"Skia"`, `"Vello"`, `"Headless"`).
    fn backend_name(&self) -> &'static str {
        "Unknown"
    }

    /// Creates an empty region.
    fn create_region(&self) -> Rc<dyn IPlatformRenderInterfaceRegion>;
}

/// Severity of a GPU/renderer cache trim request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MemoryTrimLevel {
    /// Post-burst idle trim: release retired/dead textures and unused scratch resources
    /// while preserving live visible image textures.
    Idle,
    /// Window hidden/minimized or app moved to background: aggressively evict unlocked
    /// caches and offscreen pools while keeping the graphics device usable.
    Background,
    /// OS memory warning / low-memory pressure: release every reconstructible GPU cache,
    /// staging buffer, and pool immediately.
    Critical,
}

static MEMORY_TRIM_HANDLER: std::sync::RwLock<Option<fn(MemoryTrimLevel)>> = std::sync::RwLock::new(None);

/// Registers the process-wide memory-trim callback (wired by `Compositor` when running in FerroUI).
pub fn register_memory_trim_handler(handler: fn(MemoryTrimLevel)) {
    if let Ok(mut slot) = MEMORY_TRIM_HANDLER.write() {
        *slot = Some(handler);
    }
}

/// Requests a memory trim from a standalone platform backend (for example on window minimize
/// or OS low-memory pressure) without depending on `Compositor` or `ferroui-base`.
pub fn request_memory_trim(level: MemoryTrimLevel) {
    let handler = MEMORY_TRIM_HANDLER.read().ok().and_then(|slot| *slot);
    if let Some(handler) = handler {
        handler(level);
    }
}

/// A render backend bound to a graphics context (or to software rendering).
pub trait IPlatformRenderInterfaceContext: IOptionalFeatureProvider {
    /// Advances nonblocking GPU completion/retirement on the render thread.
    fn poll_pending_gpu_work(&self) -> bool {
        false
    }

    /// Trims cached GPU textures, scratch surfaces, and internal pools on the render thread.
    fn trim_memory(&self, _level: MemoryTrimLevel) {}
    /// Creates a render target for one of the given surfaces.
    fn create_render_target(&self, surfaces: &[std::sync::Arc<dyn IPlatformRenderSurface>]) -> Rc<dyn IRenderTarget>;

    /// Creates an offscreen render target.
    fn create_offscreen_render_target(
        &self,
        pixel_size: PixelSize,
        scaling: Vector,
        enable_text_antialiasing: bool,
    ) -> Rc<dyn IDrawingContextLayerImpl>;

    /// Whether the context is lost and must be recreated.
    fn is_lost(&self) -> bool;

    /// The largest offscreen render target the context can create, if
    /// limited.
    fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize>;

    /// The features of the context that are exposed to user code, by type.
    fn public_features(&self) -> std::collections::HashMap<std::any::TypeId, Rc<dyn std::any::Any>> {
        std::collections::HashMap::new()
    }

    /// Whether a render target can be created for the surfaces right now.
    fn is_ready_to_create_render_target(&self, _surfaces: &[std::sync::Arc<dyn IPlatformRenderSurface>]) -> bool {
        true
    }

    /// Releases the context.
    fn dispose(&self);
}
