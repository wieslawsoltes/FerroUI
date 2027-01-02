//! The host-driven mode (#1490, docs/c-abi.md, section 19): a host that already owns the loop of
//! its UI thread (a Flutter application, a native application, a game loop) sets the framework up
//! without running a loop ([`ferro_app_init_hosted`]), drives it from its own loop
//! ([`ferro_app_pump`], [`ferro_app_next_wake`], [`ferro_app_set_wake`],
//! [`ferro_app_wait_handle`]), and shows content in views placed in its own windows
//! ([`ferro_view_create`] and the functions after it).
//!
//! The dispatcher of the UI thread becomes a hosted one
//! ([`HostedDispatcherImpl`](ferroui_base::threading::HostedDispatcherImpl)) that wraps the loop
//! of the platform. Where the platform's events come through a loop of the system that the host
//! runs anyway (macOS, Windows, Android, Linux with [`FERRO_HOSTED_GLIB`]) a pump is optional;
//! where they come through a loop of the framework's own (Linux without it, a build without a
//! platform) the host pumps ([`ferro_app_loop_kind`]).

use crate::error::{guard, status, status_or_value, Error, Result};
use crate::{app, handles, thread};
use crate::{
    FerroHandle, FerroStatus, FerroWakeFn, FERRO_HOSTED_ACCESSIBILITY_ENABLED, FERRO_HOSTED_ALLOW_SOFTWARE_WEBGL,
    FERRO_HOSTED_GLIB, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_LOOP_PUMPED, FERRO_LOOP_SYSTEM,
    FERRO_NOT_SUPPORTED, FERRO_NULL_POINTER, FERRO_TYPE_MISMATCH, FERRO_WAKE_NONE,
};
use ferroui_base::threading::{HostWakeFn, HostedDispatcherImpl};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Arc;

ferroui_base::ferro_thread_local! {
    /// The hosted dispatcher of the UI thread, once the mode is set up.
    static HOSTED: RefCell<Option<Rc<HostedDispatcherImpl>>> = const { RefCell::new(None) };
    /// A pump is running (a pump inside a callback of a pump is refused).
    static PUMPING: Cell<bool> = const { Cell::new(false) };
    /// The views of `ferro_view_create` that are open, by the address of their root.
    static VIEWS: RefCell<HashMap<usize, views::HostView>> = RefCell::new(HashMap::new());
}

/// The hosted dispatcher, on the UI thread of a host-driven application.
fn hosted() -> Result<Rc<HostedDispatcherImpl>> {
    thread::check()?;
    HOSTED.with(|hosted| hosted.borrow().clone()).ok_or_else(|| {
        Error::new(FERRO_INVALID_STATE, "the application is not host-driven: call ferro_app_init_hosted first")
    })
}

/// Mask of all recognized `ferro_app_init_hosted` option flags.
const FERRO_HOSTED_FLAGS: i64 =
    FERRO_HOSTED_GLIB | FERRO_HOSTED_ACCESSIBILITY_ENABLED | FERRO_HOSTED_ALLOW_SOFTWARE_WEBGL;

/// Decodes browser platform option booleans `(accessibility_enabled, fail_if_major_performance_caveat)`
/// from `ferro_app_init_hosted` `flags` (#2371).
#[cfg_attr(not(any(test, all(feature = "browser", target_family = "wasm"))), allow(dead_code))]
pub(crate) const fn browser_options_from_flags(flags: i64) -> (bool, bool) {
    (
        flags & FERRO_HOSTED_ACCESSIBILITY_ENABLED != 0,
        flags & FERRO_HOSTED_ALLOW_SOFTWARE_WEBGL == 0,
    )
}

/// Sets the framework up on the calling thread for a host that owns its loop: makes it the UI
/// thread ([`ferro_init`](crate::ferro_init)), sets the platform of the operating system up as
/// [`ferro_app_run`](crate::ferro_app_run) does (with the Fluent theme), but runs no loop and
/// returns. The host then drives the thread from its loop ([`ferro_app_pump`]), creates content,
/// and shows it in views placed in its windows ([`ferro_view_create`]) or in windows of the
/// framework ([`ferro_show`](crate::ferro_show)).
///
/// The UI thread is the thread of the host's loop: the main thread on macOS, iOS and Android; the
/// thread of the windows on Windows and Linux. On macOS the platform does not install its
/// application delegate, its menu or its process name: those belong to the host.
///
/// `flags` is `0` or a bitwise OR of [`FERRO_HOSTED_GLIB`], [`FERRO_HOSTED_ACCESSIBILITY_ENABLED`]
/// and [`FERRO_HOSTED_ALLOW_SOFTWARE_WEBGL`]. Once per process, and not after `ferro_app_run`
/// ([`FERRO_INVALID_STATE`]). A build without a platform (without the feature `desktop`) runs
/// the managed loop of the framework: posted work, timers and frames work, views do not. UI
/// thread only.
#[no_mangle]
pub extern "C" fn ferro_app_init_hosted(flags: i64) -> FerroStatus {
    status(|| {
        if flags & !FERRO_HOSTED_FLAGS != 0 {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("unknown flags {flags:#x}")));
        }
        thread::init()?;
        app::begin_hosted()?;
        #[cfg(feature = "host-frames")]
        let _host_setup = crate::host_frames::begin_platform_setup();
        if let Err(error) = platform::set_up(flags) {
            app::abort_hosted();
            return Err(error);
        }
        #[cfg(feature = "host-frames")]
        drop(_host_setup);
        let hosted = HostedDispatcherImpl::install(None);
        HOSTED.with(|slot| *slot.borrow_mut() = Some(hosted));
        Ok(())
    })
}

/// Runs one step of the loop of the UI thread: the work that is ready (posted work, due timers,
/// layout and rendering, events of the platform). When the platform's events come through a loop
/// of the framework's own ([`FERRO_LOOP_PUMPED`]), waits at most `timeout_ms` milliseconds for
/// one when nothing is ready (`0`: no wait); under a loop of the system nothing is waited for.
/// Not from inside a callback of a pump ([`FERRO_INVALID_STATE`]). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_app_pump(timeout_ms: i64) -> FerroStatus {
    status(|| {
        let hosted = hosted()?;
        if PUMPING.with(|pumping| pumping.replace(true)) {
            return Err(Error::new(FERRO_INVALID_STATE, "a pump is running: ferro_app_pump is not reentrant"));
        }
        struct Done;
        impl Drop for Done {
            fn drop(&mut self) {
                PUMPING.with(|pumping| pumping.set(false));
            }
        }
        let _done = Done;
        hosted.pump(timeout_ms);
        Ok(())
    })
}

/// The milliseconds until the UI thread needs [`ferro_app_pump`]: `0` when work is ready, the time
/// until the next timer, or [`FERRO_WAKE_NONE`] when nothing is scheduled (the wake callback
/// tells when that changes). A negative status on a failure. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_app_next_wake() -> i64 {
    status_or_value(|| Ok(hosted()?.next_wake().unwrap_or(FERRO_WAKE_NONE)))
}

/// Sets the wake callback of the host: `wake(token)` is called on any thread, the UI thread
/// included, when the UI thread gets new work or a new timer while nothing was ready
/// ([`ferro_app_next_wake`] was not `0`). A host sets it before it pumps (work that arrived
/// earlier called no callback) and pumps until [`ferro_app_next_wake`] is not `0` before it
/// waits. It must not call the library; it schedules [`ferro_app_pump`] on the loop of the host
/// (posts a task to it, signals an event it waits on). `NULL` removes the callback. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_app_set_wake(wake: FerroWakeFn, token: i64) -> FerroStatus {
    status(|| {
        let hosted = hosted()?;
        let wake: Option<HostWakeFn> = wake.map(|wake| {
            let wake: HostWakeFn = Arc::new(move || {
                // SAFETY: the caller gave a function of the `FerroWakeFn` signature, which may be
                // called on any thread.
                unsafe { wake(token) };
            });
            wake
        });
        hosted.set_wake(wake);
        Ok(())
    })
}

/// A file descriptor that becomes readable when the platform has events, for a host that waits
/// with `poll` or registers descriptors with its loop (Linux without [`FERRO_HOSTED_GLIB`]: the
/// connection to the X server and the wake-up pipe); [`FERRO_NOT_SUPPORTED`] where there is none.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_app_wait_handle() -> i64 {
    status_or_value(|| {
        hosted()?
            .wait_handle()
            .ok_or_else(|| Error::new(FERRO_NOT_SUPPORTED, "the loop of this platform has no descriptor to wait on"))
    })
}

/// Who runs the loop of the platform: [`FERRO_LOOP_SYSTEM`] when the host's loop of the system
/// delivers its events (a pump is optional), [`FERRO_LOOP_PUMPED`] when they come only through
/// [`ferro_app_pump`]. A negative status on a failure. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_app_loop_kind() -> i64 {
    status_or_value(|| Ok(if hosted()?.is_pumped() { FERRO_LOOP_PUMPED } else { FERRO_LOOP_SYSTEM }))
}

/// Creates a view for content of the framework inside a window of the host, and returns its
/// handle with one reference counted: a root that holds one control (its property `Content`).
/// `kind` says what `parent` is:
///
/// - [`FERRO_VIEW_DETACHED`](crate::FERRO_VIEW_DETACHED), `parent` `NULL`: a view not placed yet;
///   the host places its native view ([`ferro_view_native_handle`]) itself, as a platform view of
///   Flutter on macOS does.
/// - [`FERRO_VIEW_NSVIEW`](crate::FERRO_VIEW_NSVIEW): an `NSView *` on macOS; the view is added
///   as its subview.
/// - [`FERRO_VIEW_HWND`](crate::FERRO_VIEW_HWND): an `HWND` on Windows; the view is a child
///   window of it.
/// - [`FERRO_VIEW_X11`](crate::FERRO_VIEW_X11): an X11 `Window` (an XID, cast to a pointer) on
///   Linux; the view is embedded in it (XEmbed).
/// - [`FERRO_VIEW_ANDROID`](crate::FERRO_VIEW_ANDROID): the native handle of a `FerroView` the
///   host created (its `getNativeHandle()`, cast to a pointer) on Android.
///
/// Input reaches the view from the system, as it does any native view; the host sizes it
/// ([`ferro_view_set_bounds`]). `0` on a failure: [`FERRO_NOT_SUPPORTED`] for a kind of another
/// platform or a build without one, [`FERRO_INVALID_STATE`] before [`ferro_app_init_hosted`]. UI
/// thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_create(parent: *mut c_void, kind: i64) -> FerroHandle {
    guard(0, || {
        create_view(parent, kind).unwrap_or_else(|error| {
            error.record();
            0
        })
    })
}

fn create_view(parent: *mut c_void, kind: i64) -> Result<FerroHandle> {
    hosted()?;
    if kind == crate::FERRO_VIEW_DETACHED {
        if !parent.is_null() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "a detached view has no parent: pass NULL"));
        }
    } else if parent.is_null() {
        return Err(Error::new(FERRO_NULL_POINTER, "the parent is NULL"));
    }
    let view = views::create(parent, kind)?;
    let object = view.object();
    let key = handles::address(&object);
    let handle = handles::insert(object)?;
    VIEWS.with(|open| open.borrow_mut().insert(key, view));
    Ok(handle)
}

/// Runs `body` with the open view of the handle `view`.
fn with_view<R>(view: FerroHandle, body: impl FnOnce(&views::HostView) -> Result<R>) -> Result<R> {
    thread::check()?;
    let object = handles::get(view)?;
    let key = handles::address(&object);
    // Taken out for the call, so that `body` may reach the views again.
    let open = VIEWS.with(|open| open.borrow_mut().remove(&key));
    let open = open.ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "not an open view of ferro_view_create"))?;
    let result = body(&open);
    VIEWS.with(|views| views.borrow_mut().insert(key, open));
    result
}

/// Writes the native view of `view` to `*handle`: the `NSView *` on macOS, the `HWND` on Windows,
/// the X11 `Window` on Linux, the native handle it was created with on Android. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_view_native_handle(view: FerroHandle, handle: *mut *mut c_void) -> FerroStatus {
    status(|| {
        if handle.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "the handle pointer is NULL"));
        }
        let native = with_view(view, |open| Ok(open.native()))?;
        // SAFETY: the caller gives a pointer to a writable pointer.
        unsafe { *handle = native as *mut c_void };
        Ok(())
    })
}

/// Places the view in its parent: `x`, `y`, `width` and `height` in the units and the coordinate
/// space of the parent (points from the bottom-left corner of an `NSView` that is not flipped,
/// pixels of the client area of an `HWND` or an X11 window). The content is laid out for the new
/// size. On Android the parent lays the view out, and this does nothing. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_view_set_bounds(view: FerroHandle, x: f64, y: f64, width: f64, height: f64) -> FerroStatus {
    status(|| {
        if ![x, y, width, height].iter().all(|value| value.is_finite()) || width < 0.0 || height < 0.0 {
            return Err(Error::new(
                FERRO_INVALID_ARGUMENT,
                format!("the bounds {x}, {y}, {width} x {height} are not a rectangle"),
            ));
        }
        with_view(view, |open| open.set_bounds(x, y, width, height))
    })
}

/// Closes the view: takes it out of its parent, stops its rendering and releases what the library
/// held for it. The handle stays valid until it is released ([`ferro_release`](crate::ferro_release)).
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_view_close(view: FerroHandle) -> FerroStatus {
    status(|| {
        thread::check()?;
        let object = handles::get(view)?;
        let key = handles::address(&object);
        let open = VIEWS.with(|open| open.borrow_mut().remove(&key));
        let open = open.ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "not an open view of ferro_view_create"))?;
        open.close();
        Ok(())
    })
}

/// The setup of the platform of the host-driven mode.
mod platform {
    use crate::error::Result;

    /// The platform of the operating system, with the options of an embedded application.
    #[cfg(all(feature = "desktop-base", not(any(target_os = "android", target_os = "ios", target_family = "wasm"))))]
    pub(super) fn set_up(flags: i64) -> Result<()> {
        use crate::error::Error;
        use ferroui_controls::{AppBuilder, Application};
        use ferroui_desktop::AppBuilderDesktopExtensions;

        let builder = AppBuilder::configure::<Application>().use_platform_detect();
        // The application delegate, the menu bar and the name of the process are the host's.
        #[cfg(target_os = "macos")]
        let builder = builder.with(std::rc::Rc::new(ferroui_native::MacOSPlatformOptions {
            show_in_dock: true,
            disable_default_application_menu_items: true,
            disable_native_menus: true,
            disable_set_process_name: true,
            disable_ferro_app_delegate: true,
        }));
        // With the flag, the connection to the server is a source of the main context of GLib,
        // which a GTK host runs.
        #[cfg(target_os = "linux")]
        let builder = builder.with(std::rc::Rc::new(ferroui_x11::X11PlatformOptions {
            use_g_lib_main_loop: flags & crate::FERRO_HOSTED_GLIB != 0,
            ..Default::default()
        }));
        #[cfg(not(target_os = "linux"))]
        let _ = flags;
        // The name of `ferro_app_set_name`, before the platform reads it.
        name_application!(&builder);
        let builder = builder.setup_without_starting();
        let application = builder
            .instance()
            .ok_or_else(|| Error::new(crate::FERRO_ERROR, "the application was not set up"))?;
        application.styles().add(crate::app::theme().as_style());
        Ok(())
    }

    /// Android: the application class of the system loaded the library and set the platform up
    /// (`android_builder`); the main looper is the host's.
    #[cfg(all(feature = "android", target_os = "android"))]
    pub(super) fn set_up(_flags: i64) -> Result<()> {
        use crate::error::Error;
        if ferroui_controls::Application::current().is_none() {
            return Err(Error::new(
                crate::FERRO_INVALID_STATE,
                "the platform is not set up: the application class of ferroui-android (FerroApplication) loads \
                 the library and sets it up",
            ));
        }
        Ok(())
    }

    /// iOS: the host runs `UIApplicationMain` and its application delegate; the platform is set up
    /// without one, for views placed in the host's view hierarchy (#2113).
    #[cfg(all(feature = "ios", target_os = "ios"))]
    pub(super) fn set_up(_flags: i64) -> Result<()> {
        use crate::error::Error;
        use ferroui_controls::{AppBuilder, Application};
        use ferroui_platform_integration::ios::IosApplicationExtensions;

        let builder = AppBuilder::configure::<Application>().use_ios().setup_without_starting();
        let application = builder
            .instance()
            .ok_or_else(|| Error::new(crate::FERRO_ERROR, "the application was not set up"))?;
        application.styles().add(crate::app::theme().as_style());
        Ok(())
    }

    /// The browser: the page runs the event loop; the platform is set up without a view, with the
    /// embedded Inter font collection as the default family (since browsers expose no system fonts
    /// to WASM) and `BrowserPlatformOptions` mapped from `flags`, for views placed in elements of
    /// the page (#2113, #2371).
    #[cfg(all(feature = "browser", target_family = "wasm"))]
    pub(super) fn set_up(flags: i64) -> Result<()> {
        use crate::error::Error;
        use ferroui_base::media::FontManagerOptions;
        use ferroui_browser::{BrowserAccessibilityMode, BrowserPlatformOptions};
        use ferroui_platform_integration::browser::BrowserAppBuilder;
        use ferroui_controls::{AppBuilder, Application};
        use ferroui_fonts_inter::AppBuilderExtension;

        let (accessibility_enabled, fail_if_major_performance_caveat) = super::browser_options_from_flags(flags);
        let options = BrowserPlatformOptions {
            accessibility: if accessibility_enabled {
                BrowserAccessibilityMode::Enabled
            } else {
                BrowserAccessibilityMode::OnDemand
            },
            fail_if_major_performance_caveat,
            ..BrowserPlatformOptions::default()
        };
        AppBuilder::configure::<Application>()
            .with_inter_font()
            .with(std::rc::Rc::new(FontManagerOptions {
                default_family_name: Some("fonts:Inter#Inter".into()),
                ..FontManagerOptions::default()
            }))
            .setup_browser_app(Some(options));
        let application =
            Application::current().ok_or_else(|| Error::new(crate::FERRO_ERROR, "the application was not set up"))?;
        application.styles().add(crate::app::theme().as_style());
        Ok(())
    }

    /// No platform: the managed loop of the framework, which the dispatcher of `ferro_init` runs.
    #[cfg(not(any(
        all(feature = "desktop-base", not(any(target_os = "android", target_os = "ios", target_family = "wasm"))),
        all(feature = "android", target_os = "android"),
        all(feature = "ios", target_os = "ios"),
        all(feature = "browser", target_family = "wasm")
    )))]
    pub(super) fn set_up(_flags: i64) -> Result<()> {
        Ok(())
    }

    /// The builder the application class of the system calls when it loads the library.
    #[cfg(all(feature = "android", target_os = "android"))]
    fn android_builder() -> ferroui_controls::AppBuilder {
        use ferroui_platform_integration::android::AndroidApplicationExtensions;
        #[cfg(feature = "host-frames")]
        let host_setup = std::rc::Rc::new(std::cell::RefCell::new(crate::host_frames::begin_platform_setup()));
        let builder = ferroui_controls::AppBuilder::configure::<ferroui_controls::Application>().use_android();
        #[cfg(feature = "host-frames")]
        let builder = builder.after_platform_services_setup(move |_| {
            host_setup.borrow_mut().take();
        });
        builder.after_setup(|builder| {
            if let Some(application) = builder.instance() {
                application.styles().add(crate::app::theme().as_style());
            }
        })
    }

    #[cfg(all(feature = "android", target_os = "android"))]
    ferroui_platform_integration::android_application!(android_builder);
}

/// The views placed in windows of the host, per platform.
mod views {
    use crate::error::{Error, Result};
    use crate::FERRO_NOT_SUPPORTED;
    use ferroui_base::{FerroObject, Ref};
    use ferroui_controls::TopLevel;
    use std::ffi::c_void;

    /// What the library holds for an open view.
    pub(super) struct HostView {
        root: Ref<TopLevel>,
        native: usize,
        kind: Kind,
    }

    enum Kind {
        /// The embeddable top level of the platform (macOS, Windows).
        #[cfg(all(feature = "desktop-base", any(target_os = "macos", windows)))]
        Embedded(Ref<ferroui_controls::embedding::EmbeddableControlRoot>),
        /// An XEmbed plug (Linux).
        #[cfg(all(feature = "desktop-base", target_os = "linux"))]
        Plug(ferroui_desktop::XEmbedPlug),
        /// A view the host created (Android).
        #[cfg(all(feature = "android", target_os = "android"))]
        Android(std::rc::Rc<ferroui_android::FerroView>),
        /// A `UIView` of the platform in the host's view hierarchy (iOS).
        #[cfg(all(feature = "ios", target_os = "ios"))]
        Ios(objc2::rc::Retained<ferroui_ios::FerroView>),
        /// A view over an element of the page (the browser).
        #[cfg(all(feature = "browser", target_family = "wasm"))]
        Browser(std::rc::Rc<ferroui_platform_integration::browser::FerroView>),
    }

    impl HostView {
        pub(super) fn object(&self) -> Ref<FerroObject> {
            self.root.clone().upcast()
        }

        pub(super) fn native(&self) -> usize {
            self.native
        }

        pub(super) fn set_bounds(&self, x: f64, y: f64, width: f64, height: f64) -> Result<()> {
            match &self.kind {
                #[cfg(all(feature = "desktop-base", target_os = "macos"))]
                Kind::Embedded(_) => {
                    // SAFETY: the native view of an open view, on the main thread.
                    unsafe { appkit::set_frame(self.native as *mut c_void, appkit::Rect { x, y, width, height }) };
                    Ok(())
                }
                #[cfg(all(feature = "desktop-base", windows))]
                Kind::Embedded(_) => {
                    // SAFETY: the window of an open view, on the thread that owns it.
                    let placed = unsafe {
                        user32::SetWindowPos(
                            self.native as isize,
                            0,
                            x.round() as i32,
                            y.round() as i32,
                            width.round() as i32,
                            height.round() as i32,
                            user32::SWP_NOACTIVATE | user32::SWP_SHOWWINDOW,
                        )
                    };
                    if placed == 0 {
                        return Err(Error::new(crate::FERRO_ERROR, "SetWindowPos failed"));
                    }
                    Ok(())
                }
                #[cfg(all(feature = "desktop-base", target_os = "linux"))]
                Kind::Plug(plug) => {
                    let size = ferroui_base::PixelSize { width: width.round() as i32, height: height.round() as i32 };
                    plug.place(x.round() as i32, y.round() as i32, size);
                    Ok(())
                }
                #[cfg(all(feature = "android", target_os = "android"))]
                Kind::Android(_) => {
                    let _ = (x, y, width, height);
                    Ok(())
                }
                #[cfg(all(feature = "ios", target_os = "ios"))]
                Kind::Ios(_) => {
                    // SAFETY: the native view of an open view, on the main thread.
                    unsafe { appkit::set_frame(self.native as *mut c_void, appkit::Rect { x, y, width, height }) };
                    Ok(())
                }
                // The page lays the element out.
                #[cfg(all(feature = "browser", target_family = "wasm"))]
                Kind::Browser(_) => {
                    let _ = (x, y, width, height);
                    Ok(())
                }
                #[allow(unreachable_patterns)]
                _ => {
                    let _ = (x, y, width, height);
                    Err(not_supported())
                }
            }
        }

        pub(super) fn close(self) {
            match self.kind {
                #[cfg(all(feature = "desktop-base", any(target_os = "macos", windows)))]
                Kind::Embedded(root) => {
                    #[cfg(target_os = "macos")]
                    // SAFETY: the native view of an open view, on the main thread.
                    unsafe {
                        appkit::remove_from_superview(self.native as *mut c_void)
                    };
                    root.stop_rendering();
                    root.dispose();
                }
                #[cfg(all(feature = "desktop-base", target_os = "linux"))]
                Kind::Plug(plug) => plug.dispose(),
                // The Java view is the host's: the library lets go of it.
                #[cfg(all(feature = "android", target_os = "android"))]
                Kind::Android(view) => drop(view),
                #[cfg(all(feature = "ios", target_os = "ios"))]
                Kind::Ios(view) => {
                    // SAFETY: the native view of an open view, on the main thread.
                    unsafe { appkit::remove_from_superview(self.native as *mut c_void) };
                    view.dispose();
                }
                #[cfg(all(feature = "browser", target_family = "wasm"))]
                Kind::Browser(view) => view.dispose(),
            }
        }
    }

    #[cold]
    fn not_supported() -> Error {
        Error::new(
            FERRO_NOT_SUPPORTED,
            "views in windows of a host need the platform of the system (the feature desktop)",
        )
    }

    /// Creates the view of `kind` in `parent` (checked by the caller: `NULL` only when detached).
    #[allow(unused_variables)]
    pub(super) fn create(parent: *mut c_void, kind: i64) -> Result<HostView> {
        #[cfg(all(feature = "desktop-base", target_os = "macos"))]
        if kind == crate::FERRO_VIEW_DETACHED || kind == crate::FERRO_VIEW_NSVIEW {
            let (root, native) = embedded()?;
            if !parent.is_null() {
                // SAFETY: the caller gives an `NSView *` of the host, on the main thread.
                unsafe { appkit::add_subview(parent, native as *mut c_void) };
            }
            return Ok(HostView { root: root.clone().upcast(), native, kind: Kind::Embedded(root) });
        }
        #[cfg(all(feature = "desktop-base", windows))]
        if kind == crate::FERRO_VIEW_DETACHED || kind == crate::FERRO_VIEW_HWND {
            let (root, native) = embedded()?;
            if !parent.is_null() {
                // SAFETY: plain handles; a parent that is not a window makes the call fail.
                if unsafe { user32::SetParent(native as isize, parent as isize) } == 0 {
                    root.dispose();
                    return Err(Error::new(
                        crate::FERRO_INVALID_ARGUMENT,
                        "SetParent failed: the parent is not a window",
                    ));
                }
            }
            return Ok(HostView { root: root.clone().upcast(), native, kind: Kind::Embedded(root) });
        }
        #[cfg(all(feature = "desktop-base", target_os = "linux"))]
        if kind == crate::FERRO_VIEW_DETACHED || kind == crate::FERRO_VIEW_X11 {
            let plug = if parent.is_null() {
                ferroui_desktop::XEmbedPlug::create()
            } else {
                ferroui_desktop::XEmbedPlug::create_in(parent as usize as _)
            };
            let native = plug.handle() as usize;
            return Ok(HostView { root: plug.root().upcast(), native, kind: Kind::Plug(plug) });
        }
        #[cfg(all(feature = "android", target_os = "android"))]
        if kind == crate::FERRO_VIEW_ANDROID {
            use ferroui_platform_integration::android::FerroViewExt;
            let view = ferroui_android::FerroView::from_native_handle(parent as usize as i64)
                .ok_or_else(|| Error::new(crate::FERRO_NOT_FOUND, "no FerroView has this native handle"))?;
            let root = view
                .top_level()
                .ok_or_else(|| Error::new(crate::FERRO_INVALID_STATE, "the FerroView is disposed"))?;
            return Ok(HostView { root, native: parent as usize, kind: Kind::Android(view) });
        }
        #[cfg(all(feature = "ios", target_os = "ios"))]
        if kind == crate::FERRO_VIEW_DETACHED || kind == crate::FERRO_VIEW_UIVIEW {
            use ferroui_platform_integration::ios::{create_hosted_ios_view, FerroViewExt};
            let main_thread = objc2::MainThreadMarker::new()
                .ok_or_else(|| Error::new(crate::FERRO_WRONG_THREAD, "a UIView is made on the main thread"))?;
            let view = create_hosted_ios_view(main_thread);
            let native = objc2::rc::Retained::as_ptr(&view) as usize;
            if !parent.is_null() {
                // SAFETY: the caller gives a `UIView *` of the host, on the main thread.
                unsafe { appkit::add_subview(parent, native as *mut c_void) };
            }
            return Ok(HostView { root: view.top_level(), native, kind: Kind::Ios(view) });
        }
        #[cfg(all(feature = "browser", target_family = "wasm"))]
        if kind == crate::FERRO_VIEW_BROWSER {
            use ferroui_browser::interop::dom_helper;
            use ferroui_browser::BrowserWindowingPlatform;
            // SAFETY: the caller gives the NUL-terminated ID of an element of the page.
            let id = unsafe { std::ffi::CStr::from_ptr(parent as *const std::ffi::c_char) }
                .to_str()
                .map_err(|_| Error::new(crate::FERRO_INVALID_UTF8, "the ID of the element is not UTF-8"))?;
            let host = dom_helper::get_element_by_id(id, &BrowserWindowingPlatform::global_this())
                .ok_or_else(|| Error::new(crate::FERRO_NOT_FOUND, format!("the page has no element {id}")))?;
            let view = ferroui_platform_integration::browser::FerroView::with_host(host);
            return Ok(HostView { root: view.top_level(), native: parent as usize, kind: Kind::Browser(view) });
        }
        Err(Error::new(
            FERRO_NOT_SUPPORTED,
            format!("views of the kind {kind} are not supported on this platform or in this build"),
        ))
    }

    /// An embeddable top level of the platform under a root, rendering.
    #[cfg(all(feature = "desktop-base", any(target_os = "macos", windows)))]
    fn embedded() -> Result<(Ref<ferroui_controls::embedding::EmbeddableControlRoot>, usize)> {
        use ferroui_controls::embedding::EmbeddableControlRoot;
        use ferroui_controls::platform::PlatformManager;

        let root = EmbeddableControlRoot::with_impl(PlatformManager::create_embeddable_top_level());
        root.prepare();
        root.start_rendering();
        let native = root
            .try_get_platform_handle()
            .map(|handle| handle.handle() as usize)
            .ok_or_else(|| Error::new(crate::FERRO_ERROR, "the embeddable top level has no native view"))?;
        Ok((root, native))
    }

    /// The few messages of AppKit (and of UIKit, which has the same three) a view needs, through
    /// the runtime of Objective-C.
    #[cfg(all(feature = "desktop-base", any(target_os = "macos", all(feature = "ios", target_os = "ios"))))]
    mod appkit {
        use std::ffi::{c_char, c_void};

        #[link(name = "objc")]
        extern "C" {
            fn sel_registerName(name: *const c_char) -> *mut c_void;
            fn objc_msgSend();
        }

        /// `NSRect`.
        #[repr(C)]
        #[derive(Clone, Copy)]
        pub(super) struct Rect {
            pub(super) x: f64,
            pub(super) y: f64,
            pub(super) width: f64,
            pub(super) height: f64,
        }

        fn selector(name: &'static [u8]) -> *mut c_void {
            // SAFETY: a NUL-terminated name.
            unsafe { sel_registerName(name.as_ptr().cast()) }
        }

        /// `[parent addSubview:child]`.
        pub(super) unsafe fn add_subview(parent: *mut c_void, child: *mut c_void) {
            // SAFETY: `objc_msgSend` called with the signature of the method.
            let send: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
            // SAFETY: the caller gives two views.
            unsafe { send(parent, selector(b"addSubview:\0"), child) };
        }

        /// `[view setFrame:frame]`.
        pub(super) unsafe fn set_frame(view: *mut c_void, frame: Rect) {
            // SAFETY: `objc_msgSend` called with the signature of the method.
            let send: unsafe extern "C" fn(*mut c_void, *mut c_void, Rect) =
                unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
            // SAFETY: the caller gives a view.
            unsafe { send(view, selector(b"setFrame:\0"), frame) };
        }

        /// `[view removeFromSuperview]`.
        pub(super) unsafe fn remove_from_superview(view: *mut c_void) {
            // SAFETY: `objc_msgSend` called with the signature of the method.
            let send: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
            // SAFETY: the caller gives a view.
            unsafe { send(view, selector(b"removeFromSuperview\0")) };
        }
    }

    /// The functions of the window manager a view needs.
    #[cfg(all(feature = "desktop-base", windows))]
    mod user32 {
        #[link(name = "user32")]
        extern "system" {
            pub(super) fn SetParent(child: isize, parent: isize) -> isize;
            pub(super) fn SetWindowPos(
                window: isize,
                insert_after: isize,
                x: i32,
                y: i32,
                width: i32,
                height: i32,
                flags: u32,
            ) -> i32;
        }

        pub(super) const SWP_NOACTIVATE: u32 = 0x0010;
        pub(super) const SWP_SHOWWINDOW: u32 = 0x0040;
    }
}
