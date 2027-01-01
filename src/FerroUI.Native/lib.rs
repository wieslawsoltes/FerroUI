//! ferroui-native
//!
//! macOS native windowing backend: the Objective-C++ library in
//! `native/FerroUI.Native` (compiled and linked by `build.rs`), the raw
//! COM bindings generated from `frn.idl` and the platform implementation on
//! top of them: dispatcher, render timer, windows, popups, screens, cursors,
//! platform settings and the Metal and OpenGL platform graphics.
//!
//! An application selects the backend with
//! [`FerroNativePlatformExtensions::use_ferro_native`] on its application
//! builder; a host without one calls [`FerroNativePlatform::initialize`].
//!
//! The crate is empty on every other target, but for the parts of the notification service that
//! are not calls into the system, which build and are tested there too.

#[cfg(target_os = "macos")]
mod callback_base;
#[cfg(target_os = "macos")]
mod clipboard_data_format_helper;
#[cfg(target_os = "macos")]
mod clipboard_data_transfer;
#[cfg(target_os = "macos")]
mod clipboard_data_transfer_item;
#[cfg(target_os = "macos")]
mod clipboard_impl;
#[cfg(target_os = "macos")]
mod clipboard_read_session;
#[cfg(target_os = "macos")]
mod cursor;
#[cfg(feature = "dawn")]
pub mod dawn;
#[cfg(target_os = "macos")]
mod data_transfer_item_to_frn_clipboard_data_item_wrapper;
#[cfg(target_os = "macos")]
mod data_transfer_to_frn_clipboard_data_source_wrapper;
#[cfg(target_os = "macos")]
mod deferred_framebuffer;
#[cfg(target_os = "macos")]
mod dispatcher_impl;
#[cfg(target_os = "macos")]
mod double_click_helper;
#[cfg(target_os = "macos")]
mod embeddable_top_level_impl;
#[cfg(target_os = "macos")]
mod extensions;
#[cfg(target_os = "macos")]
mod ferro_native_application_platform;
#[cfg(target_os = "macos")]
mod ferro_native_drag_source;
#[cfg(target_os = "macos")]
mod ferro_native_gl_platform_graphics;
#[cfg(target_os = "macos")]
mod ferro_native_menu_exporter;
#[cfg(target_os = "macos")]
mod ferro_native_platform;
mod ferro_native_platform_extensions;
#[cfg(target_os = "macos")]
mod ferro_native_render_timer;
#[cfg(target_os = "macos")]
mod ferro_native_text_input_method;
#[cfg(target_os = "macos")]
mod frn_automation_peer;
#[cfg(target_os = "macos")]
mod frn_dispatcher;
#[cfg(target_os = "macos")]
mod frn_menu;
#[cfg(target_os = "macos")]
mod frn_menu_item;
#[cfg(target_os = "macos")]
mod frn_string;
#[cfg(target_os = "macos")]
mod gpu_handle_wrap_feature;
#[cfg(target_os = "macos")]
mod helpers;
#[cfg(target_os = "macos")]
mod icon_loader;
#[cfg(target_os = "macos")]
mod mac_os_accessibility_settings;
#[cfg(target_os = "macos")]
mod mac_os_activatable_lifetime;
#[cfg(all(target_os = "macos", feature = "passkeys"))]
mod mac_os_credentials;
#[cfg(all(target_os = "macos", feature = "image-fetcher"))]
mod mac_os_image_fetcher;

#[cfg(target_os = "macos")]
mod mac_os_mounted_volume_info_provider;
#[cfg(target_os = "macos")]
mod mac_os_native_menu_commands;
#[cfg(all(target_os = "macos", feature = "alerts"))]
mod mac_os_platform_dialog;
#[cfg(all(target_os = "macos", feature = "haptics"))]
mod mac_os_platform_feedback;
#[cfg(all(target_os = "macos", feature = "share"))]
mod mac_os_share;
#[cfg(all(target_os = "macos", feature = "system-pickers"))]
mod mac_os_platform_pickers;
// The context menu of a text view (#1797): the `text-menu` feature.
#[cfg(all(target_os = "macos", feature = "platform-menu"))]
mod mac_os_platform_menu;
#[cfg(all(target_os = "macos", feature = "text-menu"))]
mod mac_os_text_menu;
#[cfg(all(target_os = "macos", feature = "trackpad-scroll"))]
mod mac_os_scroll_phase;
#[cfg(target_os = "macos")]
mod menu_action_callback;
#[cfg(target_os = "macos")]
mod metal;
#[cfg(target_os = "macos")]
mod native_control_host_impl;
pub mod overlay_surface_provider;

#[cfg(target_os = "macos")]
mod native_platform_settings;
#[cfg(any(target_os = "macos", test))]
mod native_text_input_options;
#[cfg(target_os = "macos")]
mod platform_behavior_inhibition;
#[cfg(target_os = "macos")]
mod popup_impl;
#[cfg(target_os = "macos")]
mod predicate_callback;
#[cfg(target_os = "macos")]
mod screen_impl;
// The notification service: what is not a call into the system builds and is tested on every
// system, and is used on macOS.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod app_notification_manager;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod app_notification_conversation;
#[cfg(target_os = "macos")]
mod badge_notification_manager;
#[cfg(target_os = "macos")]
mod jump_list;
#[cfg(target_os = "macos")]
mod spell_checker;
#[cfg(target_os = "macos")]
mod storage_item;

#[cfg(target_os = "macos")]
mod storage_provider_api;

#[cfg(target_os = "macos")]
mod storage_provider_impl;

#[cfg(target_os = "macos")]
mod top_level_impl;
#[cfg(target_os = "macos")]
mod tray_icon_impl;
#[cfg(target_os = "macos")]
mod window_impl;
#[cfg(target_os = "macos")]
mod window_impl_base;

pub use ferro_native_platform_extensions::{
    FerroNativePlatformOptions, FerroNativeRenderingMode, MacOSPlatformOptions, OsxRenderingMode,
};
pub use overlay_surface_provider::{
    mac_overlay_frame_metrics, MacOverlayFrameMetrics, MacOverlayLayerKind, MacOverlaySurfaceProvider,
    MacOverlayTile,
};
#[cfg(feature = "dawn")]
pub use dawn::{
    prepare_macos_dawn_options, resolve_macos_dawn_backends, MacOSDawnAppleFeatures, MacOSDawnColorSpace,
    MacOSDawnFrameMode, MacOSDawnLayerConfig, MacOSDawnPlatformGraphics, MacOSDawnSupport, MacOSDawnSurface,
    MacOSDawnSurfaceFactory, MacOSDawnSurfaceHooks, MacOSLiveResizeCoordinator, MACOS_DAWN_DISABLED_TOGGLES,
};

/// The device of the first window, made while the application is still starting.
#[cfg(all(target_os = "macos", feature = "language-binding"))]
#[doc(hidden)]
pub use metal::ahead;

#[cfg(target_os = "macos")]
pub use self::{
    mac_os_accessibility_settings::register_accessibility_settings,
    app_notification_manager::MacOSAppNotificationManager,
    badge_notification_manager::MacOSBadgeNotificationManager,
    jump_list::{dock_menu_model, register_jump_list_dock_menu_hook, MacOSJumpList},
    clipboard_impl::ClipboardImpl,
    cursor::{CursorFactory, FerroNativeCursor},
    dispatcher_impl::DispatcherImpl,
    embeddable_top_level_impl::EmbeddableTopLevelImpl,
    ferro_native_application_platform::FerroNativeApplicationPlatform,
    ferro_native_drag_source::FerroNativeDragSource,
    ferro_native_gl_platform_graphics::{
        FerroNativeGlPlatformGraphics, GlContext, GlDisplay, GlPlatformSurface, GlPlatformSurfaceRenderTarget,
        GlPlatformSurfaceRenderingSession,
    },
    ferro_native_menu_exporter::{
        register_app_menu_quit_handler, register_default_app_menu_provider, FerroNativeMenuExporter,
    },
    ferro_native_platform::{FerroNativePlatform, MacOSPlatform},
    ferro_native_render_timer::FerroNativeRenderTimer,
    ferro_native_text_input_method::FerroNativeTextInputMethod,
    frn_string::{frn_string_array_to_vec, frn_string_bytes, frn_string_to_string, to_c_string, FrnString, FrnStringArray},
    icon_loader::IconLoader,
    mac_os_activatable_lifetime::MacOSActivatableLifetime,
    mac_os_native_menu_commands::MacOSNativeMenuCommands,
    metal::{MetalDevice, MetalDrawingSession, MetalPlatformGraphics, MetalPlatformSurface, MetalRenderTarget},
    native_platform_settings::NativePlatformSettings,
    platform_behavior_inhibition::PlatformBehaviorInhibition,
    popup_impl::PopupImpl,
    screen_impl::{NativeScreen, ScreenImpl},
    spell_checker::MacOSSpellChecker,
    top_level_impl::{
        register_extra_feature_provider, register_lost_focus_capture_hook, register_paint_wrapper, top_level_of,
        MacOSTopLevelHandle, TopLevelFramebufferSurface, TopLevelImpl,
    },
    tray_icon_impl::TrayIconImpl,
    window_impl::WindowImpl,
    window_impl_base::WindowBaseImpl,
};

#[cfg(target_os = "macos")]
#[doc(hidden)]
pub use callback_base::guard as guard_native_callback;

/// Raw COM bindings generated from `frn.idl` by `microcom-codegen`.
#[cfg(target_os = "macos")]
#[allow(non_camel_case_types, non_snake_case, clippy::all)]
pub mod interop {
    include!(concat!(env!("OUT_DIR"), "/frn_interop.rs"));
    // The crate carries the native library: its compilation depends on the sources of the library
    // (see `build.rs`).
    include!(concat!(env!("OUT_DIR"), "/native_sources.rs"));

    extern "C" {
        /// Entry point of the native library (`main.mm`). Returns a new
        /// factory with one reference owned by the caller.
        pub fn CreateFerroNative() -> *mut IFerroNativeFactory;
    }

    impl IFrnWindowBase {
        /// `GetFrameSize` with the value the caller starts the result with:
        /// the native side leaves the result as it is when the window has no
        /// frame yet (it is not shown), and the reference starts it at
        /// (-1, -1) to tell that apart (`WindowImplBase.FrameSize`). The
        /// generated [`get_frame_size`](Self::get_frame_size) starts it at
        /// zero, which reads as a frame of no size.
        pub fn get_frame_size_from(&self, initial: FrnSize) -> Result<FrnSize, ferroui_microcom::HResult> {
            let mut result = initial;
            // SAFETY: the slot of `GetFrameSize` of the table of this live
            // interface, with a place for the result that outlives the call.
            unsafe {
                ferroui_microcom::HResult::check(((*self.vtbl).GetFrameSize)(
                    self as *const Self as *mut ::core::ffi::c_void,
                    &mut result,
                ))?;
            }
            Ok(result)
        }
    }

    /// Creates the native factory, the root object of the backend.
    pub fn create_ferro_native() -> Option<ComPtr<IFerroNativeFactory>> {
        // SAFETY: the function returns null or an owned factory reference.
        unsafe { ComPtr::from_raw(CreateFerroNative()) }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod menu_tests;

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::interop::*;
    use ferroui_microcom::{ComPtr, HResult, IUnknown, Interface};
    use std::cell::Cell;
    use std::ffi::CStr;
    use std::mem::size_of;
    use std::rc::Rc;

    const PTR: usize = size_of::<usize>();

    /// Slots are laid out linearly: IUnknown (3) + every interface in the
    /// chain, in declaration order (also for `cpp-virtual-inherits`).
    #[test]
    fn vtable_sizes() {
        assert_eq!(size_of::<IFrnStringVtbl>(), (3 + 2) * PTR);
        assert_eq!(size_of::<IFrnTopLevelVtbl>(), (3 + 16) * PTR);
        assert_eq!(size_of::<IFrnWindowBaseVtbl>(), (3 + 16 + 17) * PTR);
        assert_eq!(size_of::<IFrnPopupVtbl>(), (3 + 16 + 17 + 1) * PTR);
        assert_eq!(size_of::<IFrnWindowVtbl>(), (3 + 16 + 17 + 14) * PTR);
        assert_eq!(size_of::<IFrnWindowEventsVtbl>(), (3 + 10 + 3 + 3) * PTR);
        // The content hints are an interface of their own (R12 of winui-rich-text.md): the
        // vtable of the text input method is upstream's.
        assert_eq!(size_of::<IFrnTextInputMethodVtbl>(), (3 + 5) * PTR);
        assert_eq!(size_of::<IFrnTextInputMethodOptionsVtbl>(), (3 + 1) * PTR);
        assert_eq!(size_of::<IFrnWindow>(), PTR);
    }

    #[test]
    fn struct_layouts_match_cpp() {
        assert_eq!(size_of::<FrnSize>(), 16);
        assert_eq!(size_of::<FrnRect>(), 32);
        assert_eq!(size_of::<FrnColor>(), 4);
        assert_eq!(size_of::<FrnScreen>(), 32 + 32 + 4 + 4 + 4 + 4);
        assert_eq!(size_of::<FrnFramebuffer>(), 8 + 4 + 4 + 4 + 4 + 16 + 4 + 4);
        assert_eq!(size_of::<FrnKey>(), 4);
        assert_eq!(FrnLandmarkType::LandmarkNone.0, -1);
        assert_eq!(FrnLandmarkType::LandmarkBanner.0, 0);
        // The values are the ones of `AccessibilityLandmark`, which the peer casts.
        assert_eq!(FrnLandmarkType::LandmarkCustom.0, ferroui_accessibility_contracts::AccessibilityLandmark::Custom as i32);
        assert_eq!(FrnKey::FrnKeyEnter, FrnKey::FrnKeyReturn);
        assert_eq!(format!("{:?}", FrnWindowState(99)), "FrnWindowState(99)");
    }

    struct Source {
        calls: Rc<Cell<u32>>,
    }
    impl IFrnClipboardDataSourceImpl for Source {
        fn get_item_count(&self) -> i32 {
            self.calls.set(self.calls.get() + 1);
            7
        }
        fn get_item(&self, index: i32) -> Result<Option<ComPtr<IFrnClipboardDataItem>>, HResult> {
            if index == 0 {
                Ok(None)
            } else {
                Err(HResult::INVALIDARG)
            }
        }
    }

    /// Rust implementation called back through its own COM vtable.
    #[test]
    fn rust_callback_roundtrip() {
        let calls = Rc::new(Cell::new(0));
        let source = IFrnClipboardDataSource::from_impl(Source { calls: calls.clone() });
        assert_eq!(source.get_item_count(), 7);
        assert_eq!(calls.get(), 1);
        assert_eq!(source.get_item(0), Ok(None));
        assert_eq!(source.get_item(3), Err(HResult::INVALIDARG));

        // QueryInterface: own IID (both spellings) and IUnknown, nothing else.
        assert!(source.cast::<IFrnClipboardDataSource>().is_ok());
        assert!(source.cast::<IUnknown>().is_ok());
        assert_eq!(source.cast::<IFrnClipboard>().unwrap_err(), HResult::NOINTERFACE);
        assert!(IFrnWindowEvents::matches_iid(&IFrnTopLevelEvents::IID));
        assert!(!IFrnTopLevelEvents::matches_iid(&IFrnWindowEvents::IID));
        assert_eq!(Rc::strong_count(&calls), 2);
        drop(source);
        assert_eq!(Rc::strong_count(&calls), 1, "implementation dropped with the last reference");
    }

    struct Peer;
    impl IFrnTextInputMethodClientImpl for Peer {
        fn set_preedit_text(&self, preedit_text: Option<&CStr>) {
            assert_eq!(preedit_text, Some(c"abc"));
        }
        fn select_in_surrounding_text(&self, start: i32, end: i32) {
            assert_eq!((start, end), (1, 2));
        }
    }

    #[test]
    fn rc_and_string_arguments() {
        let client = IFrnTextInputMethodClient::from_impl(Rc::new(Peer));
        client.set_preedit_text(Some(c"abc"));
        client.select_in_surrounding_text(1, 2);
    }

    /// Talks to the real native library without needing a window server
    /// connection: `GetMacOptions` only allocates a C++ object.
    #[test]
    fn native_factory_basic_calls() {
        let factory = create_ferro_native().expect("factory");
        let options = factory.get_mac_options().expect("mac options");
        options.set_disable_set_process_name(1).unwrap();
        // Native QueryInterface with the IID as materialized by com.h.
        assert!(factory.cast::<IFerroNativeFactory>().is_ok());
        assert!(factory.cast::<IUnknown>().is_ok());
        assert_eq!(factory.cast::<IFrnWindow>().unwrap_err(), HResult::NOINTERFACE);
        let helper = factory.create_memory_management_helper().unwrap().expect("helper");
        drop(helper);
    }
}
