//! The Dawn (WebGPU) platform contracts and shared platform graphics of FerroUI.
//!
//! What a platform exposes so that Skia Graphite Dawn (and any other Dawn-backed renderer) can
//! draw across Windows (D3D12 / D3D11 / Vulkan), macOS & iOS (Metal), Linux (Vulkan / OpenGLES /
//! OpenGL), Android (Vulkan / OpenGLES), and Browser/WASM (`emdawnwebgpu`):
//!
//! - Options and backend selection: [`DawnBackendType`], [`DawnPowerPreference`],
//!   [`DawnPresentMode`], [`DawnCompositeAlphaMode`], [`DawnOptions`],
//!   [`DawnPlatformSpecificOptions`].
//! - Device and graphics context: [`IDawnDevice`], [`IDawnPlatformGraphicsContext`],
//!   [`DawnContext`], [`IDawnDeviceFactory`], [`DawnPlatformGraphics`].
//! - Surfaces, render targets, and frames: [`IDawnPlatformSurface`],
//!   [`IDawnRenderTargetPlatformSurface`], [`IDawnSurfacePlatformSurfaceFactory`],
//!   [`DawnSurfaceConfiguration`], [`DawnSurfaceAcquireError`], [`DawnSurfaceRenderTarget`],
//!   [`IDawnRenderTarget`], [`IDawnRenderSession`].
//! - Textures and metadata: [`DawnTextureFormat`], [`DawnTextureUsage`], [`DawnTextureAspect`],
//!   [`DawnTextureInfo`], [`DawnOffscreenTexture`], [`DawnLimits`], [`DawnAdapterInfo`].
//! - External object interop (`wgpu::SharedTextureMemory` / `wgpu::SharedFence`):
//!   [`IDawnContextExternalObjectsFeature`], [`IDawnExternalTexture`],
//!   [`IDawnExternalAccessScope`], [`IDawnExternalFence`], [`DawnExternalHandleTypes`].
//! - Offscreen harness (feature `offscreen`): [`offscreen`].
//! - 3D scene execution readiness (feature `scene3d`): [`scene3d`].
//!
//! All Dawn handles cross this crate as opaque pointers / addresses so `ferroui-dawn` stays free
//! of unprefixed `wgpu*` C symbol dependencies and compiles cleanly on every target.

#![forbid(unsafe_code)]

mod dawn_context;
mod dawn_error;
mod dawn_offscreen_texture;
mod dawn_options;
mod dawn_platform_graphics;
mod dawn_surface_render_target;
mod dawn_texture_info;
mod i_dawn_context_external_objects_feature;
mod i_dawn_device;
mod i_dawn_platform_surface;
mod i_dawn_render_target;

#[cfg(feature = "offscreen")]
pub mod offscreen;

#[cfg(feature = "scene3d")]
pub mod scene3d;

#[cfg(test)]
mod tests;

pub use dawn_context::DawnContext;
pub use dawn_error::{DawnError, DawnStatus};
pub use dawn_offscreen_texture::DawnOffscreenTexture;
pub use dawn_options::{
    DawnBackendType, DawnCompositeAlphaMode, DawnOptions, DawnPlatformSpecificOptions,
    DawnPowerPreference, DawnPresentMode, ENV_DAWN_BACKEND, ENV_DAWN_POWER_PREFERENCE,
    ENV_DAWN_VALIDATION, ENV_DAWN_YIELDING, SKIA_PREFERRED_ADAPTER_TOGGLES_DEBUG,
    SKIA_PREFERRED_ADAPTER_TOGGLES_RELEASE, SKIA_PREFERRED_FEATURES,
    SKIA_PREFERRED_INSTANCE_TOGGLES,
};
pub use dawn_platform_graphics::{DawnPlatformGraphics, IDawnDeviceFactory};
pub use dawn_surface_render_target::DawnSurfaceRenderTarget;
pub use dawn_texture_info::{
    DawnAdapterInfo, DawnLimits, DawnTextureAspect, DawnTextureFormat, DawnTextureInfo,
    DawnTextureUsage,
};
pub use i_dawn_context_external_objects_feature::{
    DawnExternalHandleTypes, IDawnContextExternalObjectsFeature, IDawnExternalAccessScope,
    IDawnExternalFence, IDawnExternalTexture,
};
pub use i_dawn_device::{IDawnDevice, IDawnPlatformGraphicsContext};
pub use i_dawn_platform_surface::{
    try_get_dawn_platform_surface, try_get_dawn_render_target_surface, DawnSurfaceAcquireError,
    DawnSurfaceConfiguration, IDawnPlatformSurface, IDawnRenderTargetPlatformSurface,
    IDawnSurfacePlatformSurfaceFactory,
};
pub use i_dawn_render_target::{IDawnRenderSession, IDawnRenderTarget};
