//! Backend-neutral GPU graphics, surface, and shared-memory interop contracts.
//!
//! Compiles without `ferroui-controls`, providing the shared boundary between OS
//! windowing backends, GPU context factories, media importers, and 2D/3D renderers.

pub use ferroui_base::platform::surfaces::{self, IPlatformRenderSurface};
pub use ferroui_base::platform::{
    AlphaFormat, IExternalObjectsHandleWrapRenderInterfaceContextFeature,
    IExternalObjectsRenderInterfaceContextFeature, IExternalObjectsWrappedGpuHandle, ILockedFramebuffer,
    INativePlatformHandleSurface, IOptionalFeatureProvider, IPlatformGraphics, IPlatformGraphicsContext,
    IPlatformGraphicsReadyStateFeature, IPlatformHandle, IPlatformRenderInterfaceImportedImage,
    IPlatformRenderInterfaceImportedObject, IPlatformRenderInterfaceImportedSemaphore, IScopedResource,
    ISurfaceOrientation, KnownPlatformGraphicsExternalImageHandleTypes,
    KnownPlatformGraphicsExternalSemaphoreHandleTypes, PixelFormat, PixelFormats,
    PlatformGraphicsContextLostError, PlatformGraphicsDeviceAdapterDescription, PlatformGraphicsDrmFormat,
    PlatformGraphicsExternalImageDmaBufProperties, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, PlatformGraphicsExternalImageVulkanProperties, PlatformHandle,
    PlatformRawHandle, RetainedFramebuffer, ScopedResource, SurfaceOrientation,
};
pub use ferroui_base::rendering::composition::{
    ICompositionGpuInterop, ICompositionImportedGpuImage, ICompositionImportedGpuSemaphore,
};
pub use ferroui_geometry::{PixelPoint, PixelRect, PixelSize, Point, Rect, RenderTargetCorruptedError, RenderTargetNotReadyError, Size, Vector};
