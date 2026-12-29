//! Running an application: [`ferro_app_run`] sets up the platform of the operating system (the
//! desktop backends, with the Fluent theme), calls the start callback, and runs the main loop until
//! the last window shown with [`ferro_show`] closes or [`ferro_quit`] is called. A host that owns
//! the loop sets the application up with [`ferro_app_init_hosted`](crate::ferro_app_init_hosted)
//! instead (`hosted.rs`). With `FERROUI_HEADLESS=1` the platform is the headless one, which draws
//! with Skia on the CPU and the embedded Inter family, so that `ferro_window_capture_png` writes
//! the same pixels for the same operating system version, processor architecture and fonts (the
//! glyphs are rasterized by the text system of the operating system; docs/c-abi.md, section 37).

use crate::error::{status, Error, Result};
use crate::handles;
use crate::thread;
use crate::{FerroHandle, FerroStartFn, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_TYPE_MISMATCH};
use ferroui_base::threading::CancellationToken;
use ferroui_base::Ref;
use ferroui_controls::Window;
use std::cell::{Cell, RefCell};
#[cfg(any(feature = "headless-core", feature = "capture"))]
use std::ffi::c_char;
use std::ffi::c_void;

/// The state of the application of the UI thread.
#[derive(Default)]
struct AppState {
    /// Whether `ferro_app_run` has started, or the host-driven mode was set up (once per
    /// process, either one).
    started: Cell<bool>,
    /// Whether the application is host-driven (`ferro_app_init_hosted`).
    hosted: Cell<bool>,
    /// Whether the application runs on the headless platform: `ferro_headless_init`, or
    /// `ferro_app_run` with `FERROUI_HEADLESS=1`. Only with the feature `headless`: without it the
    /// platform is never the headless one.
    #[cfg(feature = "headless-core")]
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

/// Writes the frame the shown window `window` renders now to the file at `path` (UTF-8, `length` bytes, as
/// [`ferro_set_str`](crate::ferro_set_str) takes text) as a PNG of the window's size in device pixels,
/// replacing the file. The frame holds every change made before the call (docs/c-abi.md, section 37.6).
/// On the headless platform ([`ferro_app_run`] with `FERROUI_HEADLESS=1`, or `ferro_headless_init`)
/// the call lays the window out and renders it, and the pixels are the same for the same operating
/// system version, processor architecture and fonts; in a library built with the feature `headless`.
/// On the platform of the operating system the frame is read back from the renderer that drew it on
/// the GPU, never drawn again by another renderer, in a library built with the feature `capture` (the
/// area `capture`, section 37.11): the call waits for the render thread in a `DispatcherFrame` inside
/// the call, for at most 10 seconds, so the loop keeps running and timers, events and other callbacks
/// can run before it returns.
///
/// [`FERRO_NOT_SUPPORTED`](crate::FERRO_NOT_SUPPORTED) when the renderer of the window cannot read
/// its frame back, or when the library has no capture for the platform the window is on;
/// [`FERRO_INVALID_STATE`] for a window that is not shown or that drew no frame within 10 seconds (a
/// minimized window); [`FERRO_ERROR`](crate::FERRO_ERROR) when the file cannot be written or the
/// render thread did not answer within 10 seconds. Only in a library built with the feature
/// `headless` or `capture` (the areas `headless` and `capture`). UI thread only.
///
/// # Safety
/// `path` points to `length` bytes, as for [`ferro_set_str`](crate::ferro_set_str).
#[cfg(any(feature = "headless-core", feature = "capture"))]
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

#[cfg(feature = "headless-core")]
fn capture(window: &Ref<Window>, path: &str) -> Result<()> {
    use ferroui_base::media::imaging::PngBitmapEncoderOptions;
    use ferroui_headless::HeadlessWindowExtensions;

    if !APP.with(|app| app.headless.get()) {
        return capture_shown!(window, path);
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

/// Without the headless platform every shown window is captured from its renderer (the area `capture`).
#[cfg(all(feature = "capture", not(feature = "headless-core")))]
fn capture(window: &Ref<Window>, path: &str) -> Result<()> {
    crate::capture::capture_shown(window, path)
}

/// Compares the next rendered frame of the window `window` with the decoded reference image
/// `reference` (a bitmap from [`ferro_bitmap_decode`](crate::ferro_bitmap_decode),
/// [`ferro_bitmap_from_pixels`](crate::ferro_bitmap_from_pixels) or
/// [`ferro_headless_png_read`](crate::ferro_headless_png_read), kept across calls), without
/// encoding or decoding PNGs (#2368).
///
/// On a shown window backed by a GPU composition target (the area `capture`), matching frames are
/// checked directly on the GPU through a tiled shader reduction to skip full-frame readback; when
/// pixels differ or GPU comparison is unavailable, the rendered frame is compared in memory
/// without PNG encoding. On a headless window (the area `headless`), the window's rendered frame
/// is compared in place.
///
/// A pixel differs when any premultiplied RGBA channel differs by more than `tolerance` (`0` to
/// `255`). Every out-parameter may be `NULL` to omit: `*differing_pixels` receives the number of
/// differing pixels (`0` on a match), `*total_pixels` receives `width * height`, `*diff_x`,
/// `*diff_y`, `*diff_width`, and `*diff_height` receive the tight pixel bounding box of differing
/// pixels (`0, 0, 0, 0` when none differ), and `*diff_image` receives a new reference counted
/// bitmap handle highlighting differing pixels in red over a faded copy of the frame (allocated
/// only when `diff_image` is not `NULL`, released by the caller with
/// [`ferro_release`](crate::ferro_release)).
///
/// Returns [`FERRO_INVALID_ARGUMENT`] when `tolerance` is outside `0..=255` or the frame and
/// reference sizes differ, [`FERRO_TYPE_MISMATCH`] when `window` is not a window or `reference` is
/// not a bitmap, [`FERRO_INVALID_STATE`] when `window` is not shown or has no frame, or
/// [`FERRO_NOT_SUPPORTED`](crate::FERRO_NOT_SUPPORTED) when the backend cannot compare its frame.
/// Only in a library built with the feature `headless` or `capture` (the areas `headless` and
/// `capture`). UI thread only.
///
/// # Safety
/// Every non-NULL out-parameter (`differing_pixels`, `total_pixels`, `diff_x`, `diff_y`,
/// `diff_width`, `diff_height`, `diff_image`) points to writable storage of its type.
#[cfg(any(feature = "headless-core", feature = "capture"))]
#[no_mangle]
pub unsafe extern "C" fn ferro_window_compare_frame(
    window: FerroHandle,
    reference: FerroHandle,
    tolerance: i32,
    differing_pixels: *mut i64,
    total_pixels: *mut i64,
    diff_x: *mut i32,
    diff_y: *mut i32,
    diff_width: *mut i32,
    diff_height: *mut i32,
    diff_image: *mut FerroHandle,
) -> FerroStatus {
    status(|| {
        if !(0..=255).contains(&tolerance) {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("the tolerance {tolerance} is not 0 to 255")));
        }
        let window = self::window(window)?;
        let reference = handles::get(reference)?;
        let (diff_count, total, bounds, image) =
            compare_frame(&window, &reference, tolerance as u8, !diff_image.is_null())?;
        if !differing_pixels.is_null() {
            // SAFETY: the caller passes NULL or a writable pointer to `int64_t`.
            unsafe { differing_pixels.write(diff_count) };
        }
        if !total_pixels.is_null() {
            // SAFETY: the caller passes NULL or a writable pointer to `int64_t`.
            unsafe { total_pixels.write(total) };
        }
        if !diff_x.is_null() {
            // SAFETY: the caller passes NULL or a writable pointer to `int32_t`.
            unsafe { diff_x.write(bounds[0]) };
        }
        if !diff_y.is_null() {
            // SAFETY: the caller passes NULL or a writable pointer to `int32_t`.
            unsafe { diff_y.write(bounds[1]) };
        }
        if !diff_width.is_null() {
            // SAFETY: the caller passes NULL or a writable pointer to `int32_t`.
            unsafe { diff_width.write(bounds[2]) };
        }
        if !diff_height.is_null() {
            // SAFETY: the caller passes NULL or a writable pointer to `int32_t`.
            unsafe { diff_height.write(bounds[3]) };
        }
        if !diff_image.is_null() {
            // SAFETY: the caller passes NULL or a writable pointer to `FerroHandle`.
            unsafe { diff_image.write(image) };
        }
        Ok(())
    })
}

#[cfg(all(feature = "capture", feature = "images"))]
fn compare_shown_window(
    window: &Ref<Window>,
    reference: &Ref<ferroui_base::FerroObject>,
    tolerance: u8,
    want_diff_image: bool,
) -> Result<(i64, i64, [i32; 4], FerroHandle)> {
    let bitmap = crate::images::bitmap_from_object(reference).ok_or_else(|| {
        Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not a bitmap", reference.get_type().name()))
    })?;
    let result = crate::capture::compare_shown(window, &bitmap, tolerance, want_diff_image)?;
    let image = match result.diff_image {
        Some(bitmap) => crate::images::insert_fixed(bitmap)?,
        None => 0,
    };
    let bounds = [
        result.diff_bounds.x,
        result.diff_bounds.y,
        result.diff_bounds.width,
        result.diff_bounds.height,
    ];
    Ok((result.differing_pixels as i64, result.total_pixels as i64, bounds, image))
}

#[cfg(all(feature = "capture", not(feature = "images")))]
fn compare_shown_window(
    _window: &Ref<Window>,
    _reference: &Ref<ferroui_base::FerroObject>,
    _tolerance: u8,
    _want_diff_image: bool,
) -> Result<(i64, i64, [i32; 4], FerroHandle)> {
    Err(Error::new(
        crate::FERRO_NOT_SUPPORTED,
        "ferro_window_compare_frame requires the `images` area to decode a reference bitmap",
    ))
}

#[cfg(feature = "headless-core")]
fn compare_frame(
    window: &Ref<Window>,
    reference: &Ref<ferroui_base::FerroObject>,
    tolerance: u8,
    want_diff_image: bool,
) -> Result<(i64, i64, [i32; 4], FerroHandle)> {
    if !APP.with(|app| app.headless.get()) {
        #[cfg(feature = "capture")]
        {
            return compare_shown_window(window, reference, tolerance, want_diff_image);
        }
        #[cfg(not(feature = "capture"))]
        {
            return Err(Error::new(
                crate::FERRO_NOT_SUPPORTED,
                "ferro_window_compare_frame on a shown window requires the `capture` area",
            ));
        }
    }
    let result = crate::headless::compare_window(window, reference, tolerance, want_diff_image)?;
    Ok((result.differing_pixels, result.total_pixels, result.bounds, result.diff_image))
}

#[cfg(all(feature = "capture", not(feature = "headless-core")))]
fn compare_frame(
    window: &Ref<Window>,
    reference: &Ref<ferroui_base::FerroObject>,
    tolerance: u8,
    want_diff_image: bool,
) -> Result<(i64, i64, [i32; 4], FerroHandle)> {
    compare_shown_window(window, reference, tolerance, want_diff_image)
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
        #[cfg(not(any(feature = "desktop", feature = "desktop-quartz")))]
        {
            let _ = (on_start, token);
            Err(Error::new(
                crate::FERRO_NOT_SUPPORTED,
                "this build has no desktop platform: build ferroui-capi with the feature desktop or desktop-quartz",
            ))
        }
        #[cfg(any(feature = "desktop", feature = "desktop-quartz"))]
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

/// Sets the headless mode up (`ferro_headless_init`): host-driven, on the headless platform.
/// [`FERRO_INVALID_STATE`] as for [`begin_hosted`].
#[cfg(all(feature = "headless-core", not(target_os = "android")))]
pub(crate) fn begin_headless() -> Result<()> {
    begin_hosted()?;
    APP.with(|app| app.headless.set(true));
    Ok(())
}

/// Whether the application runs on the headless platform: `ferro_headless_init`, or
/// `ferro_app_run` with `FERROUI_HEADLESS=1`.
#[cfg(feature = "headless-core")]
pub(crate) fn is_headless() -> bool {
    APP.with(|app| app.headless.get())
}

/// Undoes [`begin_hosted`] when the setup of the platform failed.
pub(crate) fn abort_hosted() {
    APP.with(|app| {
        app.hosted.set(false);
        app.started.set(false);
        #[cfg(feature = "headless-core")]
        app.headless.set(false);
    });
}

/// Whether `FERROUI_THEME` requests the Blood WinUI 3 theme (`blood`, `blood-dark`, `blood-light`).
#[cfg(feature = "blood-theme")]
#[allow(dead_code)]
pub(crate) fn blood_theme_requested() -> Option<ferroui_base::styling::ThemeVariant> {
    let val = std::env::var("FERROUI_THEME").ok()?;
    match val.trim().to_ascii_lowercase().as_str() {
        "blood" | "blood-dark" | "blooddark" => Some(ferroui_base::styling::ThemeVariant::dark()),
        "blood-light" | "bloodlight" => Some(ferroui_base::styling::ThemeVariant::light()),
        _ => None,
    }
}

/// The Fluent theme: the whole theme with the tables of types (the full mode), else the units the
/// entries called so far need with the ambient ones (the by-use mode, docs/c-abi.md, section 16).
#[cfg(any(feature = "desktop", feature = "desktop-quartz", feature = "headless-core"))]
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

/// An Android application is started by its activity, an iOS application by `UIApplicationMain`
/// and a page by the browser, which own the loop of the main thread: the library is host-driven
/// there ([`ferro_app_init_hosted`](crate::ferro_app_init_hosted)).
#[cfg(all(any(feature = "desktop", feature = "desktop-quartz"), any(target_os = "android", target_os = "ios", target_family = "wasm")))]
fn run(on_start: unsafe extern "C" fn(i64) -> i64, token: i64) -> Result<()> {
    let _ = (on_start, token);
    APP.with(|app| app.started.set(false));
    Err(Error::new(
        crate::FERRO_NOT_SUPPORTED,
        "on Android, iOS and in the browser the host runs the loop: set the library up with ferro_app_init_hosted",
    ))
}

#[cfg(all(any(feature = "desktop", feature = "desktop-quartz"), not(any(target_os = "android", target_os = "ios", target_family = "wasm"))))]
fn run(on_start: unsafe extern "C" fn(i64) -> i64, token: i64) -> Result<()> {
    use ferroui_controls::{AppBuilder, Application};
    #[cfg(not(any(feature = "headless", feature = "app-name")))]
    use ferroui_desktop::AppBuilderDesktopExtensions;

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut result = Ok(());
    #[cfg(feature = "host-frames")]
    let mut host_setup = crate::host_frames::begin_platform_setup();
    app_platform!(AppBuilder::configure::<Application>()).start(
        |app, _| {
            #[cfg(feature = "host-frames")]
            drop(host_setup.take());
            #[cfg(feature = "blood-theme")]
            if let Some(variant) = blood_theme_requested() {
                ferroui_themes_blood::install_blood_theme(app, variant);
            } else {
                app.styles().add(theme().as_style());
            }
            #[cfg(not(feature = "blood-theme"))]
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

/// The platform [`ferro_app_run`] sets the application of `builder` up on: the platform of the
/// operating system, or the headless one with `FERROUI_HEADLESS=1` and the feature `headless`
/// (without the feature the variable is not read, and the library has no
/// `ferro_window_capture_png`); and the name of `ferro_app_set_name`, if one was set.
#[cfg(all(any(feature = "headless", feature = "app-name"), any(feature = "desktop", feature = "desktop-quartz"), not(target_os = "android")))]
#[inline(always)]
pub(crate) fn platform(builder: &ferroui_controls::AppBuilder) -> ferroui_controls::AppBuilder {
    use ferroui_desktop::AppBuilderDesktopExtensions;

    #[cfg(feature = "headless")]
    let builder = if headless_requested() {
        APP.with(|app| app.headless.set(true));
        headless_platform(builder)
    } else {
        builder.use_platform_detect()
    };
    #[cfg(not(feature = "headless"))]
    let builder = builder.use_platform_detect();
    name_application!(&builder);
    builder
}

/// Whether the environment asks for the headless platform: `FERROUI_HEADLESS=1`.
#[cfg(all(feature = "headless", not(target_os = "android")))]
fn headless_requested() -> bool {
    std::env::var_os("FERROUI_HEADLESS").is_some_and(|value| value == "1")
}

/// The headless platform of `FERROUI_HEADLESS=1`: Skia on the CPU, at one pixel per unit, with the embedded
/// Inter family as the default and text drawn as glyph outlines, so no font scaler or graphics device of the
/// machine reaches the pixels (#2257).
#[cfg(all(feature = "headless", not(target_os = "android")))]
fn headless_platform(builder: &ferroui_controls::AppBuilder) -> ferroui_controls::AppBuilder {
    use ferroui_base::media::FontManagerOptions;
    use ferroui_fonts_inter::AppBuilderExtension;
    use ferroui_headless::{FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions};
    use ferroui_skia::SkiaApplicationExtensions;

    crate::headless::apply_headless_text_settings();

    builder
        .use_skia()
        .use_headless(FerroHeadlessPlatformOptions { use_headless_drawing: false, ..FerroHeadlessPlatformOptions::default() })
        .with_inter_font()
        .with(std::rc::Rc::new(FontManagerOptions {
            default_family_name: Some("fonts:Inter#Inter".into()),
            ..FontManagerOptions::default()
        }))
}

/// With `FERROUI_SMOKE_EXIT_MS=<n>`, the shown windows close after `n` milliseconds and the loop
/// ends.
#[cfg(all(any(feature = "desktop", feature = "desktop-quartz"), not(any(target_os = "android", target_os = "ios", target_family = "wasm"))))]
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
