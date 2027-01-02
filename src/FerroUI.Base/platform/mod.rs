//! Platform abstraction contracts and their managed default implementations.

pub use ferroui_graphics_contracts::platform::surfaces;

mod asset_loader;
mod path_geometry_context;
mod system_navigation_manager_impl;

pub use ferroui_geometry::{LtrbPixelRect, LtrbRect, SurfaceOrientation};
pub use ferroui_graphics_contracts::platform::{
    AlphaFormat, IExternalObjectsHandleWrapRenderInterfaceContextFeature,
    IExternalObjectsRenderInterfaceContextFeature, IExternalObjectsWrappedGpuHandle, ILockedFramebuffer,
    INativePlatformHandleSurface, IPartialPresentationBuffer, IPartialPresentationFeature, IPlatformGraphics,
    IPlatformGraphicsContext, IPlatformGraphicsReadyStateFeature, IPlatformRenderInterfaceImportedImage,
    IPlatformRenderInterfaceImportedObject, IPlatformRenderInterfaceImportedSemaphore, ISurfaceOrientation,
    KnownPlatformGraphicsExternalImageHandleTypes, KnownPlatformGraphicsExternalSemaphoreHandleTypes,
    LeasedPlatformHandle, PixelFormat, PixelFormatEnum, PixelFormats, PlatformGraphicsContextLostError,
    PlatformGraphicsDeviceAdapterDescription, PlatformGraphicsDrmFormat,
    PlatformGraphicsExternalImageDmaBufProperties, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, PlatformGraphicsExternalImageVulkanProperties, RetainedFramebuffer,
};
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub use ferroui_graphics_contracts::platform::{refused_bitmap, refused_image, refused_semaphore};
pub use ferroui_platform_core::platform::{
    application_name, default_raw_display_handle, default_raw_window_handle, is_design_mode,
    register_application_name_provider, set_is_design_mode, FormFactorType,
    INativeControlHostDestroyableControlHandle, IOptionalFeatureProvider, IPlatformHandle,
    IPlatformThreadingInterface, IRuntimePlatform, IScopedResource, PlatformHandle, PlatformRawHandle,
    PlatformTimerHandle, RuntimePlatformInfo, ScopedResource, StandardRuntimePlatform,
};
#[cfg(not(target_family = "wasm"))]
pub use ferroui_platform_core::platform::{IManagedDispatcherInputProvider, ManagedDispatcherImpl};
#[cfg(all(unix, not(target_os = "emscripten")))]
pub use ferroui_platform_core::platform::native_library;
pub use raw_window_handle;

pub use ferroui_windowing_contracts::platform::{
    register_spell_checker, scaled_font_size, spell_checker, AccentColorShades, AutofillField, AutofillFieldId,
    AutofillSession, AutofillSessionId, ColorContrastPreference, ColorPickRequest, CredentialError, DatePickRequest,
    DefaultPlatformSettings, FontPickRequest, IAutofillImpl, ICredentialImpl, ICursorFactory, ICursorImpl,
    IMacOSTopLevelPlatformHandle, IPlatformAccessibilitySettings, IPlatformBehaviorInhibition, IPlatformIconLoader,
    IPlatformMenuIcon, IPlatformMenuImpl, IPlatformPickerImpl, IPlatformSettings, IShareImpl, ISpellChecker,
    ITextMagnifierImpl, ITextMenuImpl, IWindowIconImpl, ItemPickRequest, PasskeyAssertion, PasskeyCreationOptions,
    PasskeyRegistration, PasskeyRequestOptions, PickedFont, PlatformAccessibilityValues, PlatformColorValues,
    PlatformContrast, PlatformMenuEntry, PlatformMenuImage, PlatformMenuItem, PlatformMenuKind, PlatformMenuRequest,
    PlatformMenuToggleType, PlatformPickerItem, PlatformPickerKind, PlatformThemeVariant, ShareError, ShareRequest,
    ShareResult, ShareUIOptions, ShareUITheme, SpellCheckCompletion, SpellingError, SystemColors, TextMenuCommand,
    TextMenuCommands, TextMenuKind, TextMenuRequest, ThermalState, TimePickRequest,
};

pub use ferroui_rendering_contracts::platform::{
    set_backend_bitmap_decoder, set_platform_bitmap_decoder, BitmapDecoder, DecodedImage, DecodedImageFuture,
    IAsyncBitmapDecoder, IBitmapDecoder, PlatformBitmapDecoderFactory,
};

#[cfg(test)]
pub(crate) use ferroui_rendering_contracts::platform::set_test_backend_bitmap_decoder;
#[doc(hidden)]
#[cfg(feature = "language-binding")]
pub use ferroui_rendering_contracts::platform::{thread_number, PixelPlace};
#[doc(hidden)]
pub use ferroui_rendering_contracts::platform::{Held, HeldPixels, LentPixels};
pub use ferroui_rendering_contracts::platform::{
    IBitmapImpl, IReadableBitmapImpl, IRenderTargetBitmapImpl, IWriteableBitmapImpl, SharedBitmapImpl,
};
pub use ferroui_rendering_contracts::platform::{
    IDrawingContextImpl, IDrawingContextLayerImpl, IDrawingContextLayerWithRenderContextAffinityImpl, MovedPixels,
};
pub use ferroui_rendering_contracts::platform::IGlyphRunImpl;
pub use ferroui_rendering_contracts::platform::{
    render_interface_backend_name, render_interface_supports_dawn, render_interface_supports_open_gl,
    render_interface_supports_vulkan, IPlatformRenderInterface, IPlatformRenderInterfaceContext, MemoryTrimLevel,
};
pub use ferroui_rendering_contracts::platform::{IPlatformRenderInterfaceRegion, PlatformPixelRegion};
pub use ferroui_rendering_contracts::platform::{
    IRenderTarget, PlatformRenderTargetState, RenderTargetDrawingContextProperties, RenderTargetError,
    RenderTargetProperties, RenderTargetSceneInfo,
};
pub use system_navigation_manager_impl::{
    BackGestureEdge, BackGestureEventArgs, BackGestureHandler, BackGestureTransition, ISystemNavigationManagerImpl,
    PlatformBackGestureEvent, PlatformBackGestureHandler, PlatformBackRequestedEvent,
};

// --- geometry contracts ---

pub use ferroui_rendering_contracts::platform::IGeometryContext;
pub use ferroui_rendering_contracts::platform::IGeometryImpl;
pub use ferroui_rendering_contracts::platform::IHitTestGeometry;
pub use ferroui_rendering_contracts::platform::IStreamGeometryBuilder;
#[allow(deprecated)]
pub use ferroui_rendering_contracts::platform::IStreamGeometryContextImpl;
#[allow(deprecated)]
pub use ferroui_rendering_contracts::platform::IStreamGeometryImpl;
pub use ferroui_rendering_contracts::platform::ITransformedGeometryImpl;
pub use path_geometry_context::PathGeometryContext;
pub use ferroui_rendering_contracts::platform::render_interface;
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub use ferroui_rendering_contracts::platform::set_render_interface_of_threads;

// --- effects, materials and assets ---

#[cfg(feature = "language-binding")]
pub(crate) use ferroui_platform_core::platform::internal;
pub use asset_loader::{AssetLoader, ASSET_SCHEME};
pub use ferroui_platform_core::platform::{
    register_assets, register_manifest_resources, AssetAssembly, AssetStream, IAssetLoader, StandardAssetLoader,
    StandardRuntimePlatformServices,
};
pub use ferroui_rendering_contracts::platform::{EffectRasterRegion, LightingParameters, PixelOperation, PositionedLight};
pub use ferroui_rendering_contracts::platform::IDrawingContextImplWithEffects;
pub use ferroui_rendering_contracts::platform::{IDrawingContextImplWithFragments, IDrawingFragment};
pub use ferroui_rendering_contracts::platform::{IDrawingContextImplWithLayerEffects, MultiplyLayerFactors};
pub use ferroui_rendering_contracts::platform::IDrawingContextImplWithScene3D;
pub use ferroui_rendering_contracts::platform::IDrawingContextWithAcrylicLikeSupport;

// --- font and text contracts ---

pub use ferroui_rendering_contracts::platform::IFontFallbackMapper;
pub use ferroui_rendering_contracts::platform::IFontManagerImpl;
pub use ferroui_rendering_contracts::platform::ITextShaperImpl;

// --- notifications of the operating system (#1276) ---

pub mod notifications;

// --- the jump list of the application (#1276) ---

pub use ferroui_windowing_contracts::platform::jump_list;

// --- storage contracts ---

pub mod storage {
    pub use ferroui_windowing_contracts::storage::{
        file_io, FallbackStorageProvider, FilePickerFileType, FilePickerFileTypes, FilePickerOpenOptions,
        FilePickerSaveOptions, FolderPickerOpenOptions, ILauncher, IMountedVolumeInfoProvider, IStorageBookmarkFile,
        IStorageBookmarkFolder, IStorageBookmarkItem, IStorageFile, IStorageFolder, IStorageItem,
        IStorageItemWithFileSystemInfo, IStorageProvider, IStorageProviderFactory, ManagedSystemDialogsPreference,
        MountedVolumeInfo, NoopLauncher, NoopStorageProvider, OpenFilePickerResult, PickerOptions,
        SaveFilePickerResult, StorageItemProperties, StorageProviderFactory, StorageWriteCallback, WellKnownFolder,
        MANAGED_STORAGE_FALLBACK_KEY,
    };
}

// --- universal async web resources ---

pub mod web_resources;

pub use web_resources::{
    decode_data_uri, default_platform_cache_bytes, read_limited, read_limited_cancellable, DataUriResourceProvider,
    EmbeddedAssetResourceProvider, IWebResourceLoader, IWebResourceProvider, LocalFileResourceProvider,
    ResourceCacheMode, ResourceCredentials, ResourceDestination, ResourcePriority, StandardWebResourceLoader,
    WebResourceCacheStats, WebResourceError, WebResourceFuture, WebResourceLease, WebResourceLoader,
    WebResourcePayload, WebResourcePolicy, WebResourceRequest,
};
