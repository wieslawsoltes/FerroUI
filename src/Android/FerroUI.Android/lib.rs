//! The standalone Android platform backend of FerroUI.
//!
//! An application is a shared library that the application class of the
//! Java layer of this crate loads (`java/org/ferroui/android`). There are
//! no windows: content is shown by a [`FerroView`] in an activity
//! ([`FerroActivity`]). The system drives everything: the dispatcher
//! is the main looper, rendering follows the choreographer on a render
//! thread, and the surface of the view is drawn through EGL, Vulkan, Dawn,
//! or into the buffer of its native window.
//!
//! [`interop`] is the only place that crosses to Java and to the NDK. The
//! parts that call the system exist on Android only; on another system the
//! crate is the logic of the backend, which its tests run there. The design
//! is in `docs/porting/android-platform.md`.

// On another system than Android the logic is compiled for its tests, and nothing of the crate
// calls it there.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

pub mod automation;
pub mod interop;
pub mod log;
pub mod platform;

mod android_platform;
mod android_runtime_platform;
mod cursor_factory;
mod android_access_role_helper;
mod explore_by_touch_helper;
mod ferro_access_helper;
mod i_activity_result_handler;
mod i_android_navigation_service;
mod i_ferro_activity;
mod i_init_editor_info;
mod platform_icon_loader;
mod spell_checker;
mod stubs;

#[cfg(target_os = "android")]
mod android_dispatcher_impl;
#[cfg(target_os = "android")]
mod android_egl;
#[cfg(target_os = "android")]
mod android_view_control_handle;
#[cfg(target_os = "android")]
mod back_pressed_callback;
#[cfg(target_os = "android")]
mod choreographer_timer;
#[cfg(target_os = "android")]
mod ferro_activity;
#[cfg(target_os = "android")]
mod ferro_android_application;
#[cfg(target_os = "android")]
mod ferro_main_activity;
#[cfg(target_os = "android")]
mod ferro_view;
#[cfg(target_os = "android")]
mod ferro_view_input;

pub use android_platform::{AndroidPlatformOptions, AndroidRenderingMode};
pub use cursor_factory::CursorFactory;
pub use ferro_access_helper::FerroAccessHelper;
pub use i_activity_result_handler::{
    ActivityResultHandler, IActivityResultHandler, Intent, RequestPermissionsResultHandler, PERMISSION_DENIED,
    PERMISSION_GRANTED, RESULT_CANCELED, RESULT_FIRST_USER, RESULT_OK,
};
pub use i_android_navigation_service::{
    AndroidBackEvent, AndroidBackGesturePhase, AndroidBackRequestedEventArgs, IActivityNavigationService,
};
pub use i_ferro_activity::IFerroActivity;
pub use platform::{AndroidOverscrollEffect, AndroidScrollingInfo, KeyboardShortcut};
#[cfg(feature = "dawn")]
pub use platform::dawn::{
    prepare_android_dawn_options, resolve_android_dawn_backends, AndroidDawnLifecycleState,
    AndroidDawnPlatformGraphics, AndroidDawnSupport, AndroidDawnSurface, AndroidDawnSurfaceFactory,
    AndroidDawnSurfaceHooks, AndroidNativeWindowGuard,
};
pub use platform_icon_loader::PlatformIconLoader;
pub use stubs::{PlatformIconLoaderStub, WindowingPlatformStub};

#[cfg(target_os = "android")]
pub use android_dispatcher_impl::AndroidDispatcherImpl;
#[cfg(target_os = "android")]
pub use android_platform::AndroidPlatform;
#[cfg(target_os = "android")]
pub use android_runtime_platform::{AndroidRuntimePlatform, AndroidRuntimePlatformServices};
#[cfg(target_os = "android")]
pub use android_view_control_handle::AndroidViewControlHandle;
#[cfg(target_os = "android")]
pub use choreographer_timer::ChoreographerTimer;
#[cfg(target_os = "android")]
pub use ferro_activity::{
    register_android_content_eq_hook, register_android_keyboard_shortcuts_hook, register_android_memory_trim_hook,
    AndroidContentEqHook, AndroidKeyboardShortcutsHook, AndroidMemoryTrimHook, FerroActivity,
};
#[cfg(target_os = "android")]
pub use ferro_android_application::FerroAndroidApplication;
#[cfg(target_os = "android")]
pub use ferro_main_activity::{register_android_main_view_factory, AndroidMainViewFactory, FerroMainActivity};
#[cfg(target_os = "android")]
pub use ferro_view::{register_android_view_host_factory, AndroidViewHostFactory, FerroView, IAndroidViewHost};
#[cfg(target_os = "android")]
pub use interop::natives::on_load_standalone;
#[cfg(target_os = "android")]
pub use platform::{
    clear_android_extra_feature_providers, register_android_extra_feature_provider,
    register_android_move_focus_next_hook, register_android_redraw_needed_async_hook, AndroidExtraFeatureProvider,
    AndroidMoveFocusNextHook, AndroidRedrawNeededAsyncHook,
};
#[cfg(target_os = "android")]
pub use interop::ndk::{HardwareBuffer, HardwareBufferDesc};
#[cfg(target_os = "android")]
pub use spell_checker::AndroidSpellChecker;

/// Makes a shared library the native side of a standalone Android application.
///
/// `$init` is a function (`fn()`) invoked when `FerroApplication.onCreate` runs,
/// typically initializing [`AndroidPlatform::new`]. Full FerroUI applications
/// should use `ferroui_platform_integration::android_application!`.
#[macro_export]
macro_rules! android_standalone_application {
    ($init:expr) => {
        /// Called by the Java virtual machine when the library is loaded.
        ///
        /// # Safety
        /// Called by the virtual machine only, with its own pointer.
        #[cfg(target_os = "android")]
        #[no_mangle]
        pub unsafe extern "system" fn JNI_OnLoad(
            vm: *mut ::std::ffi::c_void,
            _reserved: *mut ::std::ffi::c_void,
        ) -> i32 {
            // SAFETY: `vm` is the pointer the virtual machine passes to this function.
            unsafe { $crate::on_load_standalone(vm, $init) }
        }
    };
}
