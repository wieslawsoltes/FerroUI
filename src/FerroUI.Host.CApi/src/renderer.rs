//! Multi-backend renderer router (VelloCpu, VelloHybrid, VelloGpu, Skia, Direct2D, Quartz,
//! ProGPU, ProGPU.Rust, SoftwareHeadless) plus bitmap, geometry, text measurement, and glyph-run
//! resource factories.

use crate::abi::*;
use crate::store::set_last_error;
use ferroui_geometry::{PixelSize, Point, Size, Vector};
use ferroui_graphics_contracts::frames::{
    DeviceIdentity, FrameAlpha, FrameBudget, FrameBudgetLimits, FrameColor, FrameError,
    FrameFormat, FrameIdentity, FrameMetadata, FramePlane, FrameRegion, FrameRotation,
    HdrMasteringMetadata,
};
use ferroui_graphics_contracts::platform::{
    CompositionGpuImportedImageSynchronizationCapabilities,
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle,
    IPlatformRenderInterfaceImportedImage, KnownPlatformGraphicsExternalImageHandleTypes,
    KnownPlatformGraphicsExternalSemaphoreHandleTypes, PlatformGraphicsDrmFormat,
    PlatformGraphicsExternalImageDmaBufProperties, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties,
};
use ferroui_graphics_contracts::{AlphaFormat, IPlatformGraphics, PixelFormat};
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use ferroui_render::{RenderBackendKind, Renderer};
use ferroui_rendering_contracts::media::immutable::ImmutablePen;
use ferroui_rendering_contracts::media::text_formatting::{GlyphInfo, TextShaperOptions};
use ferroui_rendering_contracts::media::{
    FillRule, FontStretch, FontStyle, FontWeight, GeometryCombineMode, GlyphTypeface, SweepDirection,
};
#[cfg(test)]
use ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::WgslYuvColorSpace;
use ferroui_rendering_contracts::{IGeometryImpl, IGlyphRunImpl, SharedBitmapImpl};
use std::any::TypeId;
use std::cell::RefCell;
use std::io::Cursor;
use std::mem::size_of;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Sentinel value matching `ProGPU.FerroUI.Interop.FerroExternalTextureBridge.InvalidNativeHandle`:
/// represents an absent/invalid POSIX file descriptor (`-1`), distinct from valid POSIX `fd == 0`.
pub const INVALID_NATIVE_HANDLE: u64 = u64::MAX;

/// Maximum IOSurface plane count supported by the external texture ABI contract (`0..3`).
pub const MAX_IOSURFACE_PLANES: u32 = 4;

/// Returns `true` when `handle` encodes a valid non-negative POSIX file descriptor (including `0`).
#[inline]
pub const fn is_valid_posix_fd(handle: u64) -> bool {
    handle <= i32::MAX as u64
}

/// Decodes packed `(primary_plane_index, secondary_plane_index)` from an IOSurface
/// `FerroHostExternalTextureDesc.secondary_handle` (low 32 bits = primary, high 32 bits = secondary).
#[inline]
pub const fn decode_iosurface_plane_indices(secondary_handle: u64) -> (u32, u32) {
    ((secondary_handle & 0xFFFF_FFFF) as u32, (secondary_handle >> 32) as u32)
}

static BITMAP_MUTATION_EPOCH: AtomicU64 = AtomicU64::new(1);
static EXTERNAL_TEXTURE_FRAME_SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[inline]
pub fn bitmap_mutation_epoch() -> u64 {
    BITMAP_MUTATION_EPOCH.load(Ordering::Relaxed)
}

/// Lossless 64-bit platform handle wrapper passed to `IExternalObjectsRenderInterfaceContextFeature`.
struct ExternalPlatformHandle {
    primary_handle: u64,
    descriptor: &'static str,
}

impl ExternalPlatformHandle {
    fn new(primary_handle: u64, descriptor: &'static str) -> Self {
        Self {
            primary_handle,
            descriptor,
        }
    }
}

impl IPlatformHandle for ExternalPlatformHandle {
    fn handle(&self) -> isize {
        self.primary_handle as isize
    }

    fn handle_descriptor(&self) -> Option<&str> {
        Some(self.descriptor)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

pub struct HostRenderer {
    pub renderer: Renderer,
    pub active_backend: u32,
}

/// Zero-copy external GPU texture lease state carried by a `HostBitmap` created via
/// `ferro_host_external_texture_import`.
///
/// Strictly avoids CPU staging or RGBA8 readback (`rgba_shadow` is always `None`).
pub struct HostExternalTexture {
    pub owner_renderer: FerroHostHandle,
    pub desc: FerroHostExternalTextureDesc,
    pub generation: u64,
    /// Decoded IOSurface primary plane index (`0..3`, or `0` for non-IOSurface handles).
    pub primary_plane_index: u32,
    /// Decoded IOSurface secondary plane index (`0..3`, or `0` for non-IOSurface handles).
    pub secondary_plane_index: u32,
    pub imported_image: Option<Rc<dyn IPlatformRenderInterfaceImportedImage>>,
    pub imported_bitmap: Option<Arc<SharedBitmapImpl>>,
}

impl HostExternalTexture {
    pub fn dispose_gpu_resources(&mut self) {
        self.imported_bitmap = None;
        if let Some(imported) = self.imported_image.take() {
            imported.dispose();
        }
    }

    /// Returns the full lossless 64-bit primary native handle.
    #[cfg(test)]
    #[inline]
    pub const fn primary_handle_u64(&self) -> u64 {
        self.desc.primary_handle
    }

    /// Returns the full lossless 64-bit secondary native handle (or packed IOSurface plane indices).
    #[cfg(test)]
    #[inline]
    pub const fn secondary_handle_u64(&self) -> u64 {
        self.desc.secondary_handle
    }

    /// Returns decoded `(primary_plane_index, secondary_plane_index)` for IOSurface descriptors.
    #[cfg(test)]
    #[inline]
    pub const fn iosurface_plane_indices(&self) -> (u32, u32) {
        (self.primary_plane_index, self.secondary_plane_index)
    }

    /// Returns the rotation encoded in `desc.flags`.
    #[inline]
    pub const fn rotation(&self) -> FrameRotation {
        desc_to_frame_rotation(self.desc.flags)
    }

    /// Returns `true` when horizontal mirroring (`FERRO_HOST_EXT_TEX_FLAG_FLIP_X`) is requested.
    #[inline]
    pub const fn flip_x(&self) -> bool {
        (self.desc.flags & FERRO_HOST_EXT_TEX_FLAG_FLIP_X) != 0
    }

    /// Returns `true` when vertical flip (`FERRO_HOST_EXT_TEX_FLAG_FLIP_Y`) is requested.
    #[inline]
    pub const fn flip_y(&self) -> bool {
        (self.desc.flags & FERRO_HOST_EXT_TEX_FLAG_FLIP_Y) != 0
    }

    /// Returns `true` when the texture uses top-left origin (`ORIGIN_BOTTOM_LEFT` not set).
    #[inline]
    pub const fn top_left_origin(&self) -> bool {
        (self.desc.flags & FERRO_HOST_EXT_TEX_FLAG_ORIGIN_BOTTOM_LEFT) == 0
    }

    /// Returns the mapped `FrameColor` (preserving BT.601 as `Unsupported` rather than collapsing to Rec.709).
    #[inline]
    pub const fn frame_color(&self) -> FrameColor {
        desc_to_frame_color(self.desc.color_space)
    }

    /// Returns the exact WGSL YUV colorimetry matrix for planar YCbCr descriptors (including BT.601).
    #[cfg(test)]
    #[inline]
    pub const fn wgsl_yuv_color_space(&self) -> WgslYuvColorSpace {
        match self.desc.color_space {
            FERRO_HOST_EXT_TEX_COLOR_BT601_LIMITED | FERRO_HOST_EXT_TEX_COLOR_BT601_FULL => {
                WgslYuvColorSpace::Bt601
            }
            FERRO_HOST_EXT_TEX_COLOR_BT2020_PQ_LIMITED | FERRO_HOST_EXT_TEX_COLOR_BT2020_PQ_FULL => {
                WgslYuvColorSpace::Bt2020
            }
            _ => WgslYuvColorSpace::Bt709,
        }
    }

    /// Returns optional HDR10 mastering metadata when `hdr_max_luminance_nits > 0`.
    #[inline]
    pub fn hdr_mastering(&self) -> Option<HdrMasteringMetadata> {
        if self.desc.hdr_max_luminance_nits > 0.0 && self.desc.hdr_max_luminance_nits.is_finite() {
            Some(HdrMasteringMetadata {
                max_cll_nits: self.desc.hdr_max_luminance_nits,
                max_fall_nits: 0.0,
            })
        } else {
            None
        }
    }
}

impl Drop for HostExternalTexture {
    fn drop(&mut self) {
        self.dispose_gpu_resources();
    }
}

pub struct HostBitmapData {
    /// Backing bitmap for CPU-uploaded/decoded bitmaps (`Some(...)`), or `None` for external
    /// textures (whose optional live GPU bitmap resides in `external_texture.imported_bitmap`).
    pub bitmap: Option<Arc<SharedBitmapImpl>>,
    pub width: u32,
    pub height: u32,
    /// Optional straight RGBA8 shadow buffer populated on sub-rect updates so partial uploads
    /// stay exact across all backends without destroying/recreating the external bitmap handle.
    /// Always `None` for external textures (zero CPU buffer allocation / zero readback).
    pub rgba_shadow: Option<Vec<u8>>,
    /// Present for Host C ABI v1.5 zero-copy external texture bitmap handles.
    pub external_texture: Option<HostExternalTexture>,
}

#[derive(Clone)]
pub struct HostBitmap {
    pub data: Rc<RefCell<HostBitmapData>>,
}

impl HostBitmap {
    #[inline]
    pub fn from_shared(bitmap: Arc<SharedBitmapImpl>, rgba_shadow: Option<Vec<u8>>) -> Self {
        let sz = bitmap.pixel_size();
        Self {
            data: Rc::new(RefCell::new(HostBitmapData {
                bitmap: Some(bitmap),
                width: sz.width.max(0) as u32,
                height: sz.height.max(0) as u32,
                rgba_shadow,
                external_texture: None,
            })),
        }
    }

    #[inline]
    pub fn from_external(external: HostExternalTexture) -> Self {
        let width = external.desc.width;
        let height = external.desc.height;
        Self {
            data: Rc::new(RefCell::new(HostBitmapData {
                bitmap: None,
                width,
                height,
                rgba_shadow: None,
                external_texture: Some(external),
            })),
        }
    }

    #[inline]
    pub fn shared_bitmap(&self) -> Option<Arc<SharedBitmapImpl>> {
        let data = self.data.borrow();
        if let Some(ref ext) = data.external_texture {
            return ext.imported_bitmap.as_ref().map(Arc::clone);
        }
        data.bitmap.as_ref().map(Arc::clone)
    }

    #[inline]
    pub fn pixel_size(&self) -> PixelSize {
        let data = self.data.borrow();
        if let Some(ref ext) = data.external_texture {
            return PixelSize::new(ext.desc.width as i32, ext.desc.height as i32);
        }
        if let Some(ref bmp) = data.bitmap {
            return bmp.pixel_size();
        }
        PixelSize::new(data.width as i32, data.height as i32)
    }
}

pub struct HostGeometry {
    pub geometry: Arc<dyn IGeometryImpl>,
}

pub struct HostGlyphRun {
    pub glyph_run: Arc<dyn IGlyphRunImpl>,
}

pub struct HostFont {
    pub typeface: Rc<GlyphTypeface>,
}

/// Resolves any active `IPlatformGraphics` provider registered by the OS windowing backend
/// (`MetalPlatformGraphics` on macOS, `Win32Platform` on Windows, `FerroX11Platform` on Linux).
pub fn resolve_platform_graphics() -> Option<Arc<dyn IPlatformGraphics>> {
    FerroLocator::current()
        .get_service::<Arc<dyn IPlatformGraphics>>()
        .map(|rc| Arc::clone(&*rc))
}

/// Attaches the ambient `IPlatformGraphics` provider to `renderer` when present so GPU backends
/// (QuartzMetal, ProGPU/Metal, VelloGpu/Hybrid, Skia GPU) bind directly to hardware swapchains.
pub fn attach_platform_graphics(renderer: Renderer) -> Renderer {
    if renderer.platform_graphics().is_some() {
        return renderer;
    }
    if let Some(gfx) = resolve_platform_graphics() {
        return renderer.with_platform_graphics(gfx);
    }
    renderer
}

/// Publishes the active renderer's `IPlatformRenderInterface`, `IFontManagerImpl`, and optional
/// `ITextShaperImpl` into `FerroLocator` so platform window targets and backends (e.g. Metal,
/// Quartz, ProGPU, Direct2D, HarfBuzz) resolve them seamlessly.
fn publish_renderer_services(renderer: &Renderer) {
    use ferroui_rendering_contracts::platform::{
        IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl,
    };
    let locator = FerroLocator::current_mutable();
    locator
        .bind::<dyn IPlatformRenderInterface>()
        .to_constant(Rc::clone(renderer.render_interface()))
        .bind::<dyn IFontManagerImpl>()
        .to_constant(Rc::clone(renderer.font_manager()));
    if let Some(shaper) = renderer.text_shaper() {
        locator
            .bind::<dyn ITextShaperImpl>()
            .to_constant(Rc::clone(shaper));
    }
}

impl HostRenderer {
    pub fn create(
        requested_backend: u32,
        cfg: Option<&FerroHostRendererConfig>,
    ) -> Result<Self, FerroHostStatus> {
        let _max_gpu_cache = cfg.map(|c| c.max_gpu_cache_bytes).unwrap_or(0);

        let created = match requested_backend {
            FERRO_HOST_REN_AUTO => Self::create_auto(_max_gpu_cache),
            FERRO_HOST_REN_VELLO_CPU => Self::create_vello_cpu(),
            FERRO_HOST_REN_VELLO_HYBRID => Self::create_vello_hybrid(_max_gpu_cache),
            FERRO_HOST_REN_VELLO_GPU => Self::create_vello_gpu(_max_gpu_cache),
            FERRO_HOST_REN_SKIA => Self::create_skia(_max_gpu_cache),
            FERRO_HOST_REN_DIRECT2D => Self::create_direct2d(),
            FERRO_HOST_REN_QUARTZ => Self::create_quartz(),
            FERRO_HOST_REN_PROGPU => Self::create_progpu(),
            FERRO_HOST_REN_PROGPU_RUST => Self::create_progpu_rust(),
            FERRO_HOST_REN_SOFTWARE_HEADLESS => Self::create_software_headless(),
            FERRO_HOST_REN_SKIA_GRAPHITE => Self::create_skia_graphite(_max_gpu_cache),
            _ => {
                set_last_error(format!("unknown render backend id: {requested_backend}"));
                Err(FERRO_HOST_ERR_INVALID_ARG)
            }
        }?;
        publish_renderer_services(&created.renderer);
        Ok(created)
    }

    fn create_auto(max_gpu_cache: u64) -> Result<Self, FerroHostStatus> {
        if let Ok(env_val) = std::env::var("FERROUI_HOST_RENDER_BACKEND")
            .or_else(|_| std::env::var("FERROUI_RENDER_BACKEND"))
        {
            let norm = env_val.trim().to_ascii_lowercase().replace(['-', '_', '.'], "");
            let override_res = match norm.as_str() {
                "vellocpu" | "software" | "headless" => Some(Self::create_vello_cpu()),
                "vellohybrid" => Some(Self::create_vello_hybrid(max_gpu_cache)),
                "vellogpu" => Some(Self::create_vello_gpu(max_gpu_cache)),
                "skia" => Some(Self::create_skia(max_gpu_cache)),
                "skiagraphite" | "graphite" => Some(Self::create_skia_graphite(max_gpu_cache)),
                "direct2d" | "d2d" => Some(Self::create_direct2d()),
                "quartz" => Some(Self::create_quartz()),
                "progpu" => Some(Self::create_progpu()),
                "progpurust" => Some(Self::create_progpu_rust()),
                _ => None,
            };
            if let Some(Ok(r)) = override_res {
                return Ok(r);
            }
        }
        // Prefer hardware-accelerated GPU backends when compiled in; fall back to VelloCpu.
        #[cfg(all(feature = "direct2d", windows))]
        {
            let _ = max_gpu_cache;
            return Self::create_direct2d();
        }
        #[cfg(all(
            not(all(feature = "direct2d", windows)),
            feature = "skia-graphite"
        ))]
        {
            if ferroui_render::skia::SkiaPlatform::is_graphite_available() {
                return Self::create_skia_graphite(max_gpu_cache);
            }
        }
        #[cfg(all(
            not(all(feature = "direct2d", windows)),
            feature = "progpu-rust"
        ))]
        {
            let _ = max_gpu_cache;
            return Self::create_progpu_rust();
        }
        #[cfg(all(
            not(all(feature = "direct2d", windows)),
            not(feature = "progpu-rust"),
            feature = "progpu"
        ))]
        {
            let _ = max_gpu_cache;
            return Self::create_progpu();
        }
        #[cfg(all(
            not(all(feature = "direct2d", windows)),
            not(feature = "progpu-rust"),
            not(feature = "progpu"),
            feature = "quartz",
            any(target_os = "macos", target_os = "ios")
        ))]
        {
            let _ = max_gpu_cache;
            return Self::create_quartz();
        }
        #[cfg(all(
            not(all(feature = "direct2d", windows)),
            not(feature = "progpu-rust"),
            not(feature = "progpu"),
            not(all(feature = "quartz", any(target_os = "macos", target_os = "ios"))),
            feature = "vello-hybrid"
        ))]
        {
            return Self::create_vello_hybrid(max_gpu_cache);
        }
        #[cfg(all(
            not(all(feature = "direct2d", windows)),
            not(feature = "progpu-rust"),
            not(feature = "progpu"),
            not(all(feature = "quartz", any(target_os = "macos", target_os = "ios"))),
            not(feature = "vello-hybrid"),
            feature = "vello-gpu"
        ))]
        {
            return Self::create_vello_gpu(max_gpu_cache);
        }
        #[cfg(all(
            not(all(feature = "direct2d", windows)),
            not(feature = "progpu-rust"),
            not(feature = "progpu"),
            not(all(feature = "quartz", any(target_os = "macos", target_os = "ios"))),
            not(feature = "vello-hybrid"),
            not(feature = "vello-gpu"),
            feature = "skia"
        ))]
        {
            return Self::create_skia(max_gpu_cache);
        }
        #[cfg(all(
            not(all(feature = "direct2d", windows)),
            not(feature = "progpu-rust"),
            not(feature = "progpu"),
            not(all(feature = "quartz", any(target_os = "macos", target_os = "ios"))),
            not(feature = "vello-hybrid"),
            not(feature = "vello-gpu"),
            not(feature = "skia"),
            feature = "vello-cpu"
        ))]
        {
            let _ = max_gpu_cache;
            return Self::create_vello_cpu();
        }
        #[allow(unreachable_code)]
        {
            let _ = max_gpu_cache;
            set_last_error("no rendering backend feature is enabled in ferroui-host-capi");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_vello_cpu() -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "vello-cpu")]
        {
            Ok(Self {
                renderer: Renderer::vello_cpu(),
                active_backend: FERRO_HOST_REN_VELLO_CPU,
            })
        }
        #[cfg(not(feature = "vello-cpu"))]
        {
            set_last_error("VelloCpu backend requires feature `vello-cpu`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_vello_hybrid(max_gpu_cache: u64) -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "vello-hybrid")]
        {
            let mut opts = ferroui_render::vello::VelloOptions::default();
            opts.rendering_modes = [
                Some(ferroui_render::vello::VelloRenderingMode::Hybrid),
                Some(ferroui_render::vello::VelloRenderingMode::Cpu),
                None,
            ];
            if max_gpu_cache > 0 {
                opts.max_gpu_resource_size_bytes = Some(max_gpu_cache.min(i64::MAX as u64) as i64);
            }
            Ok(Self {
                renderer: attach_platform_graphics(Renderer::vello(opts)),
                active_backend: FERRO_HOST_REN_VELLO_HYBRID,
            })
        }
        #[cfg(not(feature = "vello-hybrid"))]
        {
            let _ = max_gpu_cache;
            set_last_error("VelloHybrid backend requires feature `vello-hybrid`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_vello_gpu(max_gpu_cache: u64) -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "vello-gpu")]
        {
            let mut opts = ferroui_render::vello::VelloOptions::default();
            opts.rendering_modes = [
                Some(ferroui_render::vello::VelloRenderingMode::Gpu),
                Some(ferroui_render::vello::VelloRenderingMode::Cpu),
                None,
            ];
            if max_gpu_cache > 0 {
                opts.max_gpu_resource_size_bytes = Some(max_gpu_cache.min(i64::MAX as u64) as i64);
            }
            Ok(Self {
                renderer: attach_platform_graphics(Renderer::vello(opts)),
                active_backend: FERRO_HOST_REN_VELLO_GPU,
            })
        }
        #[cfg(not(feature = "vello-gpu"))]
        {
            let _ = max_gpu_cache;
            set_last_error("VelloGpu backend requires feature `vello-gpu`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_skia(max_gpu_cache: u64) -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "skia")]
        {
            let mut opts = ferroui_render::skia::SkiaOptions::default();
            opts.gpu_backend = ferroui_render::skia::SkiaGpuBackendPreference::Ganesh;
            if max_gpu_cache > 0 {
                opts.max_gpu_resource_size_bytes = Some(max_gpu_cache.min(i64::MAX as u64) as i64);
            }
            Ok(Self {
                renderer: attach_platform_graphics(Renderer::skia(opts)),
                active_backend: FERRO_HOST_REN_SKIA,
            })
        }
        #[cfg(not(feature = "skia"))]
        {
            let _ = max_gpu_cache;
            set_last_error("Skia backend requires feature `skia`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_skia_graphite(max_gpu_cache: u64) -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "skia-graphite")]
        {
            if !ferroui_render::skia::SkiaPlatform::is_graphite_available() {
                set_last_error(
                    "SkiaGraphite backend requires Graphite support (Metal on Apple, or `skia-graphite-vulkan` / `skia-graphite-dawn`)",
                );
                return Err(FERRO_HOST_ERR_UNSUPPORTED);
            }
            let mut opts = ferroui_render::skia::SkiaOptions::default();
            opts.gpu_backend = ferroui_render::skia::SkiaGpuBackendPreference::Graphite;
            if max_gpu_cache > 0 {
                opts.max_gpu_resource_size_bytes = Some(max_gpu_cache.min(i64::MAX as u64) as i64);
            }
            Ok(Self {
                renderer: attach_platform_graphics(Renderer::skia_graphite(opts)),
                active_backend: FERRO_HOST_REN_SKIA_GRAPHITE,
            })
        }
        #[cfg(not(feature = "skia-graphite"))]
        {
            let _ = max_gpu_cache;
            set_last_error("SkiaGraphite backend requires feature `skia-graphite`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_direct2d() -> Result<Self, FerroHostStatus> {
        #[cfg(all(feature = "direct2d", windows))]
        {
            Ok(Self {
                renderer: attach_platform_graphics(Renderer::direct2d()),
                active_backend: FERRO_HOST_REN_DIRECT2D,
            })
        }
        #[cfg(not(all(feature = "direct2d", windows)))]
        {
            set_last_error("Direct2D backend requires Windows and feature `direct2d`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_quartz() -> Result<Self, FerroHostStatus> {
        #[cfg(all(feature = "quartz", any(target_os = "macos", target_os = "ios")))]
        {
            Ok(Self {
                renderer: attach_platform_graphics(Renderer::quartz()),
                active_backend: FERRO_HOST_REN_QUARTZ,
            })
        }
        #[cfg(not(all(feature = "quartz", any(target_os = "macos", target_os = "ios"))))]
        {
            set_last_error("Quartz backend requires macOS/iOS and feature `quartz`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_progpu() -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "progpu")]
        {
            let (render_interface, font_manager, text_shaper) = ferroui_progpu::create_standalone();
            let renderer = Renderer::from_parts(
                RenderBackendKind::ProGpu,
                render_interface,
                font_manager,
                Some(text_shaper),
                resolve_platform_graphics(),
            );
            Ok(Self {
                renderer,
                active_backend: FERRO_HOST_REN_PROGPU,
            })
        }
        #[cfg(not(feature = "progpu"))]
        {
            set_last_error("ProGPU backend requires feature `progpu`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_progpu_rust() -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "progpu-rust")]
        {
            let (render_interface, font_manager, text_shaper) =
                ferroui_progpu_rust::create_standalone();
            let renderer = Renderer::from_parts(
                RenderBackendKind::ProGpu,
                render_interface,
                font_manager,
                Some(text_shaper),
                resolve_platform_graphics(),
            );
            Ok(Self {
                renderer,
                active_backend: FERRO_HOST_REN_PROGPU_RUST,
            })
        }
        #[cfg(not(feature = "progpu-rust"))]
        {
            set_last_error("ProGPU.Rust backend requires feature `progpu-rust`");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    fn create_software_headless() -> Result<Self, FerroHostStatus> {
        #[cfg(feature = "vello-cpu")]
        {
            return Ok(Self {
                renderer: Renderer::vello_cpu(),
                active_backend: FERRO_HOST_REN_SOFTWARE_HEADLESS,
            });
        }
        #[cfg(all(not(feature = "vello-cpu"), feature = "skia"))]
        {
            return Ok(Self {
                renderer: Renderer::skia(ferroui_render::skia::SkiaOptions::default()),
                active_backend: FERRO_HOST_REN_SOFTWARE_HEADLESS,
            });
        }
        #[allow(unreachable_code)]
        {
            set_last_error("SoftwareHeadless backend requires `vello-cpu` or `skia` feature");
            Err(FERRO_HOST_ERR_UNSUPPORTED)
        }
    }

    /// Uploads tightly-packed or strided straight RGBA8 pixels into a backend `SharedBitmapImpl`.
    pub fn load_rgba_bitmap(
        &self,
        width: u32,
        height: u32,
        stride: u32,
        rgba: &[u8],
    ) -> Arc<SharedBitmapImpl> {
        let ri = self.renderer.render_interface();
        let size = PixelSize::new(width as i32, height as i32);
        let dpi = Vector::new(96.0, 96.0);
        if ri.is_supported_bitmap_pixel_format(PixelFormat::RGBA8888) {
            ri.load_bitmap_from_pixels(
                PixelFormat::RGBA8888,
                AlphaFormat::Unpremul,
                rgba,
                size,
                dpi,
                stride as i32,
            )
        } else {
            // Convert straight RGBA8 -> premultiplied BGRA8 for backends that only accept BGRA8888 (e.g. Direct2D).
            let tight_stride = (width as usize) * 4;
            let mut bgra = vec![0u8; tight_stride * (height as usize)];
            for row in 0..(height as usize) {
                let src_row = &rgba[row * (stride as usize)..row * (stride as usize) + tight_stride];
                let dst_row = &mut bgra[row * tight_stride..(row + 1) * tight_stride];
                for (src_px, dst_px) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                    let a = src_px[3] as u16;
                    dst_px[0] = ((src_px[2] as u16 * a + 127) / 255) as u8;
                    dst_px[1] = ((src_px[1] as u16 * a + 127) / 255) as u8;
                    dst_px[2] = ((src_px[0] as u16 * a + 127) / 255) as u8;
                    dst_px[3] = src_px[3];
                }
            }
            ri.load_bitmap_from_pixels(
                PixelFormat::BGRA8888,
                AlphaFormat::Premul,
                &bgra,
                size,
                dpi,
                tight_stride as i32,
            )
        }
    }

    pub fn create_bitmap_rgba(
        &self,
        width: u32,
        height: u32,
        stride: u32,
        rgba: &[u8],
    ) -> Result<HostBitmap, FerroHostStatus> {
        if width == 0 || height == 0 {
            set_last_error("bitmap width and height must be > 0");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let min_row = (width as usize).saturating_mul(4);
        let effective_stride = if stride == 0 { min_row } else { stride as usize };
        if effective_stride < min_row {
            set_last_error("bitmap stride smaller than width * 4");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let needed = effective_stride.saturating_mul(height as usize);
        if rgba.len() < needed {
            set_last_error("bitmap RGBA buffer smaller than stride * height");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let bitmap = self.load_rgba_bitmap(width, height, effective_stride as u32, rgba);
        // Keep a tight RGBA8 shadow copy only when bitmap is moderate size (<= 16 MiB) so
        // subsequent sub-rect `bitmap_update_rgba` calls can patch in-place without readback.
        let tight_bytes = min_row.saturating_mul(height as usize);
        let shadow = if tight_bytes <= 16 * 1024 * 1024 {
            let mut buf = vec![0u8; tight_bytes];
            if effective_stride == min_row {
                buf.copy_from_slice(&rgba[..tight_bytes]);
            } else {
                for row in 0..(height as usize) {
                    let src = &rgba[row * effective_stride..row * effective_stride + min_row];
                    buf[row * min_row..(row + 1) * min_row].copy_from_slice(src);
                }
            }
            Some(buf)
        } else {
            None
        };
        Ok(HostBitmap::from_shared(bitmap, shadow))
    }

    /// Updates pixels of an existing `HostBitmap` in place (full image or sub-rectangle) without
    /// destroying/recreating its handle. All retained `DrawCmd::Bitmap` commands referencing the
    /// handle automatically observe the updated pixels on the next render frame.
    #[allow(clippy::too_many_arguments)]
    pub fn update_bitmap_rgba(
        &self,
        target: &HostBitmap,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        stride: u32,
        rgba: &[u8],
    ) -> FerroHostStatus {
        if width == 0 || height == 0 {
            set_last_error("bitmap update width and height must be > 0");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let min_row = (width as usize).saturating_mul(4);
        let effective_stride = if stride == 0 { min_row } else { stride as usize };
        if effective_stride < min_row {
            set_last_error("bitmap update stride smaller than width * 4");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let needed = effective_stride.saturating_mul(height as usize);
        if rgba.len() < needed {
            set_last_error("bitmap update RGBA buffer smaller than stride * height");
            return FERRO_HOST_ERR_INVALID_ARG;
        }

        let mut data = target.data.borrow_mut();
        if data.external_texture.is_some() {
            set_last_error("cannot apply CPU RGBA update to a zero-copy external texture bitmap");
            return FERRO_HOST_ERR_UNSUPPORTED;
        }
        let is_full_replace = x == 0 && y == 0 && width == data.width && height == data.height;
        if is_full_replace {
            let new_bmp = self.load_rgba_bitmap(width, height, effective_stride as u32, rgba);
            data.bitmap = Some(new_bmp);
            if let Some(ref mut shadow) = data.rgba_shadow {
                let tight_bytes = min_row.saturating_mul(height as usize);
                if shadow.len() == tight_bytes {
                    if effective_stride == min_row {
                        shadow.copy_from_slice(&rgba[..tight_bytes]);
                    } else {
                        for row in 0..(height as usize) {
                            let src = &rgba[row * effective_stride..row * effective_stride + min_row];
                            shadow[row * min_row..(row + 1) * min_row].copy_from_slice(src);
                        }
                    }
                }
            }
            BITMAP_MUTATION_EPOCH.fetch_add(1, Ordering::Relaxed);
            return FERRO_HOST_OK;
        }

        // Sub-rectangle patch: validate bounds and patch RGBA shadow, then re-upload cleanly.
        if x.saturating_add(width) > data.width || y.saturating_add(height) > data.height {
            set_last_error("bitmap sub-rect update exceeds bitmap bounds");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let data_w = data.width;
        let data_h = data.height;
        let full_w = data_w as usize;
        let full_h = data_h as usize;
        let full_stride = full_w.saturating_mul(4);
        let Some(ref mut shadow) = data.rgba_shadow else {
            set_last_error("sub-rect bitmap update requires an RGBA-backed bitmap");
            return FERRO_HOST_ERR_UNSUPPORTED;
        };
        if shadow.len() < full_stride.saturating_mul(full_h) {
            set_last_error("bitmap shadow buffer size mismatch");
            return FERRO_HOST_ERR_BACKEND_ERROR;
        }
        let x_bytes = (x as usize).saturating_mul(4);
        for row in 0..(height as usize) {
            let src = &rgba[row * effective_stride..row * effective_stride + min_row];
            let dst_off = ((y as usize) + row) * full_stride + x_bytes;
            shadow[dst_off..dst_off + min_row].copy_from_slice(src);
        }
        let new_bmp = self.load_rgba_bitmap(data_w, data_h, full_stride as u32, shadow);
        data.bitmap = Some(new_bmp);
        BITMAP_MUTATION_EPOCH.fetch_add(1, Ordering::Relaxed);
        FERRO_HOST_OK
    }

    /// Returns `true` ONLY when this renderer is backed by a live GPU context exposing
    /// `IExternalObjectsRenderInterfaceContextFeature` with at least one supported external
    /// image handle type. Always returns `false` on CPU/software backends.
    #[cfg(test)]
    pub fn supports_external_textures(&self) -> bool {
        if matches!(
            self.active_backend,
            FERRO_HOST_REN_VELLO_CPU | FERRO_HOST_REN_SOFTWARE_HEADLESS
        ) {
            return false;
        }
        let backend_ctx = self.renderer.backend_context();
        let Some(feature_any) = backend_ctx
            .try_get_feature(TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>())
        else {
            return false;
        };
        let Some(feature) = feature_any
            .downcast_ref::<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>>()
        else {
            return false;
        };
        !feature.supported_image_handle_types().is_empty()
    }

    /// Returns per-renderer Host C ABI capability flags, advertising
    /// `FERRO_HOST_CAP_EXTERNAL_TEXTURES` ONLY on live GPU backends that expose external texture
    /// import (never on software backends).
    #[cfg(test)]
    pub fn capability_flags(&self) -> u64 {
        let mut caps = crate::ferro_host_capabilities();
        if !self.supports_external_textures() {
            caps &= !FERRO_HOST_CAP_EXTERNAL_TEXTURES;
        }
        caps
    }

    /// Validates a Host C ABI v1.5 `FerroHostExternalTextureDesc`, matching
    /// `ProGPU.FerroUI.Interop.FerroExternalTextureBridge.TryValidate`.
    pub fn validate_external_texture_desc(
        desc: &FerroHostExternalTextureDesc,
    ) -> Result<(), FerroHostStatus> {
        let expected_size = size_of::<FerroHostExternalTextureDesc>() as u32;
        if desc.struct_size != expected_size {
            set_last_error(format!(
                "invalid FerroHostExternalTextureDesc.struct_size: got {}, expected {expected_size}",
                desc.struct_size
            ));
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        if !(FERRO_HOST_EXT_TEX_HANDLE_IOSURFACE..=FERRO_HOST_EXT_TEX_HANDLE_WEBGPU_VIDEO_FRAME)
            .contains(&desc.handle_kind)
        {
            set_last_error(format!(
                "invalid external texture handle_kind: {} (expected 1..=7)",
                desc.handle_kind
            ));
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        if !(FERRO_HOST_EXT_TEX_FORMAT_RGBA8..=FERRO_HOST_EXT_TEX_FORMAT_RGBA16F)
            .contains(&desc.pixel_format)
        {
            set_last_error(format!(
                "invalid external texture pixel_format: {} (expected 1..=5)",
                desc.pixel_format
            ));
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        if desc.color_space > FERRO_HOST_EXT_TEX_COLOR_BT2020_PQ_FULL {
            set_last_error(format!(
                "invalid external texture color_space: {} (expected 0..=6)",
                desc.color_space
            ));
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        if desc.fence_kind > FERRO_HOST_EXT_TEX_FENCE_DAWN_SHARED_FENCE {
            set_last_error(format!(
                "invalid external texture fence_kind: {} (expected 0..=5)",
                desc.fence_kind
            ));
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        if desc.width == 0
            || desc.height == 0
            || desc.width > i32::MAX as u32
            || desc.height > i32::MAX as u32
        {
            set_last_error(format!(
                "external texture dimensions must be positive and within i32::MAX (got {}x{})",
                desc.width, desc.height
            ));
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        if !desc.hdr_max_luminance_nits.is_finite() || desc.hdr_max_luminance_nits < 0.0 {
            set_last_error(format!(
                "external texture hdr_max_luminance_nits must be finite and non-negative (got {})",
                desc.hdr_max_luminance_nits
            ));
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }

        let is_planar = matches!(
            desc.pixel_format,
            FERRO_HOST_EXT_TEX_FORMAT_NV12 | FERRO_HOST_EXT_TEX_FORMAT_P010
        );
        if is_planar {
            if desc.width < 2
                || desc.height < 2
                || (desc.width & 1) != 0
                || (desc.height & 1) != 0
            {
                set_last_error(format!(
                    "planar NV12/P010 external texture requires even width and height >= 2 (got {}x{})",
                    desc.width, desc.height
                ));
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
        } else if (desc.flags & FERRO_HOST_EXT_TEX_FLAG_UNFILTERABLE_PLANAR) != 0 {
            set_last_error(
                "FERRO_HOST_EXT_TEX_FLAG_UNFILTERABLE_PLANAR is only valid for planar NV12/P010 formats",
            );
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }

        if desc.handle_kind == FERRO_HOST_EXT_TEX_HANDLE_DMABUF {
            // Valid POSIX fds are `0..=i32::MAX` (`fd == 0` is valid!).
            // `INVALID_NATIVE_HANDLE` (`u64::MAX`) represents an invalid/absent fd.
            if !is_valid_posix_fd(desc.primary_handle) {
                set_last_error(
                    "DMA-BUF primary_handle must be a valid non-negative POSIX fd (0..=i32::MAX)",
                );
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
            if desc.secondary_handle != INVALID_NATIVE_HANDLE
                && !is_valid_posix_fd(desc.secondary_handle)
            {
                set_last_error(
                    "DMA-BUF secondary_handle must be a valid non-negative POSIX fd or INVALID_NATIVE_HANDLE (u64::MAX)",
                );
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
        } else if desc.primary_handle == 0 || desc.primary_handle == INVALID_NATIVE_HANDLE {
            set_last_error("external texture primary_handle must be a valid non-zero handle");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }

        if desc.handle_kind == FERRO_HOST_EXT_TEX_HANDLE_IOSURFACE {
            let (primary_plane, secondary_plane) =
                decode_iosurface_plane_indices(desc.secondary_handle);
            if primary_plane >= MAX_IOSURFACE_PLANES || secondary_plane >= MAX_IOSURFACE_PLANES {
                set_last_error(format!(
                    "IOSurface plane indices must be < {MAX_IOSURFACE_PLANES} (got primary={primary_plane}, secondary={secondary_plane})"
                ));
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
        }

        if desc.handle_kind == FERRO_HOST_EXT_TEX_HANDLE_SAME_DEVICE_VIEW
            && is_planar
            && (desc.secondary_handle == 0 || desc.secondary_handle == INVALID_NATIVE_HANDLE)
        {
            set_last_error(
                "planar SAME_DEVICE_VIEW external texture requires a non-zero secondary_handle (chroma view)",
            );
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }

        let uses_keyed_mutex = (desc.flags & FERRO_HOST_EXT_TEX_FLAG_USES_KEYED_MUTEX) != 0;
        if (uses_keyed_mutex || desc.fence_kind == FERRO_HOST_EXT_TEX_FENCE_DXGI_KEYED_MUTEX)
            && desc.handle_kind != FERRO_HOST_EXT_TEX_HANDLE_DXGI_SHARED_HANDLE
        {
            set_last_error("DXGI keyed mutex synchronization is only valid for DXGI_SHARED_HANDLE");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        if desc.fence_kind == FERRO_HOST_EXT_TEX_FENCE_SYNC_FD {
            if !is_valid_posix_fd(desc.fence_handle) {
                set_last_error(
                    "SYNC_FD fence_handle must be a valid non-negative POSIX fd (0..=i32::MAX)",
                );
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
        } else if matches!(
            desc.fence_kind,
            FERRO_HOST_EXT_TEX_FENCE_METAL_SHARED_EVENT
                | FERRO_HOST_EXT_TEX_FENCE_D3D12_FENCE_NT_HANDLE
                | FERRO_HOST_EXT_TEX_FENCE_DAWN_SHARED_FENCE
        ) && (desc.fence_handle == 0 || desc.fence_handle == INVALID_NATIVE_HANDLE)
        {
            set_last_error("external texture fence_kind requires a valid non-zero fence_handle");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }

        Ok(())
    }

    /// Attempts to import `desc` directly into the active GPU backend's
    /// `IExternalObjectsRenderInterfaceContextFeature` with zero CPU copies.
    ///
    /// - On CPU/software backends (`VELLO_CPU`, `SOFTWARE_HEADLESS`) or headless GPU contexts
    ///   without a live `IExternalObjectsRenderInterfaceContextFeature`, returns `Ok((None, None))`.
    /// - On live GPU backends exposing `IExternalObjectsRenderInterfaceContextFeature`, any
    ///   unsupported handle/format or import/acquisition failure returns a real `Err(status)`
    ///   instead of silently succeeding with `imported_bitmap: None`.
    fn try_import_live_external_texture(
        &self,
        desc: &FerroHostExternalTextureDesc,
    ) -> Result<
        (
            Option<Rc<dyn IPlatformRenderInterfaceImportedImage>>,
            Option<Arc<SharedBitmapImpl>>,
        ),
        FerroHostStatus,
    > {
        if matches!(
            self.active_backend,
            FERRO_HOST_REN_VELLO_CPU | FERRO_HOST_REN_SOFTWARE_HEADLESS
        ) {
            return Ok((None, None));
        }

        let backend_ctx = self.renderer.backend_context();
        let Some(feature_any) = backend_ctx
            .try_get_feature(TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>())
        else {
            return Ok((None, None));
        };
        let Some(feature) = feature_any
            .downcast_ref::<Rc<dyn IExternalObjectsRenderInterfaceContextFeature>>()
            .cloned()
        else {
            return Ok((None, None));
        };

        let supported = feature.supported_image_handle_types();
        let handle_type: &'static str = match desc.handle_kind {
            FERRO_HOST_EXT_TEX_HANDLE_IOSURFACE => {
                KnownPlatformGraphicsExternalImageHandleTypes::IO_SURFACE_REF
            }
            FERRO_HOST_EXT_TEX_HANDLE_DMABUF => {
                KnownPlatformGraphicsExternalImageHandleTypes::DMA_BUF_FILE_DESCRIPTOR
            }
            FERRO_HOST_EXT_TEX_HANDLE_AHARDWAREBUFFER => {
                KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER
            }
            FERRO_HOST_EXT_TEX_HANDLE_DXGI_SHARED_HANDLE => {
                if supported.iter().any(|t| {
                    t == KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE
                }) {
                    KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE
                } else {
                    KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_GLOBAL_SHARED_HANDLE
                }
            }
            FERRO_HOST_EXT_TEX_HANDLE_DAWN_SHARED_MEMORY => {
                KnownPlatformGraphicsExternalImageHandleTypes::DAWN_SHARED_TEXTURE_MEMORY
            }
            FERRO_HOST_EXT_TEX_HANDLE_SAME_DEVICE_VIEW => {
                KnownPlatformGraphicsExternalImageHandleTypes::SAME_DEVICE_WEBGPU_TEXTURE
            }
            FERRO_HOST_EXT_TEX_HANDLE_WEBGPU_VIDEO_FRAME => {
                KnownPlatformGraphicsExternalImageHandleTypes::BROWSER_TRANSFERRED_FRAME
            }
            other => {
                set_last_error(format!("unsupported external texture handle_kind: {other}"));
                return Err(FERRO_HOST_ERR_UNSUPPORTED);
            }
        };
        if !supported.iter().any(|t| t == handle_type) {
            set_last_error(format!(
                "active GPU backend does not support external texture handle type '{handle_type}'"
            ));
            return Err(FERRO_HOST_ERR_UNSUPPORTED);
        }

        let is_planar = matches!(
            desc.pixel_format,
            FERRO_HOST_EXT_TEX_FORMAT_NV12 | FERRO_HOST_EXT_TEX_FORMAT_P010
        );
        let drm_format = if desc.drm_fourcc != 0 {
            desc.drm_fourcc
        } else {
            default_drm_fourcc(desc.pixel_format)
        };
        if desc.handle_kind == FERRO_HOST_EXT_TEX_HANDLE_DMABUF {
            if let Some(formats) = feature.supported_dma_buf_formats() {
                if !formats.contains(&PlatformGraphicsDrmFormat::new(drm_format, desc.drm_modifier))
                {
                    set_last_error(format!(
                        "DMA-BUF DRM format 0x{drm_format:08x} modifier 0x{:x} is not supported by active GPU",
                        desc.drm_modifier
                    ));
                    return Err(FERRO_HOST_ERR_UNSUPPORTED);
                }
            }
        }

        let format = match desc.pixel_format {
            FERRO_HOST_EXT_TEX_FORMAT_BGRA8 => PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
            _ => PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm,
        };

        let y_stride = if desc.primary_stride != 0 {
            desc.primary_stride
        } else if desc.pixel_format == FERRO_HOST_EXT_TEX_FORMAT_P010 {
            desc.width.saturating_mul(2)
        } else if is_planar {
            desc.width
        } else if desc.pixel_format == FERRO_HOST_EXT_TEX_FORMAT_RGBA16F {
            desc.width.saturating_mul(8)
        } else {
            desc.width.saturating_mul(4)
        };
        let uv_stride = if desc.secondary_stride != 0 {
            desc.secondary_stride
        } else {
            y_stride
        };

        // Never truncate 64-bit non-DMA-BUF handles (`IOSurface`, `AHardwareBuffer`, `DXGI`,
        // `DawnSharedMemory`, `SameDeviceView`) into `i32` `plane_fds`.
        let dma_buf_properties = if desc.handle_kind == FERRO_HOST_EXT_TEX_HANDLE_DMABUF {
            let primary_fd = desc.primary_handle as i32;
            if is_planar {
                let has_separate_secondary = desc.secondary_handle != INVALID_NATIVE_HANDLE;
                let secondary_fd = if has_separate_secondary {
                    desc.secondary_handle as i32
                } else {
                    primary_fd
                };
                let uv_offset = if has_separate_secondary {
                    0
                } else {
                    y_stride.saturating_mul(desc.height)
                };
                Some(PlatformGraphicsExternalImageDmaBufProperties {
                    drm_format,
                    drm_modifier: desc.drm_modifier,
                    plane_count: 2,
                    plane_fds: Some(vec![primary_fd, secondary_fd]),
                    plane_strides: Some(vec![y_stride, uv_stride]),
                    plane_offsets: Some(vec![0, uv_offset]),
                })
            } else {
                Some(PlatformGraphicsExternalImageDmaBufProperties {
                    drm_format,
                    drm_modifier: desc.drm_modifier,
                    plane_count: 1,
                    plane_fds: Some(vec![primary_fd]),
                    plane_strides: Some(vec![y_stride]),
                    plane_offsets: Some(vec![0]),
                })
            }
        } else if is_planar {
            // Non-DMA-BUF planar handles (`IOSurface`, `AHardwareBuffer`, `DXGI`, `SameDeviceView`):
            // carry DRM fourcc and plane strides without truncating 64-bit pointers to `plane_fds`.
            Some(PlatformGraphicsExternalImageDmaBufProperties {
                drm_format,
                drm_modifier: desc.drm_modifier,
                plane_count: 2,
                plane_fds: None,
                plane_strides: Some(vec![y_stride, uv_stride]),
                plane_offsets: Some(vec![0, 0]),
            })
        } else {
            None
        };

        let memory_size = if is_planar {
            (y_stride as u64)
                .saturating_mul(desc.height as u64)
                .saturating_add((uv_stride as u64).saturating_mul((desc.height / 2) as u64))
        } else {
            (y_stride as u64).saturating_mul(desc.height as u64)
        };

        let properties = PlatformGraphicsExternalImageProperties {
            width: desc.width as i32,
            height: desc.height as i32,
            format,
            memory_size,
            memory_offset: 0,
            top_left_origin: (desc.flags & FERRO_HOST_EXT_TEX_FLAG_ORIGIN_BOTTOM_LEFT) == 0,
            vulkan_properties: None,
            dma_buf_properties,
        };
        let handle: Rc<dyn IPlatformHandle> =
            Rc::new(ExternalPlatformHandle::new(desc.primary_handle, handle_type));

        let imported = match catch_unwind(AssertUnwindSafe(|| {
            feature.import_image(handle, properties)
        })) {
            Ok(img) => img,
            Err(_) => {
                set_last_error(format!(
                    "live GPU backend panicked while importing external texture handle '{handle_type}'"
                ));
                return Err(FERRO_HOST_ERR_BACKEND_ERROR);
            }
        };

        let frame_lease = build_external_frame_lease(desc, feature.as_ref(), y_stride, uv_stride)?;
        let acquire_res = catch_unwind(AssertUnwindSafe(|| {
            imported.acquire_shared_bitmap(frame_lease)
        }));

        match acquire_res {
            Ok(Ok(shared_bmp)) => return Ok((Some(imported), Some(shared_bmp))),
            Ok(Err(FrameError::MissingImporter)) => {
                // Legacy backend that has not implemented zero-copy `acquire_shared_bitmap`.
                // Only fall back to non-deadlocking keyed-mutex or fenceless automatic sync.
                // NEVER pass `(&sem, &sem)` for both wait and signal!
                let sync_caps = feature.get_synchronization_capabilities(handle_type);
                let uses_keyed_mutex = (desc.flags & FERRO_HOST_EXT_TEX_FLAG_USES_KEYED_MUTEX) != 0
                    || desc.fence_kind == FERRO_HOST_EXT_TEX_FENCE_DXGI_KEYED_MUTEX;
                if uses_keyed_mutex
                    && sync_caps
                        .contains(CompositionGpuImportedImageSynchronizationCapabilities::KEYED_MUTEX)
                {
                    match catch_unwind(AssertUnwindSafe(|| {
                        imported.snapshot_with_keyed_mutex(
                            desc.acquire_key as u32,
                            desc.release_key as u32,
                        )
                    })) {
                        Ok(bmp) => return Ok((Some(imported), Some(bmp))),
                        Err(_) => {
                            imported.dispose();
                            set_last_error(
                                "external texture keyed-mutex snapshot failed on live GPU backend",
                            );
                            return Err(FERRO_HOST_ERR_BACKEND_ERROR);
                        }
                    }
                }
                if desc.fence_kind == FERRO_HOST_EXT_TEX_FENCE_NONE
                    && sync_caps
                        .contains(CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC)
                {
                    match catch_unwind(AssertUnwindSafe(|| imported.snapshot_with_automatic_sync()))
                    {
                        Ok(bmp) => return Ok((Some(imported), Some(bmp))),
                        Err(_) => {
                            imported.dispose();
                            set_last_error(
                                "external texture automatic-sync snapshot failed on live GPU backend",
                            );
                            return Err(FERRO_HOST_ERR_BACKEND_ERROR);
                        }
                    }
                }
                if let Some(sem_type) = external_fence_semaphore_type(desc.fence_kind) {
                    let supported_sems = feature.supported_semaphore_types();
                    let sem_note = if supported_sems.iter().any(|t| t == sem_type) {
                        format!(
                            "semaphore '{sem_type}' requires zero-copy acquire_shared_bitmap (wait==signal snapshot is forbidden)"
                        )
                    } else {
                        format!("semaphore type '{sem_type}' is not supported by active GPU")
                    };
                    imported.dispose();
                    set_last_error(sem_note);
                    return Err(FERRO_HOST_ERR_UNSUPPORTED);
                }
                imported.dispose();
                set_last_error(format!(
                    "live GPU backend failed to import external texture '{handle_type}' zero-copy"
                ));
                Err(FERRO_HOST_ERR_UNSUPPORTED)
            }
            Ok(Err(err)) => {
                imported.dispose();
                set_last_error(format!(
                    "zero-copy external texture acquire_shared_bitmap failed: {err:?}"
                ));
                let status = match err {
                    FrameError::UnsupportedFormat | FrameError::UnsupportedColor => {
                        FERRO_HOST_ERR_UNSUPPORTED
                    }
                    FrameError::InvalidDimensions => FERRO_HOST_ERR_INVALID_ARG,
                    _ => FERRO_HOST_ERR_BACKEND_ERROR,
                };
                Err(status)
            }
            Err(_) => {
                imported.dispose();
                set_last_error(
                    "live GPU backend panicked during zero-copy acquire_shared_bitmap",
                );
                Err(FERRO_HOST_ERR_BACKEND_ERROR)
            }
        }
    }

    /// Imports a zero-copy external GPU texture descriptor into a `HostBitmap` with zero CPU
    /// staging (`rgba_shadow: None`).
    pub fn import_external_texture(
        &self,
        owner_renderer: FerroHostHandle,
        desc: &FerroHostExternalTextureDesc,
    ) -> Result<HostBitmap, FerroHostStatus> {
        Self::validate_external_texture_desc(desc)?;
        let (imported_image, imported_bitmap) = self.try_import_live_external_texture(desc)?;
        let (primary_plane_index, secondary_plane_index) =
            if desc.handle_kind == FERRO_HOST_EXT_TEX_HANDLE_IOSURFACE {
                decode_iosurface_plane_indices(desc.secondary_handle)
            } else {
                (0, 0)
            };
        let ext = HostExternalTexture {
            owner_renderer,
            desc: *desc,
            generation: 1,
            primary_plane_index,
            secondary_plane_index,
            imported_image,
            imported_bitmap,
        };
        Ok(HostBitmap::from_external(ext))
    }

    /// Updates an existing imported external texture bitmap handle in place with a new descriptor
    /// lease, preserving the `FerroHostHandle` across retained draw lists and bumping mutation
    /// epoch without allocating any CPU shadow buffer.
    pub fn update_external_texture_lease(
        &self,
        owner_renderer: FerroHostHandle,
        target: &HostBitmap,
        desc: &FerroHostExternalTextureDesc,
    ) -> FerroHostStatus {
        if let Err(code) = Self::validate_external_texture_desc(desc) {
            return code;
        }
        {
            let data = target.data.borrow();
            match data.external_texture.as_ref() {
                None => {
                    set_last_error("bitmap handle is not an imported external texture");
                    return FERRO_HOST_ERR_INVALID_ARG;
                }
                Some(ext) if ext.owner_renderer != owner_renderer => {
                    set_last_error("external texture does not belong to the specified renderer");
                    return FERRO_HOST_ERR_INVALID_HANDLE;
                }
                Some(_) => {}
            }
        }

        let (new_imported_image, new_imported_bitmap) =
            match self.try_import_live_external_texture(desc) {
                Ok(pair) => pair,
                Err(code) => return code,
            };
        let (primary_plane_index, secondary_plane_index) =
            if desc.handle_kind == FERRO_HOST_EXT_TEX_HANDLE_IOSURFACE {
                decode_iosurface_plane_indices(desc.secondary_handle)
            } else {
                (0, 0)
            };

        let mut data = target.data.borrow_mut();
        data.width = desc.width;
        data.height = desc.height;
        data.rgba_shadow = None;
        if let Some(ref mut ext) = data.external_texture {
            ext.dispose_gpu_resources();
            ext.desc = *desc;
            ext.generation = ext.generation.wrapping_add(1);
            ext.primary_plane_index = primary_plane_index;
            ext.secondary_plane_index = secondary_plane_index;
            ext.imported_image = new_imported_image;
            ext.imported_bitmap = new_imported_bitmap;
        }
        BITMAP_MUTATION_EPOCH.fetch_add(1, Ordering::Relaxed);
        FERRO_HOST_OK
    }

    /// Validates ownership and deterministically disposes GPU resources on an imported external
    /// texture bitmap prior to handle removal.
    pub fn prepare_release_external_texture(
        owner_renderer: FerroHostHandle,
        target: &HostBitmap,
    ) -> FerroHostStatus {
        let mut data = target.data.borrow_mut();
        match data.external_texture.as_mut() {
            None => {
                set_last_error("bitmap handle is not an imported external texture");
                FERRO_HOST_ERR_INVALID_ARG
            }
            Some(ext) if ext.owner_renderer != owner_renderer => {
                set_last_error("external texture does not belong to the specified renderer");
                FERRO_HOST_ERR_INVALID_HANDLE
            }
            Some(ext) => {
                ext.dispose_gpu_resources();
                BITMAP_MUTATION_EPOCH.fetch_add(1, Ordering::Relaxed);
                FERRO_HOST_OK
            }
        }
    }

    pub fn decode_bitmap(&self, encoded: &[u8]) -> Result<HostBitmap, FerroHostStatus> {
        if encoded.is_empty() {
            set_last_error("encoded bitmap buffer is empty");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let mut cursor = Cursor::new(encoded);
        let bitmap = self
            .renderer
            .render_interface()
            .load_bitmap(&mut cursor)
            .map_err(|err| {
                set_last_error(format!("bitmap decode failed: {err}"));
                FERRO_HOST_ERR_BACKEND_ERROR
            })?;
        Ok(HostBitmap::from_shared(bitmap, None))
    }

    pub fn create_path_geometry(
        &self,
        verbs: &[u8],
        coords: &[f32],
        fill_rule: u32,
    ) -> Result<HostGeometry, FerroHostStatus> {
        let mut needed_coords = 0usize;
        for &verb in verbs {
            needed_coords += match verb {
                FERRO_HOST_VERB_MOVE_TO | FERRO_HOST_VERB_LINE_TO => 2,
                FERRO_HOST_VERB_QUAD_TO => 4,
                FERRO_HOST_VERB_CUBIC_TO => 6,
                FERRO_HOST_VERB_ARC_TO => 7,
                FERRO_HOST_VERB_CLOSE => 0,
                other => {
                    set_last_error(format!("invalid path verb: {other}"));
                    return Err(FERRO_HOST_ERR_INVALID_ARG);
                }
            };
        }
        if coords.len() < needed_coords {
            set_last_error(format!(
                "path coords buffer too short: need {needed_coords}, got {}",
                coords.len()
            ));
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }

        let rule = match fill_rule {
            FERRO_HOST_FILL_EVEN_ODD => FillRule::EvenOdd,
            FERRO_HOST_FILL_NON_ZERO => FillRule::NonZero,
            _ => {
                set_last_error(format!("invalid fill rule: {fill_rule}"));
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
        };

        let geometry = self.renderer.build_path(|pb| {
            pb.fill_rule(rule);
            let mut ci = 0usize;
            for &verb in verbs {
                match verb {
                    FERRO_HOST_VERB_MOVE_TO => {
                        pb.move_to(Point::new(coords[ci] as f64, coords[ci + 1] as f64));
                        ci += 2;
                    }
                    FERRO_HOST_VERB_LINE_TO => {
                        pb.line_to(Point::new(coords[ci] as f64, coords[ci + 1] as f64));
                        ci += 2;
                    }
                    FERRO_HOST_VERB_QUAD_TO => {
                        pb.quadratic_to(
                            Point::new(coords[ci] as f64, coords[ci + 1] as f64),
                            Point::new(coords[ci + 2] as f64, coords[ci + 3] as f64),
                        );
                        ci += 4;
                    }
                    FERRO_HOST_VERB_CUBIC_TO => {
                        pb.cubic_to(
                            Point::new(coords[ci] as f64, coords[ci + 1] as f64),
                            Point::new(coords[ci + 2] as f64, coords[ci + 3] as f64),
                            Point::new(coords[ci + 4] as f64, coords[ci + 5] as f64),
                        );
                        ci += 6;
                    }
                    FERRO_HOST_VERB_ARC_TO => {
                        let end = Point::new(coords[ci] as f64, coords[ci + 1] as f64);
                        let radii = Size::new(coords[ci + 2] as f64, coords[ci + 3] as f64);
                        let rot = coords[ci + 4] as f64;
                        let large = coords[ci + 5] != 0.0;
                        let sweep = if coords[ci + 6] != 0.0 {
                            SweepDirection::Clockwise
                        } else {
                            SweepDirection::CounterClockwise
                        };
                        pb.arc_to(end, radii, rot, large, sweep);
                        ci += 7;
                    }
                    FERRO_HOST_VERB_CLOSE => {
                        pb.close();
                    }
                    _ => unreachable!(),
                }
            }
        });
        Ok(HostGeometry { geometry })
    }

    pub fn combine_geometries(
        &self,
        a: &HostGeometry,
        b: &HostGeometry,
        combine_mode: u32,
    ) -> Result<HostGeometry, FerroHostStatus> {
        let mode = match combine_mode {
            FERRO_HOST_COMBINE_UNION => GeometryCombineMode::Union,
            FERRO_HOST_COMBINE_INTERSECT => GeometryCombineMode::Intersect,
            FERRO_HOST_COMBINE_XOR => GeometryCombineMode::Xor,
            FERRO_HOST_COMBINE_EXCLUDE => GeometryCombineMode::Exclude,
            _ => {
                set_last_error(format!("invalid geometry combine mode: {combine_mode}"));
                return Err(FERRO_HOST_ERR_INVALID_ARG);
            }
        };
        let combined = self.renderer.render_interface().create_combined_geometry(
            mode,
            Arc::clone(&a.geometry),
            Arc::clone(&b.geometry),
        );
        Ok(HostGeometry { geometry: combined })
    }

    /// Loads raw TrueType/OpenType font bytes (including `.ttc`/`.otc` TrueType Collections
    /// at `face_index`) into a retained `HostFont` typeface handle.
    pub fn load_font_bytes(&self, bytes: &[u8], face_index: u32) -> Result<HostFont, FerroHostStatus> {
        if bytes.is_empty() {
            set_last_error("font byte buffer is empty");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let sfnt_bytes = extract_ttc_face(bytes, face_index)?;
        let typeface = self.renderer.load_font_bytes(&sfnt_bytes).map_err(|err| {
            set_last_error(format!("font load_font_bytes failed: {err}"));
            FERRO_HOST_ERR_BACKEND_ERROR
        })?;
        Ok(HostFont { typeface })
    }

    /// Creates a positioned `IGlyphRunImpl` directly from pre-shaped glyph indices,
    /// advance widths, and optional per-glyph `(dx, dy)` offsets (WPF `GlyphRun` / WinForms exact path).
    #[allow(clippy::too_many_arguments)]
    pub fn create_glyph_run_positioned(
        &self,
        font: &HostFont,
        font_size: f32,
        glyph_ids: &[u16],
        advances: Option<&[f32]>,
        offsets_xy: Option<&[f32]>,
        baseline_origin: Point,
    ) -> Result<Arc<dyn IGlyphRunImpl>, FerroHostStatus> {
        let em = if font_size > 0.0 && font_size.is_finite() { font_size as f64 } else { 14.0 };
        let design_em = font.typeface.metrics().design_em_height.max(1) as f64;
        let scale = em / design_em;
        let mut glyphs = Vec::with_capacity(glyph_ids.len());
        for (i, &gid) in glyph_ids.iter().enumerate() {
            let adv = match advances {
                Some(advs) if i < advs.len() => advs[i] as f64,
                _ => font
                    .typeface
                    .try_get_horizontal_glyph_advance(gid)
                    .unwrap_or((design_em * 0.55) as u16) as f64
                    * scale,
            };
            let offset = match offsets_xy {
                Some(offs) if i * 2 + 1 < offs.len() => {
                    Vector::new(offs[i * 2] as f64, offs[i * 2 + 1] as f64)
                }
                _ => Vector::new(0.0, 0.0),
            };
            glyphs.push(GlyphInfo::with_offset(gid, i as i32, adv, offset));
        }
        Ok(self
            .renderer
            .render_interface()
            .create_glyph_run(&font.typeface, em, &glyphs, baseline_origin))
    }

    /// Shapes `text` into a backend `IGlyphRunImpl`. Uses the active text shaper (HarfBuzz,
    /// CoreText, DirectWrite, ProGPU) when available, and falls back to direct `GlyphTypeface`
    /// cmap + horizontal advance metrics when no shaper is compiled in.
    pub fn create_glyph_run_utf8(
        &self,
        family: Option<&str>,
        font_size: f32,
        weight: u32,
        slant: u32,
        text: &str,
        baseline_origin: Point,
    ) -> Result<Arc<dyn IGlyphRunImpl>, FerroHostStatus> {
        let em = if font_size > 0.0 { font_size as f64 } else { 14.0 };
        let style = map_font_style(slant);
        let fw = map_font_weight(weight);
        let typeface = self
            .renderer
            .resolve_typeface(family, style, fw, FontStretch::Normal)
            .map_err(|err| {
                set_last_error(format!("font resolution failed: {err}"));
                FERRO_HOST_ERR_BACKEND_ERROR
            })?;

        if let Ok(run) = self.renderer.shape_glyph_run(text, &typeface, em, baseline_origin, 0.0) {
            return Ok(run);
        }

        // Shaper-free cmap fallback so text renders even with default features (no HarfBuzz).
        let design_em = typeface.metrics().design_em_height.max(1) as f64;
        let scale = em / design_em;
        let cmap = typeface.character_to_glyph_map();
        let mut glyphs = Vec::with_capacity(text.len());
        let mut utf16_idx = 0i32;
        for ch in text.chars() {
            let gid = cmap.try_get_glyph(ch as i32).unwrap_or(0);
            let adv_units = typeface
                .try_get_horizontal_glyph_advance(gid)
                .unwrap_or((design_em * 0.55) as u16) as f64;
            glyphs.push(GlyphInfo::new(gid, utf16_idx, adv_units * scale));
            utf16_idx += ch.len_utf16() as i32;
        }
        Ok(self
            .renderer
            .render_interface()
            .create_glyph_run(&typeface, em, &glyphs, baseline_origin))
    }

    /// Measures UTF-8 text using the resolved typeface & shaper, with deterministic font-free
    /// metric fallback when running in minimal headless environments without installed system fonts.
    pub fn measure_text_utf8(
        &self,
        family: Option<&str>,
        font_size: f32,
        weight: u32,
        slant: u32,
        text: &str,
        max_width: f32,
    ) -> FerroHostTextMetrics {
        let em = if font_size > 0.0 { font_size as f64 } else { 14.0 };
        let style = map_font_style(slant);
        let fw = map_font_weight(weight);

        let resolved = self
            .renderer
            .resolve_typeface(family, style, fw, FontStretch::Normal)
            .ok();

        let (ascent, descent, line_height) = if let Some(ref tf) = resolved {
            let m = tf.metrics();
            let design_em = m.design_em_height.max(1) as f64;
            let scale = em / design_em;
            let asc = (-m.ascent as f64).abs() * scale;
            let desc = (m.descent as f64).abs() * scale;
            let lh = (m.line_spacing().max(m.design_em_height as i32) as f64) * scale;
            (asc, desc, lh.max(em))
        } else {
            (em * 0.8, em * 0.2, em * 1.2)
        };

        if text.is_empty() {
            return FerroHostTextMetrics {
                width: 0.0,
                height: line_height as f32,
                ascent: ascent as f32,
                descent: descent as f32,
                line_height: line_height as f32,
                line_count: 1,
            };
        }

        let measure_line = |line: &str| -> f64 {
            if line.is_empty() {
                return 0.0;
            }
            if let Some(ref tf) = resolved {
                if let Some(shaper) = self.renderer.text_shaper() {
                    let _ = tf.text_shaper_typeface_with(&**shaper);
                    let utf16: Vec<u16> = line.encode_utf16().collect();
                    let memory = ferroui_platform_core::utilities::ReadOnlyMemory::new(utf16.into());
                    let options = TextShaperOptions::with_all(
                        tf.clone(),
                        em,
                        0,
                        None,
                        0.0,
                        0.0,
                        None,
                    );
                    let shaped = shaper.shape_text(&memory, &options);
                    return shaped
                        .glyph_infos()
                        .iter()
                        .map(|g| g.glyph_advance)
                        .sum::<f64>()
                        .max(0.0);
                }
                let design_em = tf.metrics().design_em_height.max(1) as f64;
                let scale = em / design_em;
                let cmap = tf.character_to_glyph_map();
                return line
                    .chars()
                    .map(|ch| {
                        let gid = cmap.try_get_glyph(ch as i32).unwrap_or(0);
                        let adv = tf
                            .try_get_horizontal_glyph_advance(gid)
                            .unwrap_or((design_em * 0.55) as u16) as f64;
                        adv * scale
                    })
                    .sum();
            }
            // Deterministic fallback when no system font is installed.
            line.chars()
                .map(|ch| if ch.is_whitespace() { em * 0.35 } else { em * 0.6 })
                .sum()
        };

        let wrap_limit = if max_width > 0.0 { Some(max_width as f64) } else { None };
        let mut max_line_w = 0.0f64;
        let mut line_count = 0u32;

        for raw_line in text.split('\n') {
            let raw_line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            if let Some(limit) = wrap_limit {
                if limit > 0.0 && !raw_line.is_empty() {
                    let full_w = measure_line(raw_line);
                    if full_w > limit {
                        // Word-boundary wrapping instead of naive division.
                        let mut cur = String::new();
                        let mut cur_w = 0.0f64;
                        for token in raw_line.split_inclusive(char::is_whitespace) {
                            let tok_w = measure_line(token);
                            if !cur.is_empty() && cur_w + tok_w > limit {
                                max_line_w = max_line_w.max(cur_w);
                                line_count = line_count.saturating_add(1);
                                cur.clear();
                                cur_w = 0.0;
                            }
                            if tok_w > limit && cur.is_empty() {
                                // Single overlong word: break by grapheme/char.
                                for ch in token.chars() {
                                    let mut tmp = [0u8; 4];
                                    let cw = measure_line(ch.encode_utf8(&mut tmp));
                                    if !cur.is_empty() && cur_w + cw > limit {
                                        max_line_w = max_line_w.max(cur_w);
                                        line_count = line_count.saturating_add(1);
                                        cur.clear();
                                        cur_w = 0.0;
                                    }
                                    cur.push(ch);
                                    cur_w += cw;
                                }
                            } else {
                                cur.push_str(token);
                                cur_w += tok_w;
                            }
                        }
                        if !cur.is_empty() {
                            max_line_w = max_line_w.max(cur_w);
                            line_count = line_count.saturating_add(1);
                        }
                        continue;
                    }
                }
            }
            let w = measure_line(raw_line);
            line_count = line_count.saturating_add(1);
            max_line_w = max_line_w.max(w);
        }
        line_count = line_count.max(1);

        FerroHostTextMetrics {
            width: max_line_w as f32,
            height: (line_count as f64 * line_height) as f32,
            ascent: ascent as f32,
            descent: descent as f32,
            line_height: line_height as f32,
            line_count,
        }
    }
}

impl HostGeometry {
    pub fn hit_test(&self, x: f32, y: f32, stroke_width: f32) -> bool {
        let pt = Point::new(x as f64, y as f64);
        if stroke_width > 0.0 {
            let pen = ImmutablePen::from_uint32(0xFFFF_FFFF, stroke_width as f64);
            self.geometry.stroke_contains(Some(&pen), pt)
        } else {
            self.geometry.fill_contains(pt)
        }
    }

    pub fn bounds(&self) -> FerroHostRectF {
        let b = self.geometry.bounds();
        FerroHostRectF {
            x: b.x as f32,
            y: b.y as f32,
            width: b.width as f32,
            height: b.height as f32,
        }
    }
}

pub fn map_font_weight(weight: u32) -> FontWeight {
    if weight == 0 {
        FontWeight::Normal
    } else {
        FontWeight(weight.clamp(1, 1000) as i32)
    }
}

pub fn map_font_style(slant: u32) -> FontStyle {
    match slant {
        1 => FontStyle::Italic,
        2 => FontStyle::Oblique,
        _ => FontStyle::Normal,
    }
}

/// Extracts a standalone single-face SFNT (`.ttf`/`.otf`) buffer from a TrueType/OpenType
/// collection (`.ttc`/`.otc` starting with `b"ttcf"`) at `face_index`.
/// Non-collection buffers are returned borrowed without copying when `face_index == 0`.
pub(crate) fn extract_ttc_face<'a>(
    bytes: &'a [u8],
    face_index: u32,
) -> Result<std::borrow::Cow<'a, [u8]>, FerroHostStatus> {
    if bytes.len() < 12 || &bytes[0..4] != b"ttcf" {
        if face_index != 0 {
            set_last_error(format!(
                "non-TTC font buffer requested face_index={face_index} (expected 0)"
            ));
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        return Ok(std::borrow::Cow::Borrowed(bytes));
    }

    let num_fonts = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    if face_index >= num_fonts {
        set_last_error(format!(
            "TTC face_index {face_index} out of bounds (num_fonts={num_fonts})"
        ));
        return Err(FERRO_HOST_ERR_INVALID_ARG);
    }

    let dir_off = 12usize
        .checked_add((face_index as usize).saturating_mul(4))
        .ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
    if dir_off.saturating_add(4) > bytes.len() {
        set_last_error("truncated TTC offset table");
        return Err(FERRO_HOST_ERR_INVALID_ARG);
    }
    let sfnt_off = u32::from_be_bytes([
        bytes[dir_off],
        bytes[dir_off + 1],
        bytes[dir_off + 2],
        bytes[dir_off + 3],
    ]) as usize;
    if sfnt_off.saturating_add(12) > bytes.len() {
        set_last_error("truncated SFNT offset table inside TTC");
        return Err(FERRO_HOST_ERR_INVALID_ARG);
    }

    let num_tables = u16::from_be_bytes([bytes[sfnt_off + 4], bytes[sfnt_off + 5]]) as usize;
    let records_len = num_tables
        .checked_mul(16)
        .ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
    let header_len = 12usize
        .checked_add(records_len)
        .ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
    if sfnt_off.saturating_add(header_len) > bytes.len() {
        set_last_error("truncated SFNT table directory inside TTC");
        return Err(FERRO_HOST_ERR_INVALID_ARG);
    }

    let mut total_size = (header_len + 3) & !3;
    let mut table_slices: Vec<([u8; 4], [u8; 4], usize, usize)> = Vec::with_capacity(num_tables);
    for i in 0..num_tables {
        let rec_off = sfnt_off + 12 + i * 16;
        let tag = [bytes[rec_off], bytes[rec_off + 1], bytes[rec_off + 2], bytes[rec_off + 3]];
        let checksum = [
            bytes[rec_off + 4],
            bytes[rec_off + 5],
            bytes[rec_off + 6],
            bytes[rec_off + 7],
        ];
        let t_off = u32::from_be_bytes([
            bytes[rec_off + 8],
            bytes[rec_off + 9],
            bytes[rec_off + 10],
            bytes[rec_off + 11],
        ]) as usize;
        let t_len = u32::from_be_bytes([
            bytes[rec_off + 12],
            bytes[rec_off + 13],
            bytes[rec_off + 14],
            bytes[rec_off + 15],
        ]) as usize;
        if t_off.checked_add(t_len).map_or(true, |end| end > bytes.len()) {
            set_last_error("truncated SFNT table payload inside TTC");
            return Err(FERRO_HOST_ERR_INVALID_ARG);
        }
        let padded = (t_len.checked_add(3).ok_or(FERRO_HOST_ERR_INVALID_ARG)?) & !3;
        total_size = total_size
            .checked_add(padded)
            .ok_or(FERRO_HOST_ERR_INVALID_ARG)?;
        table_slices.push((tag, checksum, t_off, t_len));
    }

    let mut out = vec![0u8; total_size];
    out[0..12].copy_from_slice(&bytes[sfnt_off..sfnt_off + 12]);
    let mut write_off = (header_len + 3) & !3;
    for (i, (tag, checksum, t_off, t_len)) in table_slices.into_iter().enumerate() {
        let rec_out = 12 + i * 16;
        out[rec_out..rec_out + 4].copy_from_slice(&tag);
        out[rec_out + 4..rec_out + 8].copy_from_slice(&checksum);
        out[rec_out + 8..rec_out + 12].copy_from_slice(&(write_off as u32).to_be_bytes());
        out[rec_out + 12..rec_out + 16].copy_from_slice(&(t_len as u32).to_be_bytes());
        out[write_off..write_off + t_len].copy_from_slice(&bytes[t_off..t_off + t_len]);
        write_off = (write_off + t_len + 3) & !3;
    }

    Ok(std::borrow::Cow::Owned(out))
}

const DRM_FORMAT_ARGB8888: u32 = 0x3432_5241; // 'AR24'
const DRM_FORMAT_ABGR8888: u32 = 0x3432_4241; // 'AB24'
const DRM_FORMAT_NV12: u32 = 0x3231_564E; // 'NV12'
const DRM_FORMAT_P010: u32 = 0x3031_3050; // 'P010'
const DRM_FORMAT_ABGR16161616F: u32 = 0x4834_4241; // 'AB4H'

fn default_drm_fourcc(pixel_format: u32) -> u32 {
    match pixel_format {
        FERRO_HOST_EXT_TEX_FORMAT_RGBA8 => DRM_FORMAT_ABGR8888,
        FERRO_HOST_EXT_TEX_FORMAT_BGRA8 => DRM_FORMAT_ARGB8888,
        FERRO_HOST_EXT_TEX_FORMAT_NV12 => DRM_FORMAT_NV12,
        FERRO_HOST_EXT_TEX_FORMAT_P010 => DRM_FORMAT_P010,
        FERRO_HOST_EXT_TEX_FORMAT_RGBA16F => DRM_FORMAT_ABGR16161616F,
        _ => 0,
    }
}

const fn desc_to_frame_rotation(flags: u32) -> FrameRotation {
    match (flags & FERRO_HOST_EXT_TEX_FLAG_ROTATION_MASK) >> 7 {
        1 => FrameRotation::Clockwise90,
        2 => FrameRotation::Clockwise180,
        3 => FrameRotation::Clockwise270,
        _ => FrameRotation::None,
    }
}

const fn desc_to_frame_color(color_space: u32) -> FrameColor {
    match color_space {
        FERRO_HOST_EXT_TEX_COLOR_SRGB => FrameColor::Srgb,
        FERRO_HOST_EXT_TEX_COLOR_BT709_LIMITED => FrameColor::Rec709Limited,
        FERRO_HOST_EXT_TEX_COLOR_BT709_FULL => FrameColor::Rec709Full,
        FERRO_HOST_EXT_TEX_COLOR_BT2020_PQ_LIMITED => FrameColor::Bt2020PqLimited,
        FERRO_HOST_EXT_TEX_COLOR_BT2020_PQ_FULL => FrameColor::Bt2020PqFull,
        // Preserve BT.601 explicitly as Unsupported rather than collapsing to Rec.709.
        _ => FrameColor::Unsupported,
    }
}

fn build_external_frame_lease(
    desc: &FerroHostExternalTextureDesc,
    feature: &dyn IExternalObjectsRenderInterfaceContextFeature,
    y_stride: u32,
    uv_stride: u32,
) -> Result<ferroui_graphics_contracts::frames::FrameLease, FerroHostStatus> {
    let format = match desc.pixel_format {
        FERRO_HOST_EXT_TEX_FORMAT_RGBA8 => FrameFormat::Rgba8,
        FERRO_HOST_EXT_TEX_FORMAT_BGRA8 => FrameFormat::Bgra8,
        FERRO_HOST_EXT_TEX_FORMAT_NV12 => FrameFormat::Nv12,
        FERRO_HOST_EXT_TEX_FORMAT_P010 => FrameFormat::P010,
        FERRO_HOST_EXT_TEX_FORMAT_RGBA16F => FrameFormat::Rgba8,
        other => {
            set_last_error(format!("unsupported external texture pixel_format: {other}"));
            return Err(FERRO_HOST_ERR_UNSUPPORTED);
        }
    };
    let is_planar = matches!(format, FrameFormat::Nv12 | FrameFormat::P010);
    let alpha = if is_planar {
        FrameAlpha::Opaque
    } else if (desc.flags & FERRO_HOST_EXT_TEX_FLAG_PREMULTIPLIED_ALPHA) != 0 {
        FrameAlpha::Premultiplied
    } else {
        FrameAlpha::Opaque
    };
    let color = desc_to_frame_color(desc.color_space);
    let rotation = desc_to_frame_rotation(desc.flags);
    let mirrored = (desc.flags & FERRO_HOST_EXT_TEX_FLAG_FLIP_X) != 0;
    let top_left_origin = (desc.flags & FERRO_HOST_EXT_TEX_FLAG_ORIGIN_BOTTOM_LEFT) == 0;
    let device = if let Some(uuid) = feature.device_uuid() {
        Some(DeviceIdentity::Uuid(uuid))
    } else {
        feature.device_luid().map(DeviceIdentity::Luid)
    };
    let (planes, retained_bytes) = if is_planar {
        let y_len = (y_stride as u64).saturating_mul(desc.height as u64);
        let uv_len = (uv_stride as u64).saturating_mul((desc.height / 2) as u64);
        let uv_offset = if desc.handle_kind == FERRO_HOST_EXT_TEX_HANDLE_DMABUF
            && desc.secondary_handle == INVALID_NATIVE_HANDLE
        {
            y_len
        } else {
            0
        };
        (
            vec![
                FramePlane {
                    offset: 0,
                    stride: y_stride as u64,
                    length: y_len,
                },
                FramePlane {
                    offset: uv_offset,
                    stride: uv_stride as u64,
                    length: uv_len,
                },
            ],
            y_len.saturating_add(uv_len),
        )
    } else {
        let len = (y_stride as u64).saturating_mul(desc.height as u64);
        (
            vec![FramePlane {
                offset: 0,
                stride: y_stride as u64,
                length: len,
            }],
            len,
        )
    };

    let seq = EXTERNAL_TEXTURE_FRAME_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let metadata = FrameMetadata {
        identity: FrameIdentity {
            source: desc.primary_handle.max(1),
            generation: feature.shared_context_generation().max(1),
            sequence: seq,
        },
        width: desc.width,
        height: desc.height,
        visible: FrameRegion {
            x: 0,
            y: 0,
            width: desc.width,
            height: desc.height,
        },
        format,
        color,
        alpha,
        rotation,
        mirrored,
        top_left_origin,
        timestamp: Duration::ZERO,
        device,
        device_generation: feature.shared_context_generation(),
        planes,
        retained_bytes,
    };

    let budget = FrameBudget::new(FrameBudgetLimits {
        frames: 8,
        bytes: retained_bytes.max(128 * 1024 * 1024),
        max_dimension: desc.width.max(desc.height).max(8192),
        gpu_reads: 16,
    });
    budget.lease(metadata, ()).map_err(|err| {
        set_last_error(format!("failed to lease external texture frame metadata: {err:?}"));
        match err {
            FrameError::UnsupportedFormat | FrameError::UnsupportedColor => {
                FERRO_HOST_ERR_UNSUPPORTED
            }
            FrameError::InvalidDimensions => FERRO_HOST_ERR_INVALID_ARG,
            _ => FERRO_HOST_ERR_BACKEND_ERROR,
        }
    })
}

fn external_fence_semaphore_type(fence_kind: u32) -> Option<&'static str> {
    match fence_kind {
        FERRO_HOST_EXT_TEX_FENCE_METAL_SHARED_EVENT => {
            Some(KnownPlatformGraphicsExternalSemaphoreHandleTypes::METAL_SHARED_EVENT)
        }
        FERRO_HOST_EXT_TEX_FENCE_SYNC_FD => {
            Some(KnownPlatformGraphicsExternalSemaphoreHandleTypes::ANDROID_SYNC_FD)
        }
        FERRO_HOST_EXT_TEX_FENCE_D3D12_FENCE_NT_HANDLE => {
            Some(KnownPlatformGraphicsExternalSemaphoreHandleTypes::DIRECT3D12_FENCE_NT_HANDLE)
        }
        FERRO_HOST_EXT_TEX_FENCE_DAWN_SHARED_FENCE => {
            Some(KnownPlatformGraphicsExternalSemaphoreHandleTypes::DAWN_SHARED_FENCE)
        }
        _ => None,
    }
}

#[cfg(test)]
mod ttc_tests {
    use super::extract_ttc_face;
    use crate::abi::FERRO_HOST_ERR_INVALID_ARG;

    fn build_synthetic_ttc() -> Vec<u8> {
        let mut buf = Vec::new();
        // TTC header: tag "ttcf", v1.0, numFonts = 2, offsets at 20 and 48
        buf.extend_from_slice(b"ttcf");
        buf.extend_from_slice(&1u16.to_be_bytes());
        buf.extend_from_slice(&0u16.to_be_bytes());
        buf.extend_from_slice(&2u32.to_be_bytes());
        buf.extend_from_slice(&20u32.to_be_bytes()); // face 0 header at 20
        buf.extend_from_slice(&48u32.to_be_bytes()); // face 1 header at 48
        // Face 0 (offset 20): sfntVersion=0x00010000, numTables=1, payload at 76 (len 4 = "AAAA")
        buf.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        buf.extend_from_slice(&1u16.to_be_bytes());
        buf.extend_from_slice(&16u16.to_be_bytes());
        buf.extend_from_slice(&0u16.to_be_bytes());
        buf.extend_from_slice(&0u16.to_be_bytes());
        buf.extend_from_slice(b"head");
        buf.extend_from_slice(&0x1122_3344u32.to_be_bytes());
        buf.extend_from_slice(&76u32.to_be_bytes());
        buf.extend_from_slice(&4u32.to_be_bytes());
        // Face 1 (offset 48): sfntVersion="OTTO", numTables=1, payload at 80 (len 5 = "BBBBB")
        buf.extend_from_slice(b"OTTO");
        buf.extend_from_slice(&1u16.to_be_bytes());
        buf.extend_from_slice(&16u16.to_be_bytes());
        buf.extend_from_slice(&0u16.to_be_bytes());
        buf.extend_from_slice(&0u16.to_be_bytes());
        buf.extend_from_slice(b"CFF ");
        buf.extend_from_slice(&0x5566_7788u32.to_be_bytes());
        buf.extend_from_slice(&80u32.to_be_bytes());
        buf.extend_from_slice(&5u32.to_be_bytes());
        // Table payloads at 76 and 80
        buf.extend_from_slice(b"AAAA");
        buf.extend_from_slice(b"BBBBB");
        buf
    }

    #[test]
    fn extracts_each_ttc_face_with_rewritten_offsets() {
        let ttc = build_synthetic_ttc();
        let f0 = extract_ttc_face(&ttc, 0).expect("face 0");
        assert_eq!(&f0[0..4], &0x0001_0000u32.to_be_bytes());
        assert_eq!(&f0[12..16], b"head");
        let off0 = u32::from_be_bytes([f0[20], f0[21], f0[22], f0[23]]) as usize;
        assert_eq!(&f0[off0..off0 + 4], b"AAAA");

        let f1 = extract_ttc_face(&ttc, 1).expect("face 1");
        assert_eq!(&f1[0..4], b"OTTO");
        assert_eq!(&f1[12..16], b"CFF ");
        let off1 = u32::from_be_bytes([f1[20], f1[21], f1[22], f1[23]]) as usize;
        assert_eq!(off1 % 4, 0);
        assert_eq!(&f1[off1..off1 + 5], b"BBBBB");

        assert_eq!(extract_ttc_face(&ttc, 2).unwrap_err(), FERRO_HOST_ERR_INVALID_ARG);
    }

    #[test]
    fn non_ttc_borrows_for_zero_and_rejects_nonzero() {
        let raw = b"\x00\x01\x00\x00hello world!!";
        let out = extract_ttc_face(raw, 0).expect("non-ttc face 0");
        assert_eq!(&out[..], &raw[..]);
        assert_eq!(extract_ttc_face(raw, 1).unwrap_err(), FERRO_HOST_ERR_INVALID_ARG);
    }
}

#[cfg(test)]
mod external_texture_tests {
    use super::*;

    fn valid_desc() -> FerroHostExternalTextureDesc {
        FerroHostExternalTextureDesc {
            struct_size: 96,
            handle_kind: FERRO_HOST_EXT_TEX_HANDLE_DMABUF,
            pixel_format: FERRO_HOST_EXT_TEX_FORMAT_BGRA8,
            color_space: FERRO_HOST_EXT_TEX_COLOR_SRGB,
            width: 1920,
            height: 1080,
            primary_handle: 42,
            secondary_handle: INVALID_NATIVE_HANDLE,
            primary_stride: 1920 * 4,
            secondary_stride: 0,
            drm_fourcc: DRM_FORMAT_ARGB8888,
            fence_kind: FERRO_HOST_EXT_TEX_FENCE_NONE,
            drm_modifier: 0,
            fence_handle: 0,
            acquire_key: 0,
            release_key: 0,
            hdr_max_luminance_nits: 0.0,
            flags: FERRO_HOST_EXT_TEX_FLAG_PREMULTIPLIED_ALPHA
                | FERRO_HOST_EXT_TEX_FLAG_IS_INITIALIZED,
        }
    }

    #[test]
    fn external_texture_desc_validation_rejects_invalid_fields() {
        assert!(HostRenderer::validate_external_texture_desc(&valid_desc()).is_ok());

        let mut bad = valid_desc();
        bad.struct_size = 64;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&bad).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );

        let mut bad = valid_desc();
        bad.handle_kind = FERRO_HOST_EXT_TEX_HANDLE_NONE;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&bad).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );

        let mut bad = valid_desc();
        bad.handle_kind = 8;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&bad).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );

        let mut bad = valid_desc();
        bad.pixel_format = FERRO_HOST_EXT_TEX_FORMAT_UNKNOWN;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&bad).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );

        let mut bad = valid_desc();
        bad.pixel_format = 6;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&bad).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );

        let mut bad = valid_desc();
        bad.color_space = 7;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&bad).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );

        let mut bad = valid_desc();
        bad.fence_kind = 6;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&bad).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );

        let mut bad = valid_desc();
        bad.width = 0;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&bad).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );

        let mut bad = valid_desc();
        bad.height = 0;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&bad).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );

        // DMA-BUF accepts valid POSIX fd == 0, uses u64::MAX as invalid/absent sentinel,
        // and rejects values above i32::MAX.
        let mut fd_zero = valid_desc();
        fd_zero.primary_handle = 0;
        fd_zero.secondary_handle = INVALID_NATIVE_HANDLE;
        fd_zero.fence_kind = FERRO_HOST_EXT_TEX_FENCE_SYNC_FD;
        fd_zero.fence_handle = 0;
        assert!(HostRenderer::validate_external_texture_desc(&fd_zero).is_ok());

        let mut bad_fd = fd_zero;
        bad_fd.primary_handle = INVALID_NATIVE_HANDLE;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&bad_fd).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );

        let mut bad_fd_high = fd_zero;
        bad_fd_high.primary_handle = (i32::MAX as u64) + 1;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&bad_fd_high).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );

        let mut bad_sync_fd = fd_zero;
        bad_sync_fd.fence_handle = INVALID_NATIVE_HANDLE;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&bad_sync_fd).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );

        // Non-DMA-BUF handles reject primary_handle == 0.
        let mut bad_dxgi = valid_desc();
        bad_dxgi.handle_kind = FERRO_HOST_EXT_TEX_HANDLE_DXGI_SHARED_HANDLE;
        bad_dxgi.primary_handle = 0;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&bad_dxgi).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );

        // IOSurface decodes packed plane indices `(low 32, high 32)` from secondary_handle (0..3).
        let mut ios = valid_desc();
        ios.handle_kind = FERRO_HOST_EXT_TEX_HANDLE_IOSURFACE;
        ios.pixel_format = FERRO_HOST_EXT_TEX_FORMAT_NV12;
        ios.primary_handle = 0xFFFF_CAFE_BABE_1234;
        ios.secondary_handle = (1u64 << 32) | 0u64;
        assert!(HostRenderer::validate_external_texture_desc(&ios).is_ok());
        assert_eq!(decode_iosurface_plane_indices(ios.secondary_handle), (0, 1));

        let mut ios_bad_plane = ios;
        ios_bad_plane.secondary_handle = (4u64 << 32) | 0u64;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&ios_bad_plane).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );

        // Planar SAME_DEVICE_VIEW requires non-zero secondary_handle (chroma view).
        let mut sdv_nv12 = valid_desc();
        sdv_nv12.handle_kind = FERRO_HOST_EXT_TEX_HANDLE_SAME_DEVICE_VIEW;
        sdv_nv12.pixel_format = FERRO_HOST_EXT_TEX_FORMAT_NV12;
        sdv_nv12.primary_handle = 0x1000_0001;
        sdv_nv12.secondary_handle = 0;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&sdv_nv12).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );
        sdv_nv12.secondary_handle = 0x1000_0002;
        assert!(HostRenderer::validate_external_texture_desc(&sdv_nv12).is_ok());

        // Planar NV12/P010 with DMA-BUF: single multi-plane fd (u64::MAX) & dual fd (including fd 0) accepted,
        // out-of-range fd and odd dimensions rejected.
        let mut nv12_single = valid_desc();
        nv12_single.pixel_format = FERRO_HOST_EXT_TEX_FORMAT_NV12;
        nv12_single.color_space = FERRO_HOST_EXT_TEX_COLOR_BT709_LIMITED;
        nv12_single.drm_fourcc = DRM_FORMAT_NV12;
        nv12_single.secondary_handle = INVALID_NATIVE_HANDLE;
        assert!(HostRenderer::validate_external_texture_desc(&nv12_single).is_ok());

        let mut nv12_dual_zero = nv12_single;
        nv12_dual_zero.secondary_handle = 0;
        assert!(HostRenderer::validate_external_texture_desc(&nv12_dual_zero).is_ok());

        let mut nv12_bad_sec = nv12_single;
        nv12_bad_sec.secondary_handle = (i32::MAX as u64) + 7;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&nv12_bad_sec).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );

        let mut nv12_odd = nv12_single;
        nv12_odd.width = 1919;
        assert_eq!(
            HostRenderer::validate_external_texture_desc(&nv12_odd).unwrap_err(),
            FERRO_HOST_ERR_INVALID_ARG
        );
    }

    #[cfg(feature = "vello-cpu")]
    #[test]
    fn external_texture_import_and_update_never_allocates_rgba_shadow() {
        let renderer = HostRenderer::create(FERRO_HOST_REN_VELLO_CPU, None).expect("vello-cpu");
        assert!(
            !renderer.supports_external_textures(),
            "software VelloCpu backend must not advertise live external texture support"
        );
        assert_eq!(
            renderer.capability_flags() & FERRO_HOST_CAP_EXTERNAL_TEXTURES,
            0,
            "software renderer capability_flags must clear FERRO_HOST_CAP_EXTERNAL_TEXTURES"
        );

        let owner_handle: FerroHostHandle = 0x0000_0001_0000_0001;
        let desc1 = FerroHostExternalTextureDesc {
            width: 8192,
            height: 4320,
            handle_kind: FERRO_HOST_EXT_TEX_HANDLE_IOSURFACE,
            pixel_format: FERRO_HOST_EXT_TEX_FORMAT_P010,
            color_space: FERRO_HOST_EXT_TEX_COLOR_BT601_LIMITED,
            primary_handle: 0xABCD_EF01_2345_6789,
            secondary_handle: (1u64 << 32) | 0u64,
            hdr_max_luminance_nits: 1200.0,
            flags: FERRO_HOST_EXT_TEX_FLAG_ROTATION_90
                | FERRO_HOST_EXT_TEX_FLAG_FLIP_X
                | FERRO_HOST_EXT_TEX_FLAG_ORIGIN_BOTTOM_LEFT,
            ..valid_desc()
        };
        let bmp = renderer
            .import_external_texture(owner_handle, &desc1)
            .expect("zero-copy external texture import");

        assert_eq!(bmp.pixel_size(), PixelSize::new(8192, 4320));
        {
            let data = bmp.data.borrow();
            assert!(data.rgba_shadow.is_none(), "external texture must never allocate rgba_shadow");
            assert!(data.bitmap.is_none());
            let ext = data.external_texture.as_ref().expect("external_texture metadata");
            assert_eq!(ext.owner_renderer, owner_handle);
            assert_eq!(ext.generation, 1);
            assert_eq!(ext.desc, desc1);
            assert_eq!(ext.primary_handle_u64(), 0xABCD_EF01_2345_6789);
            assert_eq!(ext.secondary_handle_u64(), (1u64 << 32) | 0u64);
            assert_eq!(ext.iosurface_plane_indices(), (0, 1));
            assert_eq!(ext.rotation(), FrameRotation::Clockwise90);
            assert!(ext.flip_x());
            assert!(!ext.flip_y());
            assert!(!ext.top_left_origin());
            assert_eq!(ext.frame_color(), FrameColor::Unsupported);
            assert_eq!(ext.wgsl_yuv_color_space(), WgslYuvColorSpace::Bt601);
            assert_eq!(ext.hdr_mastering().unwrap().max_cll_nits, 1200.0);
        }

        // Updating in place preserves zero rgba_shadow, bumps generation, and updates dimensions.
        let desc2 = FerroHostExternalTextureDesc {
            width: 3840,
            height: 2160,
            primary_handle: 99,
            ..valid_desc()
        };
        assert_eq!(
            renderer.update_external_texture_lease(owner_handle, &bmp, &desc2),
            FERRO_HOST_OK
        );
        assert_eq!(bmp.pixel_size(), PixelSize::new(3840, 2160));
        {
            let data = bmp.data.borrow();
            assert!(data.rgba_shadow.is_none(), "update_lease must never allocate rgba_shadow");
            let ext = data.external_texture.as_ref().expect("external_texture metadata");
            assert_eq!(ext.generation, 2);
            assert_eq!(ext.desc, desc2);
        }

        // Wrong owner renderer handle must be rejected.
        assert_eq!(
            renderer.update_external_texture_lease(owner_handle + 1, &bmp, &desc1),
            FERRO_HOST_ERR_INVALID_HANDLE
        );
        assert_eq!(
            HostRenderer::prepare_release_external_texture(owner_handle + 1, &bmp),
            FERRO_HOST_ERR_INVALID_HANDLE
        );

        // CPU RGBA update on external texture must be rejected with UNSUPPORTED.
        let rgba = [255u8; 16];
        assert_eq!(
            renderer.update_bitmap_rgba(&bmp, 0, 0, 2, 2, 8, &rgba),
            FERRO_HOST_ERR_UNSUPPORTED
        );

        // Matching owner release succeeds cleanly.
        assert_eq!(
            HostRenderer::prepare_release_external_texture(owner_handle, &bmp),
            FERRO_HOST_OK
        );
    }

    #[cfg(feature = "vello-cpu")]
    #[test]
    fn live_gpu_external_texture_uses_acquire_shared_bitmap_and_propagates_errors() {
        use ferroui_graphics_contracts::platform::{
            IExternalObjectsRenderInterfaceContextFeature, IPlatformGraphicsContext,
            IPlatformRenderInterfaceImportedImage, IPlatformRenderInterfaceImportedObject,
            IPlatformRenderInterfaceImportedSemaphore,
        };
        use ferroui_graphics_contracts::{IBitmapImpl, PixelFormat};
        use ferroui_platform_core::IOptionalFeatureProvider;
        use ferroui_rendering_contracts::platform::{
            IPlatformRenderInterface, IPlatformRenderInterfaceContext,
        };
        use std::any::Any;
        use std::sync::atomic::{AtomicBool, AtomicUsize};

        struct FakeGpuBmp(PixelSize);
        impl IBitmapImpl for FakeGpuBmp {
            fn dpi(&self) -> Vector { Vector::new(96.0, 96.0) }
            fn pixel_size(&self) -> PixelSize { self.0 }
            fn version(&self) -> i32 { 1 }
            fn save(
                &self,
                _: &mut dyn std::io::Write,
                _: &ferroui_graphics_contracts::BitmapEncoderOptions,
            ) -> std::io::Result<()> {
                unreachable!()
            }
            fn dispose(&self) {}
            fn as_any(&self) -> &dyn Any { self }
        }

        struct MockImported {
            fail: bool,
            acquired: Arc<AtomicUsize>,
            snapshot_called: Arc<AtomicBool>,
            captured_handle: u64,
        }
        impl IPlatformRenderInterfaceImportedObject for MockImported {
            fn dispose(&self) {}
        }
        impl IPlatformRenderInterfaceImportedImage for MockImported {
            fn acquire_shared_bitmap(
                &self,
                frame: ferroui_graphics_contracts::frames::FrameLease,
            ) -> Result<Arc<SharedBitmapImpl>, FrameError> {
                self.acquired.fetch_add(1, Ordering::SeqCst);
                if self.fail {
                    return Err(FrameError::DeviceMismatch);
                }
                assert_eq!(frame.metadata().rotation, FrameRotation::Clockwise90);
                assert!(frame.metadata().mirrored);
                assert_eq!(self.captured_handle, 0x0000_CAFE_BABE_1234);
                Ok(Arc::new(FakeGpuBmp(PixelSize::new(
                    frame.metadata().width as i32,
                    frame.metadata().height as i32,
                ))))
            }
            fn snapshot_with_keyed_mutex(&self, _: u32, _: u32) -> Arc<SharedBitmapImpl> {
                self.snapshot_called.store(true, Ordering::SeqCst);
                unreachable!()
            }
            fn snapshot_with_semaphores(
                &self,
                _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
                _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
            ) -> Arc<SharedBitmapImpl> {
                self.snapshot_called.store(true, Ordering::SeqCst);
                unreachable!()
            }
            fn snapshot_with_timeline_semaphores(
                &self,
                _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
                _: u64,
                _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
                _: u64,
            ) -> Arc<SharedBitmapImpl> {
                self.snapshot_called.store(true, Ordering::SeqCst);
                unreachable!()
            }
            fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
                self.snapshot_called.store(true, Ordering::SeqCst);
                unreachable!()
            }
        }

        struct MockFeature {
            fail_acquire: Arc<AtomicBool>,
            acquired: Arc<AtomicUsize>,
            snapshot_called: Arc<AtomicBool>,
            saw_plane_fds_none: Arc<AtomicBool>,
        }
        impl IExternalObjectsRenderInterfaceContextFeature for MockFeature {
            fn shared_context_generation(&self) -> u64 { 7 }
            fn supported_image_handle_types(&self) -> Vec<String> {
                vec![
                    KnownPlatformGraphicsExternalImageHandleTypes::IO_SURFACE_REF.to_string(),
                    KnownPlatformGraphicsExternalImageHandleTypes::SAME_DEVICE_WEBGPU_TEXTURE.to_string(),
                ]
            }
            fn supported_semaphore_types(&self) -> Vec<String> { vec![] }
            fn import_image(
                &self,
                handle: Rc<dyn IPlatformHandle>,
                props: PlatformGraphicsExternalImageProperties,
            ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
                if let Some(dma) = props.dma_buf_properties {
                    self.saw_plane_fds_none.store(dma.plane_fds.is_none(), Ordering::SeqCst);
                }
                Rc::new(MockImported {
                    fail: self.fail_acquire.load(Ordering::SeqCst),
                    acquired: self.acquired.clone(),
                    snapshot_called: self.snapshot_called.clone(),
                    captured_handle: handle.handle() as usize as u64,
                })
            }
            fn import_shared_image(
                &self,
                _: Arc<dyn ferroui_graphics_contracts::platform::ICompositionImportableSharedGpuContextImage>,
            ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> { unreachable!() }
            fn import_semaphore(
                &self,
                _: Rc<dyn IPlatformHandle>,
            ) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> { unreachable!() }
            fn get_synchronization_capabilities(
                &self,
                _: &str,
            ) -> CompositionGpuImportedImageSynchronizationCapabilities {
                CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
            }
            fn device_uuid(&self) -> Option<Vec<u8>> { None }
            fn device_luid(&self) -> Option<Vec<u8>> { Some(vec![1, 2, 3, 4, 5, 6, 7, 8]) }
        }

        struct MockCtx {
            inner: Rc<dyn IPlatformRenderInterfaceContext>,
            feature: Rc<dyn IExternalObjectsRenderInterfaceContextFeature>,
        }
        impl IOptionalFeatureProvider for MockCtx {
            fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
                if feature_type == TypeId::of::<dyn IExternalObjectsRenderInterfaceContextFeature>() {
                    Some(Rc::new(self.feature.clone()))
                } else {
                    self.inner.try_get_feature(feature_type)
                }
            }
        }
        impl IPlatformRenderInterfaceContext for MockCtx {
            fn create_render_target(
                &self,
                s: &[Arc<dyn ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface>],
            ) -> Rc<dyn ferroui_rendering_contracts::IRenderTarget> {
                self.inner.create_render_target(s)
            }
            fn create_offscreen_render_target(
                &self,
                size: PixelSize,
                dpi: Vector,
                clear: bool,
            ) -> Rc<dyn ferroui_rendering_contracts::IDrawingContextLayerImpl> {
                self.inner.create_offscreen_render_target(size, dpi, clear)
            }
            fn max_offscreen_render_target_pixel_size(&self) -> Option<PixelSize> {
                self.inner.max_offscreen_render_target_pixel_size()
            }
            fn is_lost(&self) -> bool { self.inner.is_lost() }
            fn public_features(&self) -> std::collections::HashMap<TypeId, Rc<dyn Any>> {
                self.inner.public_features()
            }
            fn dispose(&self) { self.inner.dispose() }
        }

        struct MockRi {
            inner: Rc<dyn IPlatformRenderInterface>,
            feature: Rc<dyn IExternalObjectsRenderInterfaceContextFeature>,
        }
        impl IPlatformRenderInterface for MockRi {
            fn create_backend_context(
                &self,
                g: Option<Rc<dyn IPlatformGraphicsContext>>,
            ) -> Rc<dyn IPlatformRenderInterfaceContext> {
                Rc::new(MockCtx {
                    inner: self.inner.create_backend_context(g),
                    feature: self.feature.clone(),
                })
            }
            fn create_ellipse_geometry(&self, r: ferroui_geometry::Rect) -> Arc<dyn IGeometryImpl> { self.inner.create_ellipse_geometry(r) }
            fn create_line_geometry(&self, p1: Point, p2: Point) -> Arc<dyn IGeometryImpl> { self.inner.create_line_geometry(p1, p2) }
            fn create_rectangle_geometry(&self, r: ferroui_geometry::Rect) -> Arc<dyn IGeometryImpl> { self.inner.create_rectangle_geometry(r) }
            fn create_stream_geometry_builder(&self, g: Option<&dyn IGeometryImpl>) -> Box<dyn ferroui_rendering_contracts::platform::IStreamGeometryBuilder> { self.inner.create_stream_geometry_builder(g) }
            fn create_geometry_group(&self, f: FillRule, c: &[Arc<dyn IGeometryImpl>]) -> Arc<dyn IGeometryImpl> { self.inner.create_geometry_group(f, c) }
            fn create_combined_geometry(&self, m: GeometryCombineMode, a: Arc<dyn IGeometryImpl>, b: Arc<dyn IGeometryImpl>) -> Arc<dyn IGeometryImpl> { self.inner.create_combined_geometry(m, a, b) }
            fn build_glyph_run_geometry(&self, g: &ferroui_rendering_contracts::media::GlyphRun) -> Arc<dyn IGeometryImpl> { self.inner.build_glyph_run_geometry(g) }
            fn create_glyph_run(&self, t: &Rc<GlyphTypeface>, e: f64, i: &[GlyphInfo], b: Point) -> Arc<dyn IGlyphRunImpl> { self.inner.create_glyph_run(t, e, i, b) }
            fn create_render_target_bitmap(&self, s: PixelSize, d: Vector) -> Arc<dyn ferroui_rendering_contracts::IRenderTargetBitmapImpl> { self.inner.create_render_target_bitmap(s, d) }
            fn create_writeable_bitmap(&self, s: PixelSize, d: Vector, f: PixelFormat, a: AlphaFormat) -> Arc<dyn ferroui_rendering_contracts::IWriteableBitmapImpl> { self.inner.create_writeable_bitmap(s, d, f, a) }
            fn load_bitmap_from_file(&self, p: &str) -> std::io::Result<Arc<SharedBitmapImpl>> { self.inner.load_bitmap_from_file(p) }
            fn load_bitmap(&self, r: &mut dyn std::io::Read) -> std::io::Result<Arc<SharedBitmapImpl>> { self.inner.load_bitmap(r) }
            fn load_writeable_bitmap_to_width(&self, r: &mut dyn std::io::Read, w: i32, m: ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode) -> std::io::Result<Arc<dyn ferroui_rendering_contracts::IWriteableBitmapImpl>> { self.inner.load_writeable_bitmap_to_width(r, w, m) }
            fn load_writeable_bitmap_to_height(&self, r: &mut dyn std::io::Read, h: i32, m: ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode) -> std::io::Result<Arc<dyn ferroui_rendering_contracts::IWriteableBitmapImpl>> { self.inner.load_writeable_bitmap_to_height(r, h, m) }
            fn load_writeable_bitmap_from_file(&self, p: &str) -> std::io::Result<Arc<dyn ferroui_rendering_contracts::IWriteableBitmapImpl>> { self.inner.load_writeable_bitmap_from_file(p) }
            fn load_writeable_bitmap(&self, r: &mut dyn std::io::Read) -> std::io::Result<Arc<dyn ferroui_rendering_contracts::IWriteableBitmapImpl>> { self.inner.load_writeable_bitmap(r) }
            fn load_bitmap_to_width(&self, r: &mut dyn std::io::Read, w: i32, m: ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode) -> std::io::Result<Arc<SharedBitmapImpl>> { self.inner.load_bitmap_to_width(r, w, m) }
            fn load_bitmap_to_height(&self, r: &mut dyn std::io::Read, h: i32, m: ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode) -> std::io::Result<Arc<SharedBitmapImpl>> { self.inner.load_bitmap_to_height(r, h, m) }
            fn resize_bitmap(&self, b: &dyn IBitmapImpl, s: PixelSize, m: ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode) -> Arc<SharedBitmapImpl> { self.inner.resize_bitmap(b, s, m) }
            fn load_bitmap_from_pixels(&self, f: PixelFormat, a: AlphaFormat, d: &[u8], s: PixelSize, dpi: Vector, st: i32) -> Arc<SharedBitmapImpl> { self.inner.load_bitmap_from_pixels(f, a, d, s, dpi, st) }
            fn supports_individual_round_rects(&self) -> bool { self.inner.supports_individual_round_rects() }
            fn default_alpha_format(&self) -> AlphaFormat { self.inner.default_alpha_format() }
            fn default_pixel_format(&self) -> PixelFormat { self.inner.default_pixel_format() }
            fn is_supported_bitmap_pixel_format(&self, f: PixelFormat) -> bool { self.inner.is_supported_bitmap_pixel_format(f) }
            fn supports_regions(&self) -> bool { self.inner.supports_regions() }
            fn create_region(&self) -> Rc<dyn ferroui_rendering_contracts::platform::IPlatformRenderInterfaceRegion> { self.inner.create_region() }
        }

        let base = HostRenderer::create(FERRO_HOST_REN_VELLO_CPU, None).expect("base");
        let fail_acquire = Arc::new(AtomicBool::new(false));
        let acquired = Arc::new(AtomicUsize::new(0));
        let snapshot_called = Arc::new(AtomicBool::new(false));
        let saw_plane_fds_none = Arc::new(AtomicBool::new(false));
        let feature: Rc<dyn IExternalObjectsRenderInterfaceContextFeature> = Rc::new(MockFeature {
            fail_acquire: fail_acquire.clone(),
            acquired: acquired.clone(),
            snapshot_called: snapshot_called.clone(),
            saw_plane_fds_none: saw_plane_fds_none.clone(),
        });
        let gpu_renderer = HostRenderer {
            renderer: Renderer::from_parts(
                RenderBackendKind::ProGpu,
                Rc::new(MockRi {
                    inner: base.renderer.render_interface().clone(),
                    feature,
                }),
                base.renderer.font_manager().clone(),
                base.renderer.text_shaper().cloned(),
                None,
            ),
            active_backend: FERRO_HOST_REN_PROGPU,
        };

        assert!(gpu_renderer.supports_external_textures());
        assert_ne!(gpu_renderer.capability_flags() & FERRO_HOST_CAP_EXTERNAL_TEXTURES, 0);

        // 1. Fenceless planar IOSurface succeeds zero-copy via acquire_shared_bitmap (zero snapshot calls, no i32 plane_fds truncation).
        let ios_desc = FerroHostExternalTextureDesc {
            handle_kind: FERRO_HOST_EXT_TEX_HANDLE_IOSURFACE,
            pixel_format: FERRO_HOST_EXT_TEX_FORMAT_NV12,
            color_space: FERRO_HOST_EXT_TEX_COLOR_BT709_LIMITED,
            width: 640,
            height: 360,
            primary_handle: 0x0000_CAFE_BABE_1234,
            secondary_handle: (1u64 << 32) | 0u64,
            fence_kind: FERRO_HOST_EXT_TEX_FENCE_NONE,
            flags: FERRO_HOST_EXT_TEX_FLAG_ROTATION_90 | FERRO_HOST_EXT_TEX_FLAG_FLIP_X,
            ..valid_desc()
        };
        let bmp = gpu_renderer
            .import_external_texture(1, &ios_desc)
            .expect("fenceless IOSurface zero-copy import");
        assert!(bmp.shared_bitmap().is_some());
        assert_eq!(acquired.load(Ordering::SeqCst), 1);
        assert!(!snapshot_called.load(Ordering::SeqCst));
        assert!(saw_plane_fds_none.load(Ordering::SeqCst));

        // 2. Unsupported handle kind on live GPU backend MUST return FERRO_HOST_ERR_UNSUPPORTED (never silent OK!).
        let unsupported = FerroHostExternalTextureDesc {
            handle_kind: FERRO_HOST_EXT_TEX_HANDLE_DMABUF,
            ..valid_desc()
        };
        assert_eq!(
            gpu_renderer.import_external_texture(1, &unsupported).err(),
            Some(FERRO_HOST_ERR_UNSUPPORTED)
        );

        // 3. Failed acquire_shared_bitmap MUST return a real error status (never silent OK with imported_bitmap: None!).
        fail_acquire.store(true, Ordering::SeqCst);
        assert_eq!(
            gpu_renderer.import_external_texture(1, &ios_desc).err(),
            Some(FERRO_HOST_ERR_BACKEND_ERROR)
        );
    }
}

#[allow(unused_imports)]
use RenderBackendKind as _;
