//! Running an application: [`ferro_app_run`] sets up the platform of the operating system (the
//! desktop backends, with the Fluent theme), calls the start callback, and runs the main loop until
//! the last window shown with [`ferro_show`] closes or [`ferro_quit`] is called. A host that owns
//! the loop sets the application up with [`ferro_app_init_hosted`](crate::ferro_app_init_hosted)
//! instead (`hosted.rs`). With `FERROUI_HEADLESS=1` the platform is the headless one, which draws
//! with Skia on the CPU and the embedded Inter family, so that [`ferro_window_capture_png`] writes
//! the same pixels on every machine.

use crate::error::{status, Error, Result};
use crate::handles;
use crate::thread;
use crate::{FerroHandle, FerroStartFn, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_TYPE_MISMATCH};
use ferroui_base::threading::CancellationToken;
use ferroui_base::Ref;
use ferroui_controls::Window;
use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::Mutex;

/// The name [`ferro_app_set_name`] gives the application [`ferro_app_run`] sets up.
static NAME: Mutex<Option<String>> = Mutex::new(None);

/// What gives the application of a builder the name of [`ferro_app_set_name`] ([`name_builder`]):
/// empty until the name is set, so [`ferro_app_run`] and
/// [`ferro_app_init_hosted`](crate::ferro_app_init_hosted) only look at it, and the code that
/// names the application is linked where `ferro_app_set_name` is (docs/c-abi.md, section 17.2).
static NAMING: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());

/// The state of the application of the UI thread.
#[derive(Default)]
struct AppState {
    /// Whether `ferro_app_run` has started, or the host-driven mode was set up (once per
    /// process, either one).
    started: Cell<bool>,
    /// Whether the application is host-driven (`ferro_app_init_hosted`).
    hosted: Cell<bool>,
    /// Whether `ferro_app_run` runs on the headless platform (`FERROUI_HEADLESS=1`). Only with the
    /// feature `headless`: without it the platform is never the headless one.
    #[cfg(feature = "headless")]
    headless: Cell<bool>,
    /// Ends the main loop.
    stop: RefCell<Option<CancellationToken>>,
    /// The windows shown with `ferro_show` that are open: held here until they close, so that a
    /// caller can release their handles once they are shown.
    open: RefCell<Vec<Ref<Window>>>,
}

ferroui_base::ferro_thread_local! {
    static APP: AppState = AppState::default();
}

fn stop_loop() {
    let stop = APP.with(|app| app.stop.borrow().clone());
    if let Some(stop) = stop {
        stop.cancel();
    }
}

/// The window of a handle.
fn window(handle: FerroHandle) -> Result<Ref<Window>> {
    thread::check()?;
    let object = handles::get(handle)?;
    object
        .cast::<Window>()
        .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not a window", object.get_type().name())))
}

/// Shows the window `window` ([`ferro_create`](crate::ferro_create) of the type `Window`). While
/// it is open the library holds it (its handle can be released), and the main loop of [`ferro_app_run`] runs until the last
/// window shown this way closes. [`FERRO_INVALID_STATE`] before `ferro_app_run` has started (or
/// the host-driven mode was set up, [`ferro_app_init_hosted`](crate::ferro_app_init_hosted)).
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_show(window: FerroHandle) -> FerroStatus {
    status(|| {
        let window = self::window(window)?;
        if !APP.with(|app| app.started.get()) {
            return Err(Error::new(
                FERRO_INVALID_STATE,
                "a window is shown once the application runs (ferro_app_run or ferro_app_init_hosted)",
            ));
        }
        let known = APP.with(|app| app.open.borrow().iter().any(|open| open.ptr_eq(&window)));
        if !known {
            APP.with(|app| app.open.borrow_mut().push(window.clone()));
            let weak = window.downgrade();
            window
                .closed(move || {
                    let (closed, empty) = APP.with(|app| {
                        let mut open = app.open.borrow_mut();
                        let index = open.iter().position(|open| weak.points_to(open));
                        let closed = index.map(|index| open.remove(index));
                        (closed, open.is_empty())
                    });
                    // Dropped with no borrow of the state held.
                    drop(closed);
                    if empty {
                        stop_loop();
                    }
                })
                .detach();
        }
        ferroui_controls::WindowBaseImpl::show(&*window);
        Ok(())
    })
}

/// Names the application: the name the system shows for it (on macOS the application menu, its
/// About, Hide and Quit items, and the process name), instead of "FerroUI Application". `name` is
/// UTF-8 of `length` bytes, as [`ferro_set_str`](crate::ferro_set_str) takes text, and holds more
/// than white space ([`FERRO_INVALID_ARGUMENT`]). Called before [`ferro_app_run`] or
/// [`ferro_app_init_hosted`](crate::ferro_app_init_hosted), the name is given to the application
/// they set up (the process name and the default application menu of macOS are made with it);
/// called on the UI thread of an application that is set up, it renames it at once (what the
/// system made with the earlier name stays). Any thread.
///
/// # Safety
/// `name` points to `length` bytes, as for [`ferro_set_str`](crate::ferro_set_str).
#[no_mangle]
pub unsafe extern "C" fn ferro_app_set_name(name: *const c_char, length: i64) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` documents.
        let name = unsafe { crate::strings::borrowed(name, length) }?;
        if name.trim().is_empty() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the name is empty"));
        }
        let mut held = NAME.lock().map_err(|_| Error::new(crate::FERRO_ERROR, "the name is poisoned"))?;
        *held = Some(name.to_owned());
        drop(held);
        NAMING.store(name_builder as fn(&ferroui_controls::AppBuilder) as *mut (), Ordering::Release);
        // An application that is set up already is renamed on its UI thread.
        if thread::check().is_ok() {
            if let Some(app) = ferroui_controls::Application::current() {
                app.set_name(Some(name.to_owned()));
            }
        }
        Ok(())
    })
}

/// Has `builder` give its application the name of [`ferro_app_set_name`] once it is set up, if the
/// name was set: what [`ferro_app_run`] and [`ferro_app_init_hosted`](crate::ferro_app_init_hosted)
/// call before the setup.
#[cfg_attr(not(all(feature = "desktop", not(target_os = "android"))), allow(dead_code))]
#[inline]
pub(crate) fn name_application(builder: &ferroui_controls::AppBuilder) {
    // Through `black_box`: the optimizer would otherwise see that the one value ever stored is
    // `name_builder` and call it directly, which would link it into every application.
    let naming = std::hint::black_box(&NAMING).load(Ordering::Acquire);
    if !naming.is_null() {
        // SAFETY: only `ferro_app_set_name` stores, and it stores `name_builder`.
        let naming = unsafe { std::mem::transmute::<*mut (), fn(&ferroui_controls::AppBuilder)>(naming) };
        naming(builder);
    }
}

/// The hook of [`name_application`]: [`apply_name`] after the setup of the application of `builder`.
fn name_builder(builder: &ferroui_controls::AppBuilder) {
    let _ = builder.after_application_setup(apply_name);
}

/// Gives the application a builder set up the name of [`ferro_app_set_name`], if one was set: the
/// hook of `after_application_setup` of [`ferro_app_run`] and of
/// [`ferro_app_init_hosted`](crate::ferro_app_init_hosted).
fn apply_name(builder: &ferroui_controls::AppBuilder) {
    let name = NAME.lock().ok().and_then(|name| name.clone());
    if let (Some(app), Some(name)) = (builder.instance(), name) {
        app.set_name(Some(name));
    }
}

/// Writes the frame the shown window `window` renders now to the file at `path` (UTF-8, `length` bytes, as
/// [`ferro_set_str`](crate::ferro_set_str) takes text) as a PNG, replacing the file. Lays the window out and
/// renders it first, so the frame holds every change made before the call. Only while
/// [`ferro_app_run`] runs on the headless platform (`FERROUI_HEADLESS=1`), whose pixels are the same on
/// every machine: [`FERRO_NOT_SUPPORTED`](crate::FERRO_NOT_SUPPORTED) on any other platform,
/// [`FERRO_INVALID_STATE`] for a window that is not shown and [`FERRO_ERROR`](crate::FERRO_ERROR) when the
/// file cannot be written. UI thread only.
///
/// # Safety
/// `path` points to `length` bytes, as for [`ferro_set_str`](crate::ferro_set_str).
#[no_mangle]
pub unsafe extern "C" fn ferro_window_capture_png(window: FerroHandle, path: *const c_char, length: i64) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` documents.
        let path = unsafe { crate::strings::borrowed(path, length) }?;
        let window = self::window(window)?;
        if path.is_empty() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the path is empty"));
        }
        capture(&window, path)
    })
}

#[cfg(feature = "headless")]
fn capture(window: &Ref<Window>, path: &str) -> Result<()> {
    use ferroui_base::media::imaging::PngBitmapEncoderOptions;
    use ferroui_headless::HeadlessWindowExtensions;

    if !APP.with(|app| app.headless.get()) {
        return Err(Error::new(
            crate::FERRO_NOT_SUPPORTED,
            "a window is captured on the headless platform: run with FERROUI_HEADLESS=1",
        ));
    }
    if !window.is_visible() {
        return Err(Error::new(FERRO_INVALID_STATE, "the window is not shown (ferro_show)"));
    }
    window.update_layout();
    let frame = window
        .capture_rendered_frame()
        .ok_or_else(|| Error::new(FERRO_INVALID_STATE, "the window has rendered no frame"))?;
    frame
        .save_to_file(path, &PngBitmapEncoderOptions::default().into())
        .map_err(|error| Error::new(crate::FERRO_ERROR, format!("{path}: {error}")))
}

/// Without the feature `headless` no application runs on the headless platform: [`ferro_app_run`] refuses
/// `FERROUI_HEADLESS=1`.
#[cfg(not(feature = "headless"))]
fn capture(_: &Ref<Window>, _: &str) -> Result<()> {
    Err(Error::new(crate::FERRO_NOT_SUPPORTED, "this library is built without the feature `headless`"))
}

/// Closes the window `window`, as its close button does. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_close(window: FerroHandle) -> FerroStatus {
    status(|| {
        self::window(window)?.close();
        Ok(())
    })
}

/// Ends the main loop of [`ferro_app_run`] once the work at hand is done; the open windows are
/// left as they are. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_quit() -> FerroStatus {
    status(|| {
        thread::check()?;
        stop_loop();
        Ok(())
    })
}

/// Runs an application on the platform of the operating system (macOS, Windows or Linux, with
/// the Fluent theme): makes the calling thread the UI thread ([`ferro_init`](crate::ferro_init);
/// on macOS it must be the main thread), sets the application up, calls `on_start(token)`, and
/// runs the main loop until the last window shown with [`ferro_show`] closes or [`ferro_quit`]
/// is called; then returns [`FERRO_OK`](crate::FERRO_OK). `on_start` creates the windows and shows
/// them; if it returns a value other than `0` the loop does not run and the result is
/// [`FERRO_START_FAILED`](crate::FERRO_START_FAILED). `options` is reserved and must be `NULL` in
/// ABI version 1. Runs once per process ([`FERRO_INVALID_STATE`] the second time).
///
/// With the environment variable `FERROUI_SMOKE_EXIT_MS=<n>` the windows close after `n`
/// milliseconds, as for every sample of the repository (the smoke runs of continuous
/// integration).
///
/// A build without the desktop platform (the feature `desktop` of `ferroui-capi`) returns
/// [`FERRO_NOT_SUPPORTED`](crate::FERRO_NOT_SUPPORTED).
#[no_mangle]
pub extern "C" fn ferro_app_run(options: *const c_void, on_start: FerroStartFn, token: i64) -> FerroStatus {
    status(|| {
        if !options.is_null() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the options are reserved: pass NULL"));
        }
        let on_start =
            on_start.ok_or_else(|| Error::new(crate::FERRO_NULL_POINTER, "the start function is NULL"))?;
        thread::init()?;
        #[cfg(not(feature = "desktop"))]
        {
            let _ = (on_start, token);
            Err(Error::new(
                crate::FERRO_NOT_SUPPORTED,
                "this build has no desktop platform: build ferroui-capi with the feature desktop",
            ))
        }
        #[cfg(feature = "desktop")]
        {
            if APP.with(|app| app.hosted.get()) {
                return Err(Error::new(FERRO_INVALID_STATE, "the application is host-driven (ferro_app_init_hosted)"));
            }
            if APP.with(|app| app.started.replace(true)) {
                return Err(Error::new(FERRO_INVALID_STATE, "the application runs once per process"));
            }
            run(on_start, token)
        }
    })
}

/// Sets the host-driven mode up: [`FERRO_INVALID_STATE`] when `ferro_app_run` has started or the
/// mode is set up already. UI thread (the caller made it the UI thread).
pub(crate) fn begin_hosted() -> Result<()> {
    APP.with(|app| {
        if app.started.replace(true) {
            return Err(Error::new(
                FERRO_INVALID_STATE,
                "the application is set up once per process (ferro_app_run or ferro_app_init_hosted)",
            ));
        }
        app.hosted.set(true);
        Ok(())
    })
}

/// Undoes [`begin_hosted`] when the setup of the platform failed.
pub(crate) fn abort_hosted() {
    APP.with(|app| {
        app.hosted.set(false);
        app.started.set(false);
    });
}

/// The Fluent theme: the whole theme with the tables of types (the full mode), else the units the
/// entries called so far need with the ambient ones (the by-use mode, docs/c-abi.md, section 16).
#[cfg(feature = "desktop")]
pub(crate) fn theme() -> Ref<ferroui_themes_fluent::FluentTheme> {
    #[cfg(feature = "type-tables")]
    {
        ferroui_themes_fluent::FluentTheme::new()
    }
    #[cfg(not(feature = "type-tables"))]
    {
        use ferroui_markup_xaml::xaml_il::runtime::compiled as rt;
        let parts = crate::types::theme_parts(crate::api_types::AMBIENT_UNITS);
        // A later load of the theme by URI gets the same units.
        rt::register_theme_parts_if_absent(ferroui_themes_fluent::compiled_xaml::THEME_CLASS, parts);
        ferroui_themes_fluent::FluentTheme::with_parts(None, parts)
    }
}

/// An Android application is started by its activity, which owns the loop of the main thread:
/// the library is host-driven there ([`ferro_app_init_hosted`](crate::ferro_app_init_hosted)).
#[cfg(all(feature = "desktop", target_os = "android"))]
fn run(on_start: unsafe extern "C" fn(i64) -> i64, token: i64) -> Result<()> {
    let _ = (on_start, token);
    APP.with(|app| app.started.set(false));
    Err(Error::new(
        crate::FERRO_NOT_SUPPORTED,
        "on Android the activity runs the loop: set the library up with ferro_app_init_hosted",
    ))
}

#[cfg(all(feature = "desktop", not(target_os = "android")))]
fn run(on_start: unsafe extern "C" fn(i64) -> i64, token: i64) -> Result<()> {
    use ferroui_controls::{AppBuilder, Application};
    use ferroui_desktop::AppBuilderDesktopExtensions;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut result = Ok(());
    let builder = AppBuilder::configure::<Application>();
    #[cfg(feature = "headless")]
    let builder = if headless_requested() {
        APP.with(|app| app.headless.set(true));
        headless_platform(&builder)
    } else {
        builder.use_platform_detect()
    };
    #[cfg(not(feature = "headless"))]
    let builder = {
        refuse_headless()?;
        builder.use_platform_detect()
    };
    name_application(&builder);
    builder.start(
        |app, _| {
            app.styles().add(theme().as_style());
            let stop = CancellationToken::new();
            APP.with(|state| *state.stop.borrow_mut() = Some(stop.clone()));
            // SAFETY: the caller gave a function of the `FerroStartFn` signature.
            let started = unsafe { on_start(token) };
            if started != 0 {
                result = Err(Error::new(
                    crate::FERRO_START_FAILED,
                    format!("the start function returned {started}"),
                ));
                return;
            }
            smoke_exit();
            app.run_with_token(&stop);
        },
        &args,
    );
    APP.with(|state| state.stop.borrow_mut().take());
    result
}

/// Whether the environment asks for the headless platform: `FERROUI_HEADLESS=1`.
#[cfg(all(feature = "desktop", not(target_os = "android")))]
fn headless_requested() -> bool {
    std::env::var_os("FERROUI_HEADLESS").is_some_and(|value| value == "1")
}

/// The headless platform of `FERROUI_HEADLESS=1`: Skia on the CPU, at one pixel per unit, with the embedded
/// Inter family as the default, so no font or graphics device of the machine reaches the pixels.
#[cfg(all(feature = "headless", not(target_os = "android")))]
fn headless_platform(builder: &ferroui_controls::AppBuilder) -> ferroui_controls::AppBuilder {
    use ferroui_base::media::FontManagerOptions;
    use ferroui_fonts_inter::AppBuilderExtension;
    use ferroui_headless::{FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions};
    use ferroui_skia::SkiaApplicationExtensions;

    builder
        .use_skia()
        .use_headless(FerroHeadlessPlatformOptions { use_headless_drawing: false, ..FerroHeadlessPlatformOptions::default() })
        .with_inter_font()
        .with(std::rc::Rc::new(FontManagerOptions {
            default_family_name: Some("fonts:Inter#Inter".into()),
            ..FontManagerOptions::default()
        }))
}

/// `FERROUI_HEADLESS=1` with a library built without the feature `headless`: an error rather than a
/// window on the platform of the machine, whose pixels a test would compare by mistake. Out
/// of line, so that [`run`] only calls it.
#[cfg(all(feature = "desktop", not(feature = "headless"), not(target_os = "android")))]
#[inline(never)]
fn refuse_headless() -> Result<()> {
    if !headless_requested() {
        return Ok(());
    }
    APP.with(|app| app.started.set(false));
    Err(Error::new(
        crate::FERRO_NOT_SUPPORTED,
        "FERROUI_HEADLESS=1: this library is built without the feature `headless`",
    ))
}

/// With `FERROUI_SMOKE_EXIT_MS=<n>`, the shown windows close after `n` milliseconds and the loop
/// ends.
#[cfg(all(feature = "desktop", not(target_os = "android")))]
fn smoke_exit() {
    use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
    let Some(ms) = std::env::var("FERROUI_SMOKE_EXIT_MS").ok().and_then(|value| value.parse::<u64>().ok()) else {
        return;
    };
    DispatcherTimer::run_once(
        || {
            let open: Vec<Ref<Window>> = APP.with(|app| app.open.borrow().clone());
            for window in open {
                window.close();
            }
            stop_loop();
        },
        std::time::Duration::from_millis(ms),
        DispatcherPriority::NORMAL,
    )
    .detach();
}
