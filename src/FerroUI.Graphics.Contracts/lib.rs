//! Backend-neutral GPU graphics, render surface, framebuffer, color, bitmap,
//! and shared-memory frame interop contracts.
//!
//! Zero `ferroui-base` / `ferroui-controls` dependencies. Forms the shared Layer 1
//! boundary between OS windowing backends, GPU API crates (`ferroui-opengl`,
//! `ferroui-metal`, `ferroui-vulkan`, `ferroui-dawn`), media importers (`ferroui-media`),
//! and 2D/3D renderers.

pub mod color;
pub mod frames;
mod markup_shims;
pub mod platform;

pub use color::{Color, Colors, HslColor, HsvColor, ScRgbColor};
pub use ferroui_geometry::{
    LtrbPixelRect, LtrbRect, PixelPoint, PixelRect, PixelSize, PixelVector, Point, Rect, RenderTargetCorruptedError,
    RenderTargetNotReadyError, Size, SurfaceOrientation, Vector,
};
pub use ferroui_platform_core as core;
pub use platform::imaging::{
    BitmapEncoderOptions, CompressionLevel, JpegBitmapEncoderOptions, PngBitmapEncoderOptions,
};
pub use platform::surfaces::{
    self, FramebufferLockProperties, FuncFramebufferRenderTarget, IBrowserWebGpuPlatformSurface,
    IFramebufferPlatformSurface, IFramebufferRenderTarget, IPlatformRenderSurface, IPlatformRenderSurfaceRenderTarget,
    PlatformTextRenderingParameters, SubpixelGeometry,
};
pub use platform::{
    AlphaFormat, CompositionGpuImportedImageSynchronizationCapabilities, CompositionTransparencyLevel, Held, HeldPixels,
    IBitmapImpl, ICompositionImportableSharedGpuContextImage, ICompositionImportableSharedGpuContextObject,
    ICompositionImportableSharedGpuContextSemaphore, IExternalObjectsHandleWrapRenderInterfaceContextFeature,
    IExternalObjectsRenderInterfaceContextFeature, IExternalObjectsWrappedGpuHandle, ILockedFramebuffer,
    INativePlatformHandleSurface, IOptionalFeatureProvider, IPartialPresentationBuffer, IPartialPresentationFeature,
    IPlatformGraphics, IPlatformGraphicsContext, IPlatformGraphicsReadyStateFeature, IPlatformHandle,
    IPlatformRenderInterfaceImportedImage, IPlatformRenderInterfaceImportedObject,
    IPlatformRenderInterfaceImportedSemaphore, IReadableBitmapImpl, IScopedResource, ISurfaceOrientation,
    ISwapchainImage, IWriteableBitmapImpl, KnownPlatformGraphicsExternalImageHandleTypes,
    KnownPlatformGraphicsExternalSemaphoreHandleTypes, LeasedPlatformHandle, LentPixels, PixelFormat, PixelFormatEnum,
    PixelFormats, PlatformGraphicsContextLostError, PlatformGraphicsDeviceAdapterDescription,
    PlatformGraphicsDrmFormat, PlatformGraphicsExternalImageDmaBufProperties, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, PlatformGraphicsExternalImageVulkanProperties, PlatformHandle,
    PlatformRawHandle, PlatformRenderTargetState, RenderTargetDrawingContextProperties, RenderTargetError,
    RenderTargetProperties, RenderTargetSceneInfo, RetainedFramebuffer, ScopedResource, SharedBitmapImpl,
    SwapchainBase, SwapchainImageFactory, SwapchainImagePresentStatus,
};
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub use platform::{refused_bitmap, refused_image, refused_semaphore, thread_number, PixelPlace};

impl ferroui_platform_core::OwnedDisposableValue for dyn IPlatformGraphicsContext {
    fn dispose_owned(&self) {
        self.dispose();
    }
}

mod styled_value_impls {
    use crate::color::{Color, HslColor, HsvColor};

    // SAFETY: a clone copies plain numbers and two are compared by their numbers.
    ferroui_system::styled_value!(unsafe stated_with_comparison Color);
    ferroui_system::styled_value!(unsafe shared_stated_with_comparison HslColor, HsvColor);
}
