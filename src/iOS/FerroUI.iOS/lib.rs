//! ferroui-ios
//!
//! The platform of FerroUI for iOS: a `UIView` that hosts a top-level, the
//! application delegate with the single-view lifetime, the dispatcher on
//! the run loop of the main thread, the render timer on a display link,
//! Metal or OpenGL ES graphics over the layer of the view, touch, key and
//! scroll input, text input from the keyboard of the system, the settings
//! of the system, the safe area and the screens. `docs/porting/ios-platform.md` has the design, the file
//! table and the stages.
//!
//! The platform calls UIKit, Core Animation, Metal and EAGL through the `objc2`
//! family of crates; nothing of it is written in Objective-C. Everything
//! that touches UIKit exists on iOS only. What is logic and not a call into
//! the system (the options, the translation of touches, the safe area, the
//! geometry of a screen, the insets manager, the lifetimes' contracts)
//! builds on every system, and the dispatcher builds on every Apple system
//! (it needs Core Foundation and libdispatch only): that is what the tests
//! of the crate run on the development machine.

pub mod activatable_lifetime;
pub mod automation_peer_wrapper;
pub mod clipboard;
pub mod combined_span3;
#[cfg(feature = "dawn")]
pub mod dawn;
pub mod extensions;
pub mod ferro_app_delegate;
pub mod image_fetcher;
pub mod input_handler;
pub mod ios_back_gesture;
pub mod insets_manager;
#[cfg(feature = "passkeys")]
pub mod ios_credentials;
pub mod native_control_host_impl;
pub mod overlay_surface_provider;
#[cfg(feature = "alerts")]
pub mod ios_platform_dialog;
pub mod ios_platform_feedback;
pub mod ios_platform_menu;
#[cfg(feature = "system-pickers")]
pub mod ios_platform_picker;
pub mod ios_pointer_interaction;
pub mod ios_screens;
#[cfg(feature = "share")]
pub mod ios_share;
pub mod platform;
pub mod platform_settings;
pub mod storage;
pub mod stubs;
pub mod text_input_responder;
pub mod ui_kit_input_pane;
pub mod view_controller;
pub mod webauthn_json;

#[cfg(target_vendor = "apple")]
pub mod dispatcher_impl;
#[cfg(target_vendor = "apple")]
pub mod interop;

// The notification service: what is not a call into the system builds and is tested on every
// system, and is used on iOS.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
mod app_notification_manager;
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
mod app_notification_conversation;
#[cfg(target_os = "ios")]
mod badge_notification_manager;
#[cfg(target_os = "ios")]
mod jump_list;
#[cfg(target_os = "ios")]
pub mod display_link_timer;
// OpenGL ES, which Apple deprecated in iOS 12, as are its bindings.
#[cfg(target_os = "ios")]
#[allow(deprecated)]
pub mod eagl;
#[cfg(target_os = "ios")]
pub mod ferro_scene_delegate;
#[cfg(target_os = "ios")]
pub mod ferro_view;
#[cfg(all(target_os = "ios", feature = "autofill"))]
mod ios_autofill;
#[cfg(target_os = "ios")]
pub mod ios_launcher;
// The edit menu calls UIKit only.
#[cfg(target_os = "ios")]
mod ios_text_menu;
#[cfg(target_os = "ios")]
pub mod metal;
#[cfg(target_os = "ios")]
mod spell_checker;

pub use ferro_app_delegate::{AppDelegateEvents, IFerroAppDelegate};
pub use overlay_surface_provider::{
    ios_overlay_view_metrics, FerroOverlayUIViewSlot, IosOverlayLayerKind, IosOverlaySurfaceProvider,
    IosOverlayViewMetrics,
};
pub use platform::{IosPlatformOptions, IosRenderingMode};
#[cfg(feature = "dawn")]
pub use dawn::{
    prepare_ios_dawn_options, resolve_ios_dawn_backends, IosDawnLayerConfig, IosDawnLifecycleState,
    IosDawnPlatformGraphics, IosDawnSupport, IosDawnSurface, IosDawnSurfaceFactory, IosDawnSurfaceHooks,
};
pub use view_controller::{IFerroViewController, StatusBarStyle};

#[cfg(target_os = "ios")]
pub use app_notification_manager::IosAppNotificationManager;
#[cfg(target_os = "ios")]
pub use badge_notification_manager::IosBadgeNotificationManager;
#[cfg(target_os = "ios")]
pub use ferro_app_delegate::{run_application_standalone, FerroAppDelegate};
#[cfg(target_os = "ios")]
pub use ferro_scene_delegate::{init_standalone_window, register_scene_window_init_hook, SceneWindowInitHook};
#[cfg(target_os = "ios")]
pub use ferro_view::{
    register_ios_extra_feature_provider, top_level_of, FerroView, IosExtraFeatureProvider, TopLevelImpl,
};
#[cfg(target_os = "ios")]
pub use ios_platform_menu::{
    register_ios_context_menu_hook, register_ios_scope_shortcuts_provider, IosContextMenuHook,
    IosScopeShortcutsProvider,
};
#[cfg(target_os = "ios")]
pub use ios_pointer_interaction::{register_ios_pointer_target_provider, IosPointerTargetProvider};
#[cfg(target_os = "ios")]
pub use jump_list::IosJumpList;
#[cfg(target_os = "ios")]
pub use native_control_host_impl::UIViewControlHandle;
#[cfg(target_os = "ios")]
pub use platform::{register_memory_trim_hook, IosPlatform, Platform};
#[cfg(target_os = "ios")]
pub use spell_checker::IosSpellChecker;
#[cfg(target_os = "ios")]
pub use text_input_responder::{
    register_ios_move_focus_next_hook, register_ios_text_hit_test_hook, IosMoveFocusNextHook, IosTextHitTestHook,
};
#[cfg(target_os = "ios")]
pub use view_controller::DefaultFerroViewController;
