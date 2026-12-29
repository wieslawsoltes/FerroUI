//! The services of the platform (the `Platform` directory of the
//! reference).

pub(crate) mod android_activatable_lifetime;
#[cfg(feature = "autofill")]
pub(crate) mod android_autofill;
#[cfg(feature = "passkeys")]
pub(crate) mod android_credentials;
pub(crate) mod android_app_notification_manager;
#[cfg(target_os = "android")]
pub(crate) mod android_jump_list;
pub(crate) mod android_data_format_helper;
#[cfg(target_os = "android")]
pub(crate) mod android_drag_drop;
pub(crate) mod android_drag_drop_state;
#[cfg(target_os = "android")]
pub(crate) mod android_drag_source;
pub(crate) mod android_image_fetcher;
pub(crate) mod android_insets_manager;
#[cfg(target_os = "android")]
pub(crate) mod android_launcher;
#[cfg(target_os = "android")]
pub(crate) mod android_native_control_host_impl;
pub mod overlay_surface_provider;
#[cfg(feature = "alerts")]
pub(crate) mod android_platform_dialog;
pub(crate) mod android_platform_feedback;
pub(crate) mod android_platform_menu;
#[cfg(feature = "system-pickers")]
pub(crate) mod android_platform_pickers;
pub(crate) mod android_text_magnifier;
pub(crate) mod android_text_menu;
pub(crate) mod android_platform_settings;
#[cfg(feature = "share")]
pub(crate) mod android_share;
pub(crate) mod android_screens;
pub(crate) mod android_system_navigation_manager;
#[cfg(target_os = "android")]
pub(crate) mod clip_data_item_to_data_transfer_item_wrapper;
#[cfg(target_os = "android")]
pub(crate) mod clip_data_to_data_transfer_wrapper;
#[cfg(target_os = "android")]
pub(crate) mod clip_description_to_data_transfer_wrapper;
#[cfg(target_os = "android")]
pub(crate) mod clipboard_impl;
pub(crate) mod input;
pub(crate) mod platform_support;
pub(crate) mod skia_platform;
pub(crate) mod specific;
pub(crate) mod storage;
pub(crate) mod vulkan;
#[cfg(feature = "dawn")]
pub mod dawn;

pub use android_activatable_lifetime::AndroidActivatableLifetime;
#[cfg(target_os = "android")]
pub use android_app_notification_manager::AndroidAppNotificationManager;
pub use android_image_fetcher::AndroidImageFetcher;
#[cfg(target_os = "android")]
pub use android_jump_list::AndroidJumpList;
pub use android_insets_manager::AndroidInsetsManager;
#[cfg(target_os = "android")]
pub use android_native_control_host_impl::AndroidNativeControlHostImpl;
pub use android_platform_menu::KeyboardShortcut;
pub use android_platform_settings::{AndroidOverscrollEffect, AndroidPlatformSettings, AndroidScrollingInfo};
pub use overlay_surface_provider::{
    select_android_overlay_backend, AndroidOverlayBackend, AndroidOverlayLayoutParams,
    AndroidOverlaySurfaceProvider, AndroidOverlaySurfaceTile, ANDROID_SURFACE_CONTROL_MIN_API,
};
pub use android_screens::{AndroidScreen, AndroidScreens};
pub use android_system_navigation_manager::AndroidSystemNavigationManagerImpl;
pub use input::android_keyboard_device::AndroidKeyboardDevice;
#[cfg(target_os = "android")]
pub use skia_platform::{
    clear_android_extra_feature_providers, register_android_extra_feature_provider,
    register_android_move_focus_next_hook, register_android_redraw_needed_async_hook, AndroidExtraFeatureProvider,
    AndroidMoveFocusNextHook, AndroidRedrawNeededAsyncHook, TopLevelImpl,
};
