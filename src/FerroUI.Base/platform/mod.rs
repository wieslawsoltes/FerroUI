//! Platform abstraction contracts and their managed default implementations.

pub mod surfaces;

mod alpha_format;
#[cfg(feature = "language-binding")]
mod held_pixels;
#[cfg(not(feature = "language-binding"))]
#[path = "not_held_pixels.rs"]
mod held_pixels;
mod i_bitmap_decoder;
mod i_bitmap_impl;
mod i_credential_impl;
mod i_drawing_context_impl;
mod i_external_objects_render_interface_context_feature;
mod i_glyph_run_impl;
mod i_locked_framebuffer;
mod i_optional_feature_provider;
mod i_platform_behavior_inhibition;
mod i_platform_gpu;
mod i_platform_render_interface;
mod i_platform_render_interface_region;
mod i_platform_threading_interface;
mod i_partial_presentation_feature;
mod i_render_target;
mod i_scoped_resource;
mod i_surface_orientation;
mod lent_pixels;
mod ltrb_rect;
mod managed_dispatcher_impl;
mod pixel_format;
mod platform_graphics_device_adapter_description;
mod platform_graphics_external_memory;
#[cfg(feature = "language-binding")]
mod refused;
mod retained_framebuffer;
mod i_share_impl;
mod surface_orientation;
mod system_navigation_manager_impl;

pub use alpha_format::AlphaFormat;
pub use i_credential_impl::{
    CredentialError, ICredentialImpl, PasskeyAssertion, PasskeyCreationOptions, PasskeyRegistration, PasskeyRequestOptions,
};
pub use i_bitmap_decoder::{
    set_backend_bitmap_decoder, set_platform_bitmap_decoder, BitmapDecoder, DecodedImage, DecodedImageFuture,
    IAsyncBitmapDecoder, IBitmapDecoder, PlatformBitmapDecoderFactory,
};
pub(crate) use i_bitmap_decoder::{current_async_bitmap_decoder, current_backend_bitmap_decoder, load_to_size};
#[cfg(test)]
pub(crate) use i_bitmap_decoder::set_test_backend_bitmap_decoder;
#[doc(hidden)]
#[cfg(feature = "language-binding")]
pub use held_pixels::{thread_number, PixelPlace};
#[doc(hidden)]
pub use held_pixels::{Held, HeldPixels};
pub use i_bitmap_impl::{
    IBitmapImpl, IReadableBitmapImpl, IRenderTargetBitmapImpl, IWriteableBitmapImpl,
    SharedBitmapImpl,
};
pub use i_drawing_context_impl::{
    IDrawingContextImpl, IDrawingContextLayerImpl,
    IDrawingContextLayerWithRenderContextAffinityImpl, MovedPixels,
};
pub use i_external_objects_render_interface_context_feature::{
    IExternalObjectsHandleWrapRenderInterfaceContextFeature,
    IExternalObjectsRenderInterfaceContextFeature, IExternalObjectsWrappedGpuHandle,
    IPlatformRenderInterfaceImportedImage, IPlatformRenderInterfaceImportedObject,
    IPlatformRenderInterfaceImportedSemaphore,
};
pub use i_glyph_run_impl::IGlyphRunImpl;
pub use i_locked_framebuffer::ILockedFramebuffer;
pub use lent_pixels::LentPixels;
pub use i_optional_feature_provider::IOptionalFeatureProvider;
pub use i_platform_behavior_inhibition::IPlatformBehaviorInhibition;
pub use i_platform_gpu::{
    IPlatformGraphics, IPlatformGraphicsContext, IPlatformGraphicsReadyStateFeature,
    PlatformGraphicsContextLostError,
};
pub use i_platform_render_interface::{
    render_interface_supports_dawn, render_interface_supports_open_gl, render_interface_supports_vulkan,
    IPlatformRenderInterface, IPlatformRenderInterfaceContext, MemoryTrimLevel,
};
pub use i_platform_render_interface_region::{IPlatformRenderInterfaceRegion, PlatformPixelRegion};
pub use i_platform_threading_interface::{IPlatformThreadingInterface, PlatformTimerHandle};
pub use i_partial_presentation_feature::{IPartialPresentationBuffer, IPartialPresentationFeature};
pub use i_render_target::{
    IRenderTarget, PlatformRenderTargetState, RenderTargetDrawingContextProperties,
    RenderTargetError, RenderTargetProperties, RenderTargetSceneInfo,
};
pub use i_scoped_resource::{IScopedResource, ScopedResource};
pub use i_surface_orientation::ISurfaceOrientation;
pub use ltrb_rect::{LtrbPixelRect, LtrbRect};
#[cfg(not(target_family = "wasm"))]
pub use managed_dispatcher_impl::{IManagedDispatcherInputProvider, ManagedDispatcherImpl};
pub use pixel_format::{PixelFormat, PixelFormatEnum, PixelFormats};
pub use platform_graphics_device_adapter_description::PlatformGraphicsDeviceAdapterDescription;
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub use refused::{refused_bitmap, refused_image, refused_semaphore};
pub use platform_graphics_external_memory::{
    KnownPlatformGraphicsExternalImageHandleTypes,
    KnownPlatformGraphicsExternalSemaphoreHandleTypes, PlatformGraphicsDrmFormat,
    PlatformGraphicsExternalImageDmaBufProperties, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, PlatformGraphicsExternalImageVulkanProperties,
};
pub use retained_framebuffer::RetainedFramebuffer;
pub use surface_orientation::SurfaceOrientation;
pub use i_share_impl::{IShareImpl, ShareError, ShareRequest, ShareResult, ShareUIOptions, ShareUITheme};
pub use system_navigation_manager_impl::{
    BackGestureEdge, BackGestureEventArgs, BackGestureHandler, BackGestureTransition, ISystemNavigationManagerImpl,
};

// --- geometry contracts ---

mod i_geometry_context;
mod i_geometry_impl;
mod i_stream_geometry_builder;
mod i_stream_geometry_context_impl;
mod i_stream_geometry_impl;
mod i_transformed_geometry_impl;
mod path_geometry_context;
mod render_interface_access;

pub use i_geometry_context::IGeometryContext;
pub use i_geometry_impl::IGeometryImpl;
pub use i_stream_geometry_builder::IStreamGeometryBuilder;
#[allow(deprecated)]
pub use i_stream_geometry_context_impl::IStreamGeometryContextImpl;
#[allow(deprecated)]
pub use i_stream_geometry_impl::IStreamGeometryImpl;
pub use i_transformed_geometry_impl::ITransformedGeometryImpl;
pub use path_geometry_context::PathGeometryContext;
pub use render_interface_access::render_interface;
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub use render_interface_access::set_render_interface_of_threads;

// --- input contracts ---

mod default_platform_settings;
mod i_cursor_factory;
mod i_cursor_impl;
mod i_mac_os_top_level_platform_handle;
mod i_platform_handle;
mod i_platform_icon_loader;
mod i_platform_native_surface_handle;
mod i_platform_settings;
mod i_spell_checker;
mod i_window_icon_impl;
mod leased_platform_handle;
mod platform_color_values;
mod platform_handle;

pub use default_platform_settings::DefaultPlatformSettings;
pub use i_cursor_factory::ICursorFactory;
pub use i_cursor_impl::ICursorImpl;
pub use i_mac_os_top_level_platform_handle::IMacOSTopLevelPlatformHandle;
pub use i_platform_handle::{
    default_raw_display_handle, default_raw_window_handle, INativeControlHostDestroyableControlHandle,
    IPlatformHandle, PlatformRawHandle,
};
pub use i_platform_icon_loader::IPlatformIconLoader;
pub use i_platform_native_surface_handle::INativePlatformHandleSurface;
pub use i_platform_settings::{
    scaled_font_size, IPlatformAccessibilitySettings, IPlatformSettings, PlatformAccessibilityValues, ThermalState,
};
pub use i_spell_checker::{
    register_spell_checker, spell_checker, ISpellChecker, SpellCheckCompletion, SpellingError,
};
pub use i_window_icon_impl::IWindowIconImpl;
pub use leased_platform_handle::LeasedPlatformHandle;
pub use platform_color_values::{
    AccentColorShades, ColorContrastPreference, PlatformColorValues, PlatformContrast, PlatformThemeVariant,
    SystemColors,
};
pub use platform_handle::PlatformHandle;
pub use raw_window_handle;

// --- effects, materials and assets ---

mod asset_loader;
mod i_asset_loader;
mod i_drawing_context_impl_with_effects;
mod gpu_effects;
mod i_drawing_context_impl_with_fragments;
mod i_drawing_context_impl_with_layer_effects;
mod i_drawing_context_impl_with_scene_3d;
mod i_drawing_context_with_acrylic_like_support;
mod i_runtime_platform;
pub(crate) mod internal;
mod standard_asset_loader;
mod standard_runtime_platform;
mod standard_runtime_platform_services;

pub use asset_loader::{AssetLoader, ASSET_SCHEME};
pub use i_asset_loader::{AssetAssembly, AssetStream, IAssetLoader};
pub use i_drawing_context_impl_with_effects::IDrawingContextImplWithEffects;
pub use gpu_effects::{EffectRasterRegion, LightingParameters, PixelOperation, PositionedLight};
pub use i_drawing_context_impl_with_fragments::{
    IDrawingContextImplWithFragments, IDrawingFragment,
};
pub use i_drawing_context_impl_with_layer_effects::{
    IDrawingContextImplWithLayerEffects, MultiplyLayerFactors,
};
pub use i_drawing_context_impl_with_scene_3d::IDrawingContextImplWithScene3D;
pub use i_drawing_context_with_acrylic_like_support::IDrawingContextWithAcrylicLikeSupport;
pub use i_runtime_platform::{FormFactorType, IRuntimePlatform, RuntimePlatformInfo};
pub use internal::{register_assets, register_manifest_resources};
pub use standard_asset_loader::StandardAssetLoader;
pub use standard_runtime_platform::StandardRuntimePlatform;
pub use standard_runtime_platform_services::StandardRuntimePlatformServices;

// --- pickers of the platform ---

mod i_platform_picker_impl;

pub use i_platform_picker_impl::{
    ColorPickRequest, DatePickRequest, FontPickRequest, IPlatformPickerImpl, ItemPickRequest, PickedFont,
    PlatformPickerItem, PlatformPickerKind, TimePickRequest,
};

// --- font and text contracts ---

mod i_autofill_impl;
mod i_font_fallback_mapper;
mod i_font_manager_impl;
mod i_platform_menu_impl;
mod i_text_menu_impl;
mod i_text_shaper_impl;

pub use i_autofill_impl::{AutofillField, AutofillFieldId, AutofillSession, AutofillSessionId, IAutofillImpl};
pub use i_font_fallback_mapper::IFontFallbackMapper;
pub use i_font_manager_impl::IFontManagerImpl;
pub use i_platform_menu_impl::{
    IPlatformMenuIcon, IPlatformMenuImpl, PlatformMenuEntry, PlatformMenuImage, PlatformMenuItem, PlatformMenuKind,
    PlatformMenuRequest, PlatformMenuToggleType,
};
pub use i_text_menu_impl::{ITextMagnifierImpl, ITextMenuImpl, TextMenuCommand, TextMenuCommands, TextMenuKind, TextMenuRequest};
pub use i_text_shaper_impl::ITextShaperImpl;

// --- libraries opened at run time ---

/// The loader of the backends of Unix systems (an addition of the port).
#[cfg(all(unix, not(target_os = "emscripten")))]
pub mod native_library;

// --- notifications of the operating system (#1276) ---

pub mod notifications;

// --- the jump list of the application (#1276) ---

pub mod jump_list;

// --- storage contracts ---

pub mod storage;

// --- universal async web resources ---

pub mod web_resources;

pub use web_resources::{
    decode_data_uri, default_platform_cache_bytes, read_limited, read_limited_cancellable,
    DataUriResourceProvider, EmbeddedAssetResourceProvider, IWebResourceLoader,
    IWebResourceProvider, LocalFileResourceProvider, ResourceCacheMode, ResourceCredentials,
    ResourceDestination, ResourcePriority, StandardWebResourceLoader, WebResourceCacheStats,
    WebResourceError, WebResourceFuture, WebResourceLease, WebResourceLoader, WebResourcePayload,
    WebResourcePolicy, WebResourceRequest,
};
