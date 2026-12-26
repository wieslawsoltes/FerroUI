//! The standalone browser windowing platform of FerroUI.
//!
//! Runs on the main thread of a web page inside WebAssembly, supporting both
//! embedded single-view hosting and multi-window hosting (`BrowserWindowImpl`),
//! `raw-window-handle` 0.6 (`WebCanvasWindowHandle` + `WebDisplayHandle`),
//! DOM input/IME/EditContext, `BrowserAccessibility` over `IAccessibilityNode`,
//! `BrowserElementBridge`, WebGL/Dawn WebGPU/Software2D/ProGPU surfaces, and
//! an explicit standalone constructor ([`BrowserPlatform::new`]) with zero
//! `ferroui-base`, `ferroui-controls`, or renderer dependencies.
//!
//! For full FerroUI `AppBuilder` / `FerroView` / `BrowserAutofill` /
//! `BrowserPrintProvider` / `LiveInspector` wiring, use `ferroui-platform-integration`.

pub mod interop;
pub mod rendering;
pub mod storage;

mod browser_accessibility;
mod browser_activatable_lifetime;
mod browser_app_notification_manager;
mod browser_app_state;
mod browser_badge_notification_manager;
mod browser_bitmap_decoder;
mod browser_clipboard_data_transfer;
mod browser_clipboard_data_transfer_item;
#[cfg(feature = "passkeys")]
mod browser_credential_impl;
mod browser_data_format_helper;
mod browser_data_transfer_helper;
mod browser_drag_data_transfer;
mod browser_drag_data_transfer_item;
mod browser_element_bridge;
mod browser_image_fetcher;
mod browser_input_handler;
mod browser_input_pane;
mod browser_insets_manager;
mod browser_native_control_host;
pub mod browser_overlay_surface_provider;
mod browser_navigation_history;
mod browser_options;
#[cfg(feature = "haptics")]
mod browser_platform_feedback;
mod browser_platform_lifetime_events;
#[cfg(feature = "system-pickers")]
mod browser_platform_picker;
mod browser_platform_settings;
mod browser_runtime_platform;
mod browser_screens;
#[cfg(feature = "share")]
mod browser_share;
mod browser_single_threaded_dispatcher_impl;
mod browser_system_navigation_manager;
mod browser_text_input_edit;
mod browser_text_input_method;
mod browser_text_input_options;
mod browser_text_input_projection;
mod browser_top_level_impl;
mod browser_window_impl;
mod clipboard_impl;
mod cursor;
mod js_object_control_handle;
mod key_interop;
mod site_assets;
mod win_stubs;
mod windowing_platform;

pub use browser_accessibility::{
    AccessibilityLayoutSubscriber, AccessibilityRootFactory, BrowserAccessibility,
};
pub use browser_activatable_lifetime::BrowserActivatableLifetime;
pub use browser_app_notification_manager::BrowserAppNotificationManager;
pub use browser_app_state::{BrowserAppState, BrowserWindowSnapshot, DEFAULT_WINDOWS_STORAGE_KEY};
pub use browser_badge_notification_manager::BrowserBadgeNotificationManager;
pub use browser_bitmap_decoder::BrowserBitmapDecoder;
#[cfg(feature = "passkeys")]
pub use browser_credential_impl::BrowserCredentialImpl;
pub use browser_element_bridge::{
    BrowserElement, BrowserElementAction, BrowserElementBridge, BrowserElementCompletion, BrowserElementError,
    BrowserElementEvent, BrowserElementKind, BrowserElementOptions, BrowserElementRequestState, IBrowserElementHost,
};
pub use browser_image_fetcher::BrowserImageFetcher;
pub use browser_input_handler::{
    register_browser_mouse_device_hint_factory, BrowserInputHandler, BrowserMouseDeviceHintFactory, IPointerCapture,
};
pub use browser_input_pane::BrowserInputPane;
pub use browser_insets_manager::BrowserInsetsManager;
pub use browser_navigation_history::{
    BrowserNavigationEvent, BrowserNavigationHistory, BrowserNavigationKind, BrowserNavigationMode,
    BrowserNavigationOptions,
};
pub use browser_options::{
    BrowserAccessibilityMode, BrowserPlatformOptions, BrowserRenderer, BrowserRenderingMode,
};
pub use browser_overlay_surface_provider::{
    browser_overlay_canvas_style, BrowserOverlayCanvasStyle, BrowserOverlayCanvasTile,
    BrowserOverlayGraphicsMode, BrowserOverlaySurfaceProvider, BROWSER_OVERLAY_BASE_Z_INDEX,
};
pub use browser_platform_lifetime_events::BrowserPlatformLifetimeEvents;
pub use browser_platform_settings::{
    register_accessibility_settings, BrowserPlatformSettings, UserAgentPlatform,
};
pub use browser_runtime_platform::{BrowserRuntimePlatform, BrowserRuntimePlatformServices};
pub use browser_screens::{BrowserScreen, BrowserScreenKey, BrowserScreens};
pub use browser_single_threaded_dispatcher_impl::BrowserSingleThreadedDispatcherImpl;
pub use browser_system_navigation_manager::BrowserSystemNavigationManagerImpl;
pub use browser_text_input_method::BrowserTextInputMethod;
pub use browser_top_level_impl::{
    register_browser_extra_feature_provider, register_browser_top_level_dispose_hook,
    register_conditional_mediation_listener, BrowserAccessibilityRootFactory, BrowserExtraFeatureProvider,
    BrowserTopLevelDisposeHook, BrowserTopLevelImpl, ConditionalMediationListener,
};
pub use browser_window_impl::{
    register_browser_window_hit_test_hook, register_browser_window_host_attached_hook, BrowserWindowFallbackPolicy,
    BrowserWindowHitTestHook, BrowserWindowHostAttachedHook, BrowserWindowHostKind, BrowserWindowImpl,
};
pub use clipboard_impl::ClipboardImpl;
pub use cursor::{CssCursor, CssCursorFactory};
pub use js_object_control_handle::{JsObjectControlHandle, JsObjectPlatformHandle};
pub use site_assets::register_site_asset;
pub use win_stubs::{BrowserIconLoader, BrowserWindowIcon, IconLoaderStub};
pub use windowing_platform::{BrowserPlatform, BrowserWindowingPlatform};

#[cfg(test)]
pub(crate) struct TestUiScope {
    _locator: std::rc::Rc<dyn ferroui_platform_core::IDisposable>,
    _lock: std::sync::MutexGuard<'static, ()>,
}

#[cfg(test)]
impl Drop for TestUiScope {
    fn drop(&mut self) {
        ferroui_platform_core::threading::Dispatcher::reset_for_unit_tests();
    }
}

#[cfg(test)]
pub(crate) fn test_ui_scope() -> TestUiScope {
    static UI_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let lock = UI_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    ferroui_platform_core::threading::Dispatcher::reset_before_unit_tests();
    let locator = ferroui_platform_core::FerroLocator::enter_scope();
    TestUiScope { _locator: locator, _lock: lock }
}
