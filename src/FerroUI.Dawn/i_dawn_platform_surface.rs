use crate::{
    DawnCompositeAlphaMode, DawnError, DawnPresentMode, DawnTextureFormat, DawnTextureInfo,
    DawnTextureUsage, IDawnPlatformGraphicsContext, IDawnRenderTarget,
};
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::PixelSize;
use std::any::TypeId;
use std::ffi::c_void;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

/// Configuration applied when creating or reconfiguring a Dawn platform surface (`wgpu::Surface`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DawnSurfaceConfiguration {
    /// Backing surface dimensions in device pixels.
    pub size: PixelSize,
    /// Texture format requested for acquired swapchain textures.
    pub format: DawnTextureFormat,
    /// Usage flags requested for acquired textures (at minimum [`DawnTextureUsage::GRAPHITE_DEFAULT`]).
    pub usage: DawnTextureUsage,
    /// Presentation synchronization mode.
    pub present_mode: DawnPresentMode,
    /// Compositor alpha blending mode.
    pub alpha_mode: DawnCompositeAlphaMode,
}

impl DawnSurfaceConfiguration {
    /// Creates a default Graphite-compatible configuration for `size` and `format`.
    pub const fn new(size: PixelSize, format: DawnTextureFormat) -> Self {
        Self {
            size,
            format,
            usage: DawnTextureUsage::GRAPHITE_DEFAULT,
            present_mode: DawnPresentMode::Fifo,
            alpha_mode: DawnCompositeAlphaMode::Auto,
        }
    }
}

/// Failure modes when acquiring the next presentable texture from an [`IDawnPlatformSurface`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DawnSurfaceAcquireError {
    /// Surface is temporarily not ready (e.g. minimized, zero-sized, or timeout); try next frame.
    NotReady,
    /// Surface configuration is stale (e.g. window resized); reconfigure and retry.
    Outdated,
    /// Surface was lost and must be recreated.
    Lost,
    /// Out of GPU memory while acquiring a swapchain texture.
    OutOfMemory,
    /// Owning Dawn device was lost.
    DeviceLost,
    /// Any other backend-specific failure.
    Other(DawnError),
}

impl fmt::Display for DawnSurfaceAcquireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotReady => f.write_str("Dawn surface is not ready"),
            Self::Outdated => f.write_str("Dawn surface configuration is outdated"),
            Self::Lost => f.write_str("Dawn surface was lost"),
            Self::OutOfMemory => f.write_str("Dawn surface acquisition ran out of memory"),
            Self::DeviceLost => f.write_str("Dawn device was lost"),
            Self::Other(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for DawnSurfaceAcquireError {}

/// A platform surface backed by a Dawn `wgpu::Surface` (or equivalent native swapchain).
///
/// A render surface announces this contract via
/// `try_get_surface_kind(TypeId::of::<dyn IDawnPlatformSurface>())` returning an
/// `Rc<dyn IDawnPlatformSurface>`; see [`try_get_dawn_platform_surface`].
pub trait IDawnPlatformSurface: IPlatformRenderSurface {
    /// Scaling factor from logical units to device pixels.
    fn scaling(&self) -> f64;

    /// Current surface size in device pixels.
    fn size(&self) -> PixelSize;

    /// Preferred swapchain texture format (typically `Bgra8Unorm` on desktop/Apple or
    /// `Rgba8Unorm` on Android/GLES).
    fn preferred_format(&self) -> DawnTextureFormat;

    /// Whether the surface's coordinate origin is flipped vertically (`false` for standard
    /// WebGPU/Dawn top-left origin).
    fn is_y_flipped(&self) -> bool {
        false
    }

    /// Opaque `WGPUSurface` handle (null before creation or for virtual/custom surfaces).
    fn surface_handle(&self) -> *mut c_void {
        std::ptr::null_mut()
    }

    /// Configures or reconfigures the surface for `context` with `config`.
    fn configure(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        config: &DawnSurfaceConfiguration,
    ) -> Result<(), DawnError>;

    /// Acquires the next presentable texture for the current frame.
    fn acquire_next_texture(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
    ) -> Result<DawnTextureInfo, DawnSurfaceAcquireError>;

    /// Presents the currently acquired surface texture.
    fn present(&self, context: &dyn IDawnPlatformGraphicsContext) -> Result<(), DawnError>;

    /// Releases the platform surface and its native Dawn handle.
    fn dispose(&self);
}

/// Views `surface` as an [`IDawnPlatformSurface`], when it exposes that contract.
pub fn try_get_dawn_platform_surface(
    surface: &dyn IPlatformRenderSurface,
) -> Option<Rc<dyn IDawnPlatformSurface>> {
    surface
        .try_get_surface_kind(TypeId::of::<dyn IDawnPlatformSurface>())?
        .downcast_ref::<Rc<dyn IDawnPlatformSurface>>()
        .cloned()
}

/// A platform render surface that supplies its own [`IDawnRenderTarget`] directly (for example,
/// offscreen harnesses, DRM/KMS DMA-BUF targets, or WinUI/DirectComposition custom swapchains).
///
/// Mirrors `IVulkanRenderTargetPlatformSurface`. Announced via
/// `try_get_surface_kind(TypeId::of::<dyn IDawnRenderTargetPlatformSurface>())`.
pub trait IDawnRenderTargetPlatformSurface: IPlatformRenderSurface {
    /// Creates the custom Dawn render target for `context`.
    fn create_render_target(
        &self,
        context: &Rc<dyn IDawnPlatformGraphicsContext>,
    ) -> Rc<dyn IDawnRenderTarget>;
}

/// Views `surface` as an [`IDawnRenderTargetPlatformSurface`], when it exposes that contract.
pub fn try_get_dawn_render_target_surface(
    surface: &dyn IPlatformRenderSurface,
) -> Option<Rc<dyn IDawnRenderTargetPlatformSurface>> {
    surface
        .try_get_surface_kind(TypeId::of::<dyn IDawnRenderTargetPlatformSurface>())?
        .downcast_ref::<Rc<dyn IDawnRenderTargetPlatformSurface>>()
        .cloned()
}

/// Factory registered by a windowing platform in [`DawnPlatformSpecificOptions`](crate::DawnPlatformSpecificOptions)
/// that adapts platform window handles into [`IDawnPlatformSurface`] instances.
///
/// Mirrors `IVulkanKhrSurfacePlatformSurfaceFactory`.
pub trait IDawnSurfacePlatformSurfaceFactory: Send + Sync {
    /// Whether this factory can create a Dawn surface for `surface` on `context`.
    fn can_render_to_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> bool;

    /// Wraps `surface` into an [`IDawnPlatformSurface`].
    fn create_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> Rc<dyn IDawnPlatformSurface>;
}
