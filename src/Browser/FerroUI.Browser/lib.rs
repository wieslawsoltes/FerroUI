//! The browser platform.
//!
//! An application runs on the main thread of a web page, inside the
//! WebAssembly module the host page creates. Content can be hosted either as
//! a single view ([`FerroView`] via [`BrowserAppBuilder::start_browser_app`])
//! or as a full multi-window desktop-style application
//! ([`BrowserAppBuilder::start_browser_app_with_classic_desktop_lifetime`])
//! where secondary [`Window`](ferroui_controls::Window) instances open as real
//! separate browser windows (`window.open`) enabled by default across ProGPU
//! WebGPU, Skia WebGL2/WebGL1/Software2D, Vello, and RenderWorker threads.
//!
//! The script side of the platform is the `ferroui.js` module built from
//! `webapp/`. [`interop`] is the only place that crosses the boundary: it
//! imports functions of that module and exports the callbacks the module
//! invokes.

pub mod interop;
#[cfg(feature = "printing")]
pub mod printing;
#[cfg(all(target_arch = "wasm32", feature = "live-inspector"))]
pub mod live_inspector;
pub mod rendering;
pub mod storage;

mod browser_accessibility;
mod browser_activatable_lifetime;
mod browser_app_builder;
mod browser_app_notification_manager;
mod browser_app_state;
mod browser_badge_notification_manager;
#[cfg(feature = "autofill")]
mod browser_autofill;
mod browser_bitmap_decoder;
mod browser_clipboard_data_transfer;
#[cfg(feature = "passkeys")]
mod browser_credential_impl;
mod browser_clipboard_data_transfer_item;
mod browser_data_format_helper;
mod browser_data_transfer_helper;
mod browser_drag_data_transfer;
mod browser_drag_data_transfer_item;
mod browser_element_bridge;
mod browser_image_fetcher;
mod browser_input_handler;
mod browser_input_pane;
mod browser_insets_manager;
mod browser_mouse_device;
mod browser_native_control_host;
pub mod browser_overlay_surface_provider;
mod browser_navigation_history;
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
mod browser_single_view_lifetime;
mod browser_system_navigation_manager;
mod browser_text_input_edit;
mod browser_text_input_method;
mod browser_text_input_options;
mod browser_text_input_projection;
mod browser_top_level_impl;
mod browser_window_impl;
mod clipboard_impl;
mod cursor;
mod ferro_view;
mod js_object_control_handle;
mod key_interop;
mod site_assets;
mod win_stubs;
mod windowing_platform;

pub use browser_accessibility::BrowserAccessibility;
pub use browser_activatable_lifetime::BrowserActivatableLifetime;
pub use browser_app_builder::{
    pre_setup_browser, register_progpu_renderer, BrowserAccessibilityMode, BrowserAppBuilder, BrowserPlatformOptions, BrowserRenderer,
    BrowserRenderingMode,
};
pub use browser_app_state::{BrowserAppState, BrowserWindowSnapshot, DEFAULT_WINDOWS_STORAGE_KEY};
pub use browser_app_notification_manager::BrowserAppNotificationManager;
pub use browser_badge_notification_manager::BrowserBadgeNotificationManager;
pub use browser_image_fetcher::BrowserImageFetcher;
pub use browser_bitmap_decoder::BrowserBitmapDecoder;
#[cfg(feature = "passkeys")]
pub use browser_credential_impl::BrowserCredentialImpl;
pub use browser_element_bridge::{
    BrowserElement, BrowserElementAction, BrowserElementBridge, BrowserElementCompletion, BrowserElementError,
    BrowserElementEvent, BrowserElementKind, BrowserElementOptions, BrowserElementRequestState,
};
pub use browser_input_handler::BrowserInputHandler;
pub use browser_input_pane::BrowserInputPane;
pub use browser_insets_manager::BrowserInsetsManager;
pub use browser_navigation_history::{
    BrowserNavigationEvent, BrowserNavigationHistory, BrowserNavigationKind, BrowserNavigationMode,
    BrowserNavigationOptions,
};
pub use browser_overlay_surface_provider::{
    browser_overlay_canvas_style, BrowserOverlayCanvasStyle, BrowserOverlayCanvasTile,
    BrowserOverlayGraphicsMode, BrowserOverlaySurfaceProvider, BROWSER_OVERLAY_BASE_Z_INDEX,
};
pub use browser_platform_lifetime_events::BrowserPlatformLifetimeEvents;
pub use browser_platform_settings::BrowserPlatformSettings;
pub use browser_runtime_platform::{BrowserRuntimePlatform, BrowserRuntimePlatformServices};
pub use browser_screens::{BrowserScreen, BrowserScreenKey, BrowserScreens};
pub use browser_single_threaded_dispatcher_impl::BrowserSingleThreadedDispatcherImpl;
pub use browser_single_view_lifetime::BrowserSingleViewLifetime;
pub use browser_system_navigation_manager::BrowserSystemNavigationManagerImpl;
pub use browser_text_input_method::BrowserTextInputMethod;
pub use browser_top_level_impl::BrowserTopLevelImpl;
pub use browser_window_impl::{BrowserWindowFallbackPolicy, BrowserWindowHostKind, BrowserWindowImpl};
pub use clipboard_impl::ClipboardImpl;
pub use cursor::{CssCursor, CssCursorFactory};
pub use ferro_view::FerroView;
pub use js_object_control_handle::{JsObjectControlHandle, JsObjectPlatformHandle};
pub use site_assets::register_site_asset;
pub use win_stubs::{BrowserIconLoader, BrowserWindowIcon, IconLoaderStub};
pub use windowing_platform::BrowserWindowingPlatform;
