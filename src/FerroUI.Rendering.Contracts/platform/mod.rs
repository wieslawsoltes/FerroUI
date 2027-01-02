//! Backend-neutral rendering, geometry, font-manager, text-shaper, and bitmap decoder contracts.

pub use ferroui_geometry::{LtrbPixelRect, LtrbRect, SurfaceOrientation};
pub use ferroui_graphics_contracts::platform::{
    surfaces, AlphaFormat, Held, HeldPixels, IBitmapImpl, IExternalObjectsHandleWrapRenderInterfaceContextFeature,
    IExternalObjectsRenderInterfaceContextFeature, IExternalObjectsWrappedGpuHandle, ILockedFramebuffer,
    INativePlatformHandleSurface, IPartialPresentationBuffer, IPartialPresentationFeature, IPlatformGraphics,
    IPlatformGraphicsContext, IPlatformGraphicsReadyStateFeature, IPlatformRenderInterfaceImportedImage,
    IPlatformRenderInterfaceImportedObject, IPlatformRenderInterfaceImportedSemaphore, IReadableBitmapImpl,
    ISurfaceOrientation, IWriteableBitmapImpl, KnownPlatformGraphicsExternalImageHandleTypes,
    KnownPlatformGraphicsExternalSemaphoreHandleTypes, LeasedPlatformHandle, LentPixels, PixelFormat, PixelFormatEnum,
    PixelFormats, PlatformGraphicsContextLostError, PlatformGraphicsDeviceAdapterDescription,
    PlatformGraphicsDrmFormat, PlatformGraphicsExternalImageDmaBufProperties, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, PlatformGraphicsExternalImageVulkanProperties, PlatformRenderTargetState,
    RenderTargetDrawingContextProperties, RenderTargetError, RenderTargetProperties, RenderTargetSceneInfo,
    RetainedFramebuffer, SharedBitmapImpl,
};
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub use ferroui_graphics_contracts::platform::{
    refused_bitmap, refused_image, refused_semaphore, thread_number, PixelPlace,
};
pub use ferroui_platform_core::platform::{
    register_assets, register_manifest_resources, AssetAssembly, AssetStream, IAssetLoader, IOptionalFeatureProvider,
    IPlatformHandle, IPlatformThreadingInterface, IRuntimePlatform, IScopedResource, PlatformHandle,
    PlatformTimerHandle, RuntimePlatformInfo, ScopedResource, StandardAssetLoader, StandardRuntimePlatform,
    StandardRuntimePlatformServices, ThermalState, ASSET_SCHEME, FONT_COLLECTION_SCHEME,
};

mod gpu_effects;
mod i_bitmap_decoder;
mod i_bitmap_impl;
mod i_drawing_context_impl;
mod i_drawing_context_impl_with_effects;
mod i_drawing_context_impl_with_fragments;
mod i_drawing_context_impl_with_layer_effects;
mod i_drawing_context_impl_with_scene_3d;
mod i_drawing_context_with_acrylic_like_support;
mod i_font_fallback_mapper;
mod i_font_manager_impl;
mod i_geometry_context;
mod i_geometry_impl;
mod i_glyph_run_impl;
mod i_platform_render_interface;
mod i_platform_render_interface_region;
mod i_render_target;
pub mod i_spatial_hit_test;
mod i_stream_geometry_builder;
mod i_stream_geometry_context_impl;
mod i_stream_geometry_impl;
mod i_text_shaper_impl;
mod i_transformed_geometry_impl;
#[doc(hidden)]
pub mod pixel_operations;
mod render_interface_access;

pub use crate::rendering::composition::effects::wgsl_effect_graph::IDrawingContextImplWithEffectGraph;
pub use gpu_effects::{EffectRasterRegion, LightingParameters, PixelOperation, PositionedLight};
pub use i_bitmap_decoder::{
    set_backend_bitmap_decoder, set_platform_bitmap_decoder, BitmapDecoder, DecodedImage, DecodedImageFuture,
    IAsyncBitmapDecoder, IBitmapDecoder, PlatformBitmapDecoderFactory,
};
#[doc(hidden)]
pub use i_bitmap_decoder::{current_async_bitmap_decoder, current_backend_bitmap_decoder, load_to_size};
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub use i_bitmap_decoder::set_test_backend_bitmap_decoder;
pub use i_bitmap_impl::IRenderTargetBitmapImpl;
pub use i_drawing_context_impl::{
    IDrawingContextImpl, IDrawingContextLayerImpl, IDrawingContextLayerWithRenderContextAffinityImpl, MovedPixels,
};
pub use i_drawing_context_impl_with_effects::IDrawingContextImplWithEffects;
pub use i_drawing_context_impl_with_fragments::{IDrawingContextImplWithFragments, IDrawingFragment};
pub use i_drawing_context_impl_with_layer_effects::{IDrawingContextImplWithLayerEffects, MultiplyLayerFactors};
pub use i_drawing_context_impl_with_scene_3d::IDrawingContextImplWithScene3D;
pub use i_drawing_context_with_acrylic_like_support::IDrawingContextWithAcrylicLikeSupport;
pub use i_font_fallback_mapper::IFontFallbackMapper;
pub use i_font_manager_impl::IFontManagerImpl;
pub use i_geometry_context::IGeometryContext;
pub use i_geometry_impl::{IGeometryImpl, IHitTestGeometry};
pub use i_glyph_run_impl::IGlyphRunImpl;
pub use i_platform_render_interface::{
    register_memory_trim_handler, render_interface_supports_dawn, render_interface_supports_open_gl,
    render_interface_supports_vulkan, request_memory_trim, IPlatformRenderInterface, IPlatformRenderInterfaceContext,
    MemoryTrimLevel,
};
pub use i_platform_render_interface_region::{IPlatformRenderInterfaceRegion, PlatformPixelRegion};
pub use i_render_target::IRenderTarget;
pub use i_spatial_hit_test::{
    matrix_to_spatial_affine, ISpatialHitTestTarget, SpatialEntityKind, SpatialEntityRecord,
    SpatialGroupInstanceRecord, SpatialHitMatch, SpatialIndexStats, SpatialMarqueeMode, SpatialMarqueeShape,
    SpatialSegmentKind, SpatialSegmentRecord, SPATIAL_CATEGORY_MASK, SPATIAL_INVALID_INDEX,
};
pub use i_stream_geometry_builder::IStreamGeometryBuilder;
#[allow(deprecated)]
pub use i_stream_geometry_context_impl::IStreamGeometryContextImpl;
#[allow(deprecated)]
pub use i_stream_geometry_impl::IStreamGeometryImpl;
pub use i_text_shaper_impl::ITextShaperImpl;
pub use i_transformed_geometry_impl::ITransformedGeometryImpl;
pub use render_interface_access::render_interface;
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub use render_interface_access::set_render_interface_of_threads;
