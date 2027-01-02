//! Multi-backend standalone [`Renderer`] orchestrating 2D drawing, font lookup,
//! text shaping, offscreen targets, and native surfaces with zero UI framework deps.

use crate::bitmap::Bitmap;
use crate::error::{RenderError, Result};
use crate::external_texture::{
    ExternalTextureDescriptor, ExternalTextureHandleKind, ExternalTextureLease,
};
use crate::geom::Geometry;
use crate::paint::PathBuilder;
use crate::target::{OffscreenTarget, Surface};
use crate::text::ShapedRun;
use ferroui_geometry::{PixelSize, Point, Rect, Vector};
use ferroui_graphics_contracts::frames::FrameLease;
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_graphics_contracts::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformGraphics,
    IPlatformGraphicsReadyStateFeature, IPlatformHandle, PlatformGraphicsExternalImageProperties,
};
use ferroui_platform_core::utilities::ReadOnlyMemory;
use ferroui_rendering_contracts::media::text_formatting::TextShaperOptions;
use ferroui_rendering_contracts::media::{
    FontSimulations, FontStretch, FontStyle, FontWeight, GeometryCombineMode, GlyphTypeface,
};
use ferroui_rendering_contracts::{
    IFontManagerImpl, IGeometryImpl, IGlyphRunImpl, IPlatformRenderInterface, IPlatformRenderInterfaceContext,
    ITextShaperImpl,
};
use std::any::TypeId;
use std::cell::RefCell;
use std::io::Cursor;
use std::rc::Rc;
use std::sync::Arc;

/// Identifies which 2D rendering backend powers a [`Renderer`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RenderBackendKind {
    /// Pure-Rust Vello CPU rasterizer (`ferroui-vello` default).
    VelloCpu,
    /// Pure-Rust Vello GPU / hybrid renderer (`ferroui-vello`).
    Vello,
    /// Google Skia renderer (`ferroui-skia`).
    Skia,
    /// Google Skia Graphite GPU renderer (`ferroui-skia` with `SkiaGpuBackendPreference::Graphite`).
    SkiaGraphite,
    /// Apple Quartz / Metal / CoreText renderer (`ferroui-quartz`).
    Quartz,
    /// Windows Direct2D / DirectWrite renderer (`ferroui-direct2d`).
    Direct2D,
    /// ProGPU / ProGPU.Rust hardware-accelerated renderer supplied via [`Renderer::from_parts`].
    ProGpu,
    /// Software/no-op headless renderer supplied via [`Renderer::from_parts`].
    Headless,
    /// Caller-provided custom [`IPlatformRenderInterface`].
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct TypefaceCacheKey {
    family: Option<String>,
    style: FontStyle,
    weight: i32,
    stretch: i32,
}

struct RendererInner {
    kind: RenderBackendKind,
    render_interface: Rc<dyn IPlatformRenderInterface>,
    font_manager: Rc<dyn IFontManagerImpl>,
    text_shaper: Option<Rc<dyn ITextShaperImpl>>,
    platform_graphics: Option<Arc<dyn IPlatformGraphics>>,
    backend_context: RefCell<Option<Rc<dyn IPlatformRenderInterfaceContext>>>,
    typeface_cache: RefCell<Vec<(TypefaceCacheKey, Rc<GlyphTypeface>)>>,
}

/// Standalone 2D renderer handle (cheaply cloneable via internal `Rc`).
///
/// Supports Vello CPU/GPU, Skia, Apple Quartz, Windows Direct2D, HarfBuzz text shaping,
/// offscreen PNG targets, native surfaces (including optional `ferroui-window::Window`
/// integration), and direct escape hatches to FerroUI's Layer 2 contracts.
#[derive(Clone)]
pub struct Renderer {
    inner: Rc<RendererInner>,
}

impl Renderer {
    /// Auto-selects the first enabled rendering backend (`vello-cpu` / `vello` -> `skia`
    /// -> `quartz` -> `direct2d`) with default options and zero global locator state.
    pub fn new() -> Result<Self> {
        #[cfg(feature = "vello-cpu")]
        {
            return Ok(Self::vello_cpu());
        }
        #[cfg(all(not(feature = "vello-cpu"), feature = "skia"))]
        {
            return Ok(Self::skia(ferroui_skia::SkiaOptions::default()));
        }
        #[cfg(all(
            not(feature = "vello-cpu"),
            not(feature = "skia"),
            feature = "progpu"
        ))]
        {
            return Ok(Self::progpu());
        }
        #[cfg(all(
            not(feature = "vello-cpu"),
            not(feature = "skia"),
            not(feature = "progpu"),
            feature = "quartz",
            any(target_os = "macos", target_os = "ios")
        ))]
        {
            return Ok(Self::quartz());
        }
        #[cfg(all(
            not(feature = "vello-cpu"),
            not(feature = "skia"),
            not(feature = "progpu"),
            not(all(feature = "quartz", any(target_os = "macos", target_os = "ios"))),
            feature = "direct2d",
            windows
        ))]
        {
            return Ok(Self::direct2d());
        }
        #[allow(unreachable_code)]
        Err(RenderError::NoBackendEnabled)
    }

    /// Creates a standalone hardware-accelerated ProGPU WebGPU renderer paired with its native
    /// font manager and text shaper (`feature = "progpu"`).
    #[cfg(feature = "progpu")]
    pub fn progpu() -> Self {
        let (render_interface, font_manager, text_shaper) = ferroui_progpu::create_standalone();
        Self::from_parts(
            RenderBackendKind::ProGpu,
            render_interface,
            font_manager,
            Some(text_shaper),
            None,
        )
    }

    /// Creates a standalone pure-Rust Vello CPU renderer paired with HarfBuzz (when enabled).
    #[cfg(feature = "vello-cpu")]
    pub fn vello_cpu() -> Self {
        let mut opts = ferroui_vello::VelloOptions::default();
        opts.rendering_modes = [Some(ferroui_vello::VelloRenderingMode::Cpu), None, None];
        let (render_interface, font_manager) = ferroui_vello::VelloPlatform::create_standalone(opts);
        Self::from_parts(
            RenderBackendKind::VelloCpu,
            render_interface,
            font_manager,
            default_harfbuzz_shaper(),
            None,
        )
    }

    /// Creates a standalone Vello renderer with explicit [`ferroui_vello::VelloOptions`].
    #[cfg(feature = "vello-cpu")]
    pub fn vello(options: ferroui_vello::VelloOptions) -> Self {
        let is_cpu_only = options
            .rendering_modes
            .iter()
            .flatten()
            .all(|m| *m == ferroui_vello::VelloRenderingMode::Cpu);
        let (render_interface, font_manager) = ferroui_vello::VelloPlatform::create_standalone(options);
        Self::from_parts(
            if is_cpu_only { RenderBackendKind::VelloCpu } else { RenderBackendKind::Vello },
            render_interface,
            font_manager,
            default_harfbuzz_shaper(),
            None,
        )
    }

    /// Creates a standalone Skia renderer with explicit [`ferroui_skia::SkiaOptions`].
    #[cfg(feature = "skia")]
    pub fn skia(options: ferroui_skia::SkiaOptions) -> Self {
        let (render_interface, font_manager) = ferroui_skia::SkiaPlatform::create_standalone(options);
        Self::from_parts(
            RenderBackendKind::Skia,
            render_interface,
            font_manager,
            default_harfbuzz_shaper(),
            None,
        )
    }

    /// Creates a standalone Skia Graphite GPU renderer (Metal on Apple, Vulkan/Dawn on Windows/Linux/Android).
    #[cfg(feature = "skia")]
    pub fn skia_graphite(mut options: ferroui_skia::SkiaOptions) -> Self {
        options.gpu_backend = ferroui_skia::SkiaGpuBackendPreference::Graphite;
        let (render_interface, font_manager) = ferroui_skia::SkiaPlatform::create_standalone(options);
        Self::from_parts(
            RenderBackendKind::SkiaGraphite,
            render_interface,
            font_manager,
            default_harfbuzz_shaper(),
            None,
        )
    }

    /// Creates a standalone Apple Quartz / CoreText renderer.
    #[cfg(all(feature = "quartz", any(target_os = "macos", target_os = "ios")))]
    pub fn quartz() -> Self {
        let (render_interface, font_manager, text_shaper) = ferroui_quartz::QuartzRenderInterface::create_standalone();
        Self::from_parts(RenderBackendKind::Quartz, render_interface, font_manager, Some(text_shaper), None)
    }

    /// Creates a standalone Windows Direct2D / DirectWrite renderer.
    #[cfg(all(feature = "direct2d", windows))]
    pub fn direct2d() -> Self {
        let (render_interface, font_manager, text_shaper) =
            ferroui_direct2d::Direct2DRenderInterface::create_standalone();
        Self::from_parts(RenderBackendKind::Direct2D, render_interface, font_manager, Some(text_shaper), None)
    }

    /// Constructs a [`Renderer`] from raw Layer 2 contract implementations with zero global state.
    pub fn from_parts(
        kind: RenderBackendKind,
        render_interface: Rc<dyn IPlatformRenderInterface>,
        font_manager: Rc<dyn IFontManagerImpl>,
        text_shaper: Option<Rc<dyn ITextShaperImpl>>,
        platform_graphics: Option<Arc<dyn IPlatformGraphics>>,
    ) -> Self {
        Self {
            inner: Rc::new(RendererInner {
                kind,
                render_interface,
                font_manager,
                text_shaper,
                platform_graphics,
                backend_context: RefCell::new(None),
                typeface_cache: RefCell::new(Vec::new()),
            }),
        }
    }

    /// Returns a cloned [`Renderer`] bound to an explicit [`IPlatformGraphics`] GPU provider.
    pub fn with_platform_graphics(&self, graphics: Arc<dyn IPlatformGraphics>) -> Self {
        Self::from_parts(
            self.inner.kind,
            self.inner.render_interface.clone(),
            self.inner.font_manager.clone(),
            self.inner.text_shaper.clone(),
            Some(graphics),
        )
    }

    /// Returns a cloned [`Renderer`] with a custom [`ITextShaperImpl`].
    pub fn with_text_shaper(&self, text_shaper: Option<Rc<dyn ITextShaperImpl>>) -> Self {
        Self::from_parts(
            self.inner.kind,
            self.inner.render_interface.clone(),
            self.inner.font_manager.clone(),
            text_shaper,
            self.inner.platform_graphics.clone(),
        )
    }

    /// Identifies the active rendering backend.
    pub fn backend_kind(&self) -> RenderBackendKind {
        self.inner.kind
    }

    /// Creates an offscreen 2D render target of `width × height` pixels at 96 DPI.
    pub fn create_offscreen(&self, width: u32, height: u32) -> OffscreenTarget {
        self.create_offscreen_with_dpi(
            PixelSize::new(width.max(1) as i32, height.max(1) as i32),
            Vector::new(96.0, 96.0),
        )
    }

    /// Creates an offscreen 2D render target with explicit pixel dimensions and DPI.
    pub fn create_offscreen_with_dpi(&self, size: PixelSize, dpi: Vector) -> OffscreenTarget {
        let bitmap = self.inner.render_interface.create_render_target_bitmap(size, dpi);
        OffscreenTarget::new(bitmap, self.clone())
    }

    /// Creates a presentable [`Surface`] over native platform render surfaces.
    pub fn create_surface(
        &self,
        surfaces: &[Arc<dyn IPlatformRenderSurface>],
        physical_size: PixelSize,
        scale_factor: f64,
    ) -> Surface {
        let ctx = self.backend_context();
        let target = ctx.create_render_target(surfaces);
        Surface::new(target, self.clone(), physical_size, scale_factor)
    }

    /// Creates a presentable [`Surface`] directly for a standalone [`ferroui_window::Window`].
    #[cfg(feature = "window")]
    pub fn create_window_surface(&self, window: &ferroui_window::Window) -> Surface {
        let surfaces = window.render_surfaces();
        if self.inner.platform_graphics.is_none() {
            if let Some(gfx) = window.platform_graphics() {
                return self
                    .with_platform_graphics(gfx)
                    .create_surface(&surfaces, window.physical_size(), window.scale_factor());
            }
        }
        self.create_surface(&surfaces, window.physical_size(), window.scale_factor())
    }

    /// Creates a presentable [`Surface`] directly for a standalone [`ferroui_window::Popup`].
    #[cfg(feature = "window")]
    pub fn create_popup_surface(&self, popup: &ferroui_window::Popup) -> Surface {
        let surfaces = popup.render_surfaces();
        if self.inner.platform_graphics.is_none() {
            if let Some(gfx) = popup.platform_graphics() {
                return self
                    .with_platform_graphics(gfx)
                    .create_surface(&surfaces, popup.physical_size(), popup.scale_factor());
            }
        }
        self.create_surface(&surfaces, popup.physical_size(), popup.scale_factor())
    }

    /// Builds an immutable vector geometry using [`PathBuilder`].
    pub fn build_path(&self, build: impl FnOnce(&mut PathBuilder)) -> Arc<dyn IGeometryImpl> {
        let mut builder = PathBuilder::new(self.inner.render_interface.create_stream_geometry_builder(None));
        build(&mut builder);
        builder.finish()
    }

    /// Creates a rectangle [`Geometry`].
    pub fn create_geometry_rect(&self, rect: Rect) -> Geometry {
        Geometry::rect(self, rect)
    }

    /// Creates an ellipse [`Geometry`] inscribed in `bounds`.
    pub fn create_geometry_ellipse(&self, bounds: Rect) -> Geometry {
        Geometry::ellipse(self, bounds)
    }

    /// Creates a line-segment [`Geometry`] from `p1` to `p2`.
    pub fn create_geometry_line(&self, p1: Point, p2: Point) -> Geometry {
        Geometry::line(self, p1, p2)
    }

    /// Builds a custom path [`Geometry`] via [`PathBuilder`].
    pub fn create_geometry_path(&self, build: impl FnOnce(&mut PathBuilder)) -> Geometry {
        Geometry::path(self, build)
    }

    /// Combines two [`Geometry`] instances via [`GeometryCombineMode`].
    pub fn combine_geometries(&self, a: &Geometry, b: &Geometry, mode: GeometryCombineMode) -> Geometry {
        Geometry::combine(self, a, b, mode)
    }

    /// Creates a [`Bitmap`] from straight RGBA8888 pixel data.
    pub fn create_bitmap_from_rgba(&self, width: u32, height: u32, stride: usize, rgba: &[u8]) -> Result<Bitmap> {
        Bitmap::from_rgba(self, width, height, stride, rgba)
    }

    /// Decodes an encoded image (PNG/JPEG/WebP/etc.) into a [`Bitmap`].
    pub fn decode_bitmap(&self, bytes: &[u8]) -> Result<Bitmap> {
        Bitmap::decode(self, bytes)
    }

    /// Returns `true` when this renderer's active backend context exposes
    /// [`IExternalObjectsRenderInterfaceContextFeature`] and advertises `handle_kind`.
    pub fn supports_external_texture_handle(&self, handle_kind: ExternalTextureHandleKind) -> bool {
        let ctx = self.backend_context();
        let Some(feature_any) =
            ctx.try_get_feature(TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>())
        else {
            return false;
        };
        let Some(feature) = feature_any
            .as_ref()
            .downcast_ref::<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>>()
        else {
            return false;
        };
        let wanted = handle_kind.handle_type();
        feature
            .supported_image_handle_types()
            .iter()
            .any(|supported| supported == wanted)
    }

    /// Imports an external native GPU texture handle directly on the active backend context via
    /// [`IExternalObjectsRenderInterfaceContextFeature::import_image`] and acquires a zero-copy
    /// [`ExternalTextureLease`] preserving orientation, color space, and HDR mastering metadata.
    pub fn import_external_texture(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        descriptor: ExternalTextureDescriptor,
        properties: PlatformGraphicsExternalImageProperties,
        frame: FrameLease,
    ) -> Result<ExternalTextureLease> {
        descriptor.validate()?;
        if !frame.is_current() {
            return Err(RenderError::InvalidArgument(
                "external texture frame lease is stale".to_string(),
            ));
        }
        let ctx = self.backend_context();
        let feature_any = ctx
            .try_get_feature(TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>())
            .ok_or_else(|| {
                RenderError::SurfaceCreationFailed(
                    "active rendering backend does not support external GPU texture import"
                        .to_string(),
                )
            })?;
        let feature = feature_any
            .as_ref()
            .downcast_ref::<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>>()
            .ok_or_else(|| {
                RenderError::SurfaceCreationFailed(
                    "external GPU texture feature downcast failed".to_string(),
                )
            })?;
        let wanted = descriptor.handle_kind.handle_type();
        if !feature
            .supported_image_handle_types()
            .iter()
            .any(|supported| supported == wanted)
        {
            return Err(RenderError::InvalidArgument(format!(
                "external texture handle kind '{wanted}' is not supported by active backend"
            )));
        }
        let imported = feature.import_image(handle, properties);
        let lease =
            ExternalTextureLease::from_imported_image(&*imported, frame, descriptor.handle_kind)?;
        lease.with_hdr_mastering(descriptor.hdr_mastering)
    }

    /// Resolves font, shapes `text`, and returns typographic metrics + [`IGlyphRunImpl`] via [`ShapedRun`].
    pub fn measure_and_shape(
        &self,
        family: Option<&str>,
        size: f64,
        weight: FontWeight,
        style: FontStyle,
        text: &str,
    ) -> Result<ShapedRun> {
        ShapedRun::measure_and_shape(self, family, size, weight, style, text)
    }

    /// Loads an OpenType/TrueType [`GlyphTypeface`] directly from in-memory font bytes.
    pub fn load_font_bytes(&self, bytes: &[u8]) -> Result<Rc<GlyphTypeface>> {
        let mut cursor = Cursor::new(bytes);
        let platform_typeface = self
            .inner
            .font_manager
            .try_create_glyph_typeface_from_stream(&mut cursor, FontSimulations::None)
            .ok_or_else(|| RenderError::FontLoadFailed("font manager could not decode font stream".to_string()))?;
        GlyphTypeface::new(platform_typeface, FontSimulations::None)
            .map_err(|err| RenderError::FontLoadFailed(format!("{err:?}")))
    }

    /// Resolves and caches a system [`GlyphTypeface`] by family name (or platform default when `None`).
    pub fn resolve_typeface(
        &self,
        family: Option<&str>,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
    ) -> Result<Rc<GlyphTypeface>> {
        let weight_val = weight.value();
        let stretch_val = stretch as i32;
        {
            let cache = self.inner.typeface_cache.borrow();
            for (k, tf) in cache.iter() {
                if k.style == style
                    && k.weight == weight_val
                    && k.stretch == stretch_val
                    && k.family.as_deref() == family
                {
                    return Ok(Rc::clone(tf));
                }
            }
        }

        let family_name = family
            .map(str::to_string)
            .unwrap_or_else(|| self.inner.font_manager.get_default_font_family_name());

        let platform_typeface = self
            .inner
            .font_manager
            .try_create_glyph_typeface(&family_name, style, weight, stretch)
            .or_else(|| {
                let fallback = self.inner.font_manager.get_default_font_family_name();
                self.inner
                    .font_manager
                    .try_create_glyph_typeface(&fallback, style, weight, stretch)
            })
            .or_else(|| {
                self.inner
                    .font_manager
                    .try_match_character('A' as i32, style, weight, stretch, Some(&family_name), None)
            })
            .or_else(|| {
                self.inner
                    .font_manager
                    .try_match_character('A' as i32, style, weight, stretch, None, None)
            })
            .ok_or_else(|| RenderError::FontNotFound(family_name.clone()))?;

        let glyph_typeface = GlyphTypeface::new(platform_typeface, FontSimulations::None)
            .map_err(|err| RenderError::FontLoadFailed(format!("{err:?}")))?;
        let key = TypefaceCacheKey {
            family: family.map(str::to_string),
            style,
            weight: weight_val,
            stretch: stretch_val,
        };
        let mut cache = self.inner.typeface_cache.borrow_mut();
        if cache.len() >= 128 {
            cache.remove(0);
        }
        cache.push((key, glyph_typeface.clone()));
        Ok(glyph_typeface)
    }

    /// Shapes `text` into a backend [`IGlyphRunImpl`] ready for drawing.
    pub fn shape_glyph_run(
        &self,
        text: &str,
        typeface: &Rc<GlyphTypeface>,
        font_size: f64,
        baseline_origin: Point,
        letter_spacing: f64,
    ) -> Result<Arc<dyn IGlyphRunImpl>> {
        let shaper = self
            .inner
            .text_shaper
            .as_ref()
            .ok_or(RenderError::TextShapingUnavailable)?;
        let _ = typeface.text_shaper_typeface_with(&**shaper);
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let memory = ReadOnlyMemory::new(utf16.into());
        let options = TextShaperOptions::with_all(
            typeface.clone(),
            font_size,
            0,
            None,
            0.0,
            letter_spacing,
            None,
        );
        let shaped = shaper.shape_text(&memory, &options);
        let run = self.inner.render_interface.create_glyph_run(
            typeface,
            font_size,
            &shaped.glyph_infos(),
            baseline_origin,
        );
        Ok(run)
    }

    /// Lazily creates or returns the cached [`IPlatformRenderInterfaceContext`].
    pub fn backend_context(&self) -> Rc<dyn IPlatformRenderInterfaceContext> {
        let mut slot = self.inner.backend_context.borrow_mut();
        if let Some(existing) = slot.as_ref() {
            if !existing.is_lost() {
                return existing.clone();
            }
        }
        #[allow(unused_mut)]
        let mut gfx_ctx = self.inner.platform_graphics.as_ref().and_then(|g| {
            // Respect `IPlatformGraphicsReadyStateFeature` (e.g. Wayland in Software mode
            // or before worker initialization): calling `create_context()` when `!is_ready()`
            // or `!uses_contexts()` panics by contract.
            if let Some(any_feat) = g.as_feature_provider().and_then(|p| {
                p.try_get_feature(std::any::TypeId::of::<dyn IPlatformGraphicsReadyStateFeature>())
            }) {
                let usable = if let Some(ready) = any_feat.downcast_ref::<Arc<dyn IPlatformGraphicsReadyStateFeature>>()
                {
                    ready.is_ready() && ready.uses_contexts()
                } else if let Some(ready) = any_feat.downcast_ref::<Rc<dyn IPlatformGraphicsReadyStateFeature>>() {
                    ready.is_ready() && ready.uses_contexts()
                } else {
                    true
                };
                if !usable {
                    return None;
                }
            }
            Some(if g.uses_shared_context() {
                g.get_shared_context()
            } else {
                g.create_context()
            })
        });
        #[cfg(any(feature = "vello-hybrid", feature = "vello-gpu"))]
        if gfx_ctx.is_none() && self.inner.kind == RenderBackendKind::Vello {
            gfx_ctx = ferroui_vello::gpu::standalone_graphics_context();
        }
        let created = self.inner.render_interface.create_backend_context(gfx_ctx);
        *slot = Some(created.clone());
        created
    }

    /// Escape hatch exposing the underlying [`IPlatformRenderInterface`] by reference.
    pub fn render_interface(&self) -> &Rc<dyn IPlatformRenderInterface> {
        &self.inner.render_interface
    }

    /// Escape hatch returning an owned handle to the underlying [`IPlatformRenderInterface`]
    /// for wiring directly into `ferroui-compositor` and `ferroui-host-capi`.
    pub fn platform_render_interface(&self) -> Rc<dyn IPlatformRenderInterface> {
        Rc::clone(&self.inner.render_interface)
    }

    /// Escape hatch exposing the underlying [`IFontManagerImpl`].
    pub fn font_manager(&self) -> &Rc<dyn IFontManagerImpl> {
        &self.inner.font_manager
    }

    /// Escape hatch exposing the active [`ITextShaperImpl`], if any.
    pub fn text_shaper(&self) -> Option<&Rc<dyn ITextShaperImpl>> {
        self.inner.text_shaper.as_ref()
    }

    /// Escape hatch exposing the attached [`IPlatformGraphics`], if any.
    pub fn platform_graphics(&self) -> Option<&Arc<dyn IPlatformGraphics>> {
        self.inner.platform_graphics.as_ref()
    }

    /// Escape hatch returning a cloned `Option<Arc<dyn IPlatformGraphics>>` for compositor/host wiring.
    pub fn platform_graphics_arc(&self) -> Option<Arc<dyn IPlatformGraphics>> {
        self.inner.platform_graphics.clone()
    }
}

#[cfg(feature = "vello-cpu")]
fn default_harfbuzz_shaper() -> Option<Rc<dyn ITextShaperImpl>> {
    #[cfg(feature = "harfbuzz")]
    {
        Some(ferroui_harfbuzz::HarfBuzzPlatform::create_standalone())
    }
    #[cfg(not(feature = "harfbuzz"))]
    {
        None
    }
}

#[cfg(all(not(feature = "vello-cpu"), feature = "skia"))]
fn default_harfbuzz_shaper() -> Option<Rc<dyn ITextShaperImpl>> {
    #[cfg(feature = "harfbuzz")]
    {
        Some(ferroui_harfbuzz::HarfBuzzPlatform::create_standalone())
    }
    #[cfg(not(feature = "harfbuzz"))]
    {
        None
    }
}
