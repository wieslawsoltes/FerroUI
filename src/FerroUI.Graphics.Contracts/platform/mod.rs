//! Platform graphics surfaces, framebuffers, GPU contexts, bitmap contracts,
//! external memory interop, and swapchain abstractions.

pub mod imaging;
pub mod surfaces;

mod alpha_format;
mod composition_transparency_level;
mod gpu_sync;
#[cfg(feature = "language-binding")]
mod held_pixels;
#[cfg(not(feature = "language-binding"))]
#[path = "not_held_pixels.rs"]
mod held_pixels;
mod i_bitmap_impl;
mod i_external_objects_render_interface_context_feature;
mod i_locked_framebuffer;
mod i_partial_presentation_feature;
mod i_platform_gpu;
mod i_platform_native_surface_handle;
mod i_surface_orientation;
mod leased_platform_handle;
mod lent_pixels;
mod pixel_format;
mod platform_graphics_device_adapter_description;
mod platform_graphics_external_memory;
#[cfg(feature = "language-binding")]
mod refused;
mod render_target;
mod retained_framebuffer;
mod swapchain_base;

pub use alpha_format::AlphaFormat;
pub use composition_transparency_level::CompositionTransparencyLevel;
pub use ferroui_geometry::SurfaceOrientation;
pub use ferroui_platform_core::platform::{
    IOptionalFeatureProvider, IPlatformHandle, IScopedResource, PlatformHandle, PlatformRawHandle, ScopedResource,
};
pub use gpu_sync::{
    CompositionGpuImportedImageSynchronizationCapabilities, ICompositionImportableSharedGpuContextImage,
    ICompositionImportableSharedGpuContextObject, ICompositionImportableSharedGpuContextSemaphore,
};
#[doc(hidden)]
#[cfg(feature = "language-binding")]
pub use held_pixels::{thread_number, PixelPlace};
#[doc(hidden)]
pub use held_pixels::{Held, HeldPixels};
pub use i_bitmap_impl::{IBitmapImpl, IReadableBitmapImpl, IWriteableBitmapImpl, SharedBitmapImpl};
pub use i_external_objects_render_interface_context_feature::{
    IExternalObjectsHandleWrapRenderInterfaceContextFeature, IExternalObjectsRenderInterfaceContextFeature,
    IExternalObjectsWrappedGpuHandle, IPlatformRenderInterfaceImportedImage, IPlatformRenderInterfaceImportedObject,
    IPlatformRenderInterfaceImportedSemaphore,
};
pub use i_locked_framebuffer::ILockedFramebuffer;
pub use i_partial_presentation_feature::{IPartialPresentationBuffer, IPartialPresentationFeature};
pub use i_platform_gpu::{
    IPlatformGraphics, IPlatformGraphicsContext, IPlatformGraphicsReadyStateFeature, PlatformGraphicsContextLostError,
};
pub use i_platform_native_surface_handle::INativePlatformHandleSurface;
pub use i_surface_orientation::ISurfaceOrientation;
pub use leased_platform_handle::LeasedPlatformHandle;
#[doc(hidden)]
pub use lent_pixels::LentPixels;
pub use pixel_format::{PixelFormat, PixelFormatEnum, PixelFormats};
pub use platform_graphics_device_adapter_description::PlatformGraphicsDeviceAdapterDescription;
pub use platform_graphics_external_memory::{
    KnownPlatformGraphicsExternalImageHandleTypes, KnownPlatformGraphicsExternalSemaphoreHandleTypes,
    PlatformGraphicsDrmFormat, PlatformGraphicsExternalImageDmaBufProperties, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, PlatformGraphicsExternalImageVulkanProperties,
};
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub use refused::{refused_bitmap, refused_image, refused_semaphore};
pub use render_target::{
    PlatformRenderTargetState, RenderTargetDrawingContextProperties, RenderTargetError, RenderTargetProperties,
    RenderTargetSceneInfo,
};
pub use retained_framebuffer::RetainedFramebuffer;
pub use swapchain_base::{ISwapchainImage, SwapchainBase, SwapchainImageFactory, SwapchainImagePresentStatus};
