//! Platform render surfaces: what a top-level hands to the render backend
//! to draw into.

mod i_browser_webgpu_platform_surface;
mod i_direct_scanout_platform_surface;
mod i_framebuffer_platform_surface;
mod i_platform_render_surface;
mod platform_text_rendering_parameters;

pub use i_browser_webgpu_platform_surface::IBrowserWebGpuPlatformSurface;
pub use i_direct_scanout_platform_surface::{
    try_get_direct_scanout_surface, DirectScanoutBufferKind, DirectScanoutDamageRect, DirectScanoutPixelFormat,
    DirectScanoutPresentOutcome, DirectScanoutStats, IDirectScanoutBuffer, IDirectScanoutPlatformSurface,
    IDirectScanoutRenderTarget, DIRECT_SCANOUT_FOURCC_ABGR8888, DIRECT_SCANOUT_FOURCC_ARGB2101010,
    DIRECT_SCANOUT_FOURCC_ARGB8888, DIRECT_SCANOUT_FOURCC_XBGR8888, DIRECT_SCANOUT_FOURCC_XRGB2101010,
    DIRECT_SCANOUT_FOURCC_XRGB8888,
};
pub use i_framebuffer_platform_surface::{
    FramebufferLockProperties, FuncFramebufferRenderTarget, IFramebufferPlatformSurface, IFramebufferRenderTarget,
};
pub use i_platform_render_surface::{IPlatformRenderSurface, IPlatformRenderSurfaceRenderTarget};
pub use platform_text_rendering_parameters::{PlatformTextRenderingParameters, SubpixelGeometry};
