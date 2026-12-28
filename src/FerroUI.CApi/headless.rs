//! The headless API (docs/c-abi.md, section 37; #2042): an application without a window server,
//! rendered deterministically, driven step by step by a test.
//!
//! [`ferro_headless_init`] sets the framework up on the calling thread on the headless platform,
//! as [`ferro_app_init_hosted`](crate::ferro_app_init_hosted) does on the platform of the system:
//! no loop runs, the test drives the thread. Everything that reaches the pixels is fixed, so the
//! same steps give the same pixels on macOS, Windows and Linux:
//!
//! - Skia rasterises on the CPU, one pixel per unit unless a window is scaled;
//! - the embedded Inter family is the default font, and text is drawn as the outlines of its glyphs,
//!   read from the bytes of the font (`skrifa`), by Skia's own rasteriser: no font scaler of the
//!   system is involved (`ferroui_skia::set_text_as_outlines`);
//! - text is antialiased in grey, unhinted, with a fixed contrast and gamma and the baseline on the
//!   pixel grid;
//! - the theme variant and the accent colour are the ones given, never the system's;
//! - the clock is manual: frames render when the test asks, and animations and the time of input
//!   events follow a time the test advances.
//!
//! `FERROUI_HEADLESS=1` with [`ferro_app_run`](crate::ferro_app_run) runs on the headless platform
//! too, but with the setup of `ferro_window_capture_png` (docs/c-abi.md, section 37): the text of
//! the font scaler of the system and the loop and the clock of the machine.
//!
//! The calls are the area `headless` (docs/c-abi.md, section 17): a library for one application
//! has them only when its manifest names the area, and they exist only in a library built with the
//! feature `headless`, as the calls of every area.

use crate::error::{guard, status, Error, Result};
use crate::thread;
use crate::{FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_NULL_POINTER};
use std::ffi::c_char;
use std::sync::Mutex;

pub(crate) use imp::compare_window;
#[cfg(all(feature = "headless", not(target_os = "android")))]
pub(crate) use imp::apply_headless_text_settings;

/// Explicit headless text rendering settings configured through [`ferro_headless_set_text`] (#2428).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HeadlessTextConfig {
    /// Explicit Skia surface text contrast (`0.0..=1.0`), or `None` for Skia's surface default.
    pub(crate) contrast: Option<f32>,
    /// Explicit Skia surface text gamma (`0.0..4.0`, where `0.0` is sRGB), or `None` for Skia's
    /// surface default.
    pub(crate) gamma: Option<f32>,
    /// Whether text is drawn as deterministic glyph outlines (`true`) or through Skia's glyph
    /// masks (`false`).
    pub(crate) outlines: bool,
}

static HEADLESS_TEXT: Mutex<Option<HeadlessTextConfig>> = Mutex::new(None);

/// Validates the arguments of [`ferro_headless_set_text`].
pub(crate) fn parse_headless_text_args(contrast: f64, gamma: f64, outlines: i32) -> Result<HeadlessTextConfig> {
    if !contrast.is_finite() || contrast > 1.0 {
        return Err(Error::new(
            FERRO_INVALID_ARGUMENT,
            format!("contrast {contrast} must be negative (Skia default) or in 0..=1"),
        ));
    }
    if !gamma.is_finite() || gamma >= 4.0 {
        return Err(Error::new(
            FERRO_INVALID_ARGUMENT,
            format!("gamma {gamma} must be negative (Skia default) or in 0..4"),
        ));
    }
    let outlines = match outlines {
        0 => false,
        1 => true,
        _ => {
            return Err(Error::new(
                FERRO_INVALID_ARGUMENT,
                format!("outlines {outlines} must be 0 (glyph masks) or 1 (outlines)"),
            ))
        }
    };
    Ok(HeadlessTextConfig {
        contrast: if contrast < 0.0 { None } else { Some(contrast as f32) },
        gamma: if gamma < 0.0 { None } else { Some(gamma as f32) },
        outlines,
    })
}

/// [`ferro_headless_init`]: the light theme variant.
pub const FERRO_THEME_LIGHT: i32 = 0;
/// [`ferro_headless_init`]: the dark theme variant.
pub const FERRO_THEME_DARK: i32 = 1;
/// [`ferro_headless_init`]: the accent colour of the headless platform when `0` is given,
/// `0xFF0078D7` (ARGB).
pub const FERRO_HEADLESS_ACCENT: i64 = 0xFF00_78D7;

/// [`ferro_headless_pointer`], [`ferro_headless_touch`], [`ferro_headless_key`]: a button, a
/// contact or a key goes down.
pub const FERRO_HEADLESS_PRESS: i32 = 1;
/// [`ferro_headless_pointer`], [`ferro_headless_touch`]: the pointer or a contact moves.
pub const FERRO_HEADLESS_MOVE: i32 = 2;
/// [`ferro_headless_pointer`], [`ferro_headless_touch`], [`ferro_headless_key`]: a button, a
/// contact or a key goes up.
pub const FERRO_HEADLESS_RELEASE: i32 = 3;
/// [`ferro_headless_touch`]: a contact is cancelled (the platform took it away).
pub const FERRO_HEADLESS_CANCEL: i32 = 4;

/// Sets the framework up on the calling thread on the headless platform, for tests and for
/// rendering without a window server: makes it the UI thread ([`ferro_init`](crate::ferro_init)),
/// sets the application up with the Fluent theme in the variant `theme` ([`FERRO_THEME_LIGHT`] or
/// [`FERRO_THEME_DARK`]) and the accent colour `accent` (`0xAARRGGBB`; `0` is
/// [`FERRO_HEADLESS_ACCENT`]), and returns. No loop runs: the caller creates windows, shows them
/// ([`ferro_show`](crate::ferro_show)), runs the queued work ([`ferro_run_jobs`](crate::ferro_run_jobs)),
/// renders frames and advances the clock with the calls of the headless API.
///
/// Rendering is deterministic (docs/c-abi.md, section 37.2): the same steps give the same pixels
/// on every machine. Once per process, and not after [`ferro_app_run`](crate::ferro_app_run) or
/// [`ferro_app_init_hosted`](crate::ferro_app_init_hosted) ([`FERRO_INVALID_STATE`](crate::FERRO_INVALID_STATE)).
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_headless_init(theme: i32, accent: i64) -> FerroStatus {
    status(|| {
        if theme != FERRO_THEME_LIGHT && theme != FERRO_THEME_DARK {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{theme} is not a theme variant")));
        }
        if !(0..=0xFFFF_FFFF).contains(&accent) {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{accent:#x} is not a colour (0xAARRGGBB)")));
        }
        let accent = if accent == 0 { FERRO_HEADLESS_ACCENT } else { accent };
        thread::init()?;
        imp::init(theme, accent)
    })
}

/// Configures how the headless platform rasterises text (#2428): deterministic glyph outlines
/// (`outlines = 1`, the default) or Skia's glyph masks (`outlines = 0`), with surface text
/// `contrast` (`0.0` to `1.0`, or a negative value such as `-1.0` for Skia's surface default) and
/// `gamma` (`0.0` for sRGB up to below `4.0`, or a negative value such as `-1.0` for Skia's
/// surface default).
///
/// Called before [`ferro_headless_init`] (or before [`ferro_app_run`](crate::ferro_app_run) with
/// `FERROUI_HEADLESS=1`), the settings apply instead of the deterministic outline defaults; called
/// after headless setup on the UI thread, they take effect from the next rendered frame. Returns
/// [`FERRO_INVALID_ARGUMENT`] when `contrast` is non-finite or greater than `1.0`, `gamma` is
/// non-finite or `>= 4.0`, or `outlines` is neither `0` nor `1`. Any thread before init; UI thread
/// after init.
#[no_mangle]
pub extern "C" fn ferro_headless_set_text(contrast: f64, gamma: f64, outlines: i32) -> FerroStatus {
    status(|| {
        let config = parse_headless_text_args(contrast, gamma, outlines)?;
        {
            let mut slot = HEADLESS_TEXT
                .lock()
                .map_err(|_| Error::new(crate::FERRO_ERROR, "headless text config lock poisoned"))?;
            *slot = Some(config);
        }
        imp::apply_headless_text_if_active()
    })
}

/// A finite number, or [`FERRO_INVALID_ARGUMENT`].
fn finite(value: f64, what: &str) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Error::new(FERRO_INVALID_ARGUMENT, format!("the {what} is not a finite number")))
    }
}

/// Sets the size of the client area of the headless window `window` to `width` by `height` units
/// and its render scaling to `scale` (`1.0` is one pixel a unit; `2.0` a display of twice the
/// density), then lays it out. The next frame ([`ferro_headless_render`]) has
/// `ceil(width * scale)` by `ceil(height * scale)` pixels. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_headless_resize(window: FerroHandle, width: f64, height: f64, scale: f64) -> FerroStatus {
    status(|| {
        for (value, what) in [(width, "width"), (height, "height"), (scale, "scale")] {
            // `finite` refuses NaN, so the comparison is total.
            if finite(value, what)? <= 0.0 {
                return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("the {what} is not positive")));
            }
        }
        imp::resize(window, width, height, scale)
    })
}

/// Runs the queued work, lays the windows out and renders a frame of each headless window whose
/// content changed, then returns the number of the last frame of `window` (`1` for its first, raised
/// by every frame it renders; unchanged when nothing changed), or a negative status. The frame is
/// read with [`ferro_buffer_lock`](crate::ferro_buffer_lock) on the window, written as a PNG with
/// [`ferro_headless_png_write`] or compared with [`ferro_headless_compare`]. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_headless_render(window: FerroHandle) -> i64 {
    crate::error::status_or_value(|| imp::render(window))
}

/// Advances the clock of the headless application by `seconds` (`0` or more), then runs the queued
/// work and renders, as [`ferro_headless_render`] does for every window. The animations of the
/// framework, the runs of [`ferro_animation_start`](crate::ferro_animation_start) and the time of
/// input events follow this clock, which starts at `0` and moves only here: the same steps give the
/// same frames. Timers ([`ferro_timer_start`](crate::ferro_timer_start)) keep the time of the
/// machine. Only after [`ferro_headless_init`] ([`FERRO_INVALID_STATE`](crate::FERRO_INVALID_STATE)
/// under `FERROUI_HEADLESS=1`, whose loop keeps the time of the machine). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_headless_advance(seconds: f64) -> FerroStatus {
    status(|| {
        if finite(seconds, "time")? < 0.0 {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the time is negative"));
        }
        imp::advance(seconds)
    })
}

/// The time of the clock of [`ferro_headless_advance`] in seconds, or NaN with the failure
/// recorded ([`FERRO_INVALID_STATE`](crate::FERRO_INVALID_STATE) when the clock is not manual).
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_headless_time() -> f64 {
    guard(f64::NAN, || {
        imp::time().unwrap_or_else(|error| {
            error.record();
            f64::NAN
        })
    })
}

/// Simulates the mouse on the headless window `window` at `x`, `y` (units, in the client area):
/// [`FERRO_HEADLESS_PRESS`] or [`FERRO_HEADLESS_RELEASE`] of `button`
/// ([`FERRO_BUTTON_LEFT`](crate::FERRO_BUTTON_LEFT), `_RIGHT` or `_MIDDLE`), or
/// [`FERRO_HEADLESS_MOVE`] (`button` is `0`), with `modifiers` (`FERRO_MODIFIER_*`). The input
/// goes through the input of the window as the platform's does: hit testing, capture, click
/// counts, routed events. Runs the queued work and renders before and after. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_headless_pointer(
    window: FerroHandle,
    action: i32,
    x: f64,
    y: f64,
    button: i64,
    modifiers: i64,
) -> FerroStatus {
    status(|| {
        finite(x, "x")?;
        finite(y, "y")?;
        imp::pointer(window, action, x, y, button, modifiers)
    })
}

/// Simulates the wheel on the headless window `window` at `x`, `y`: `delta_x` and `delta_y` in
/// lines (a notch is `1`; positive scrolls up and left), with `modifiers`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_headless_wheel(
    window: FerroHandle,
    x: f64,
    y: f64,
    delta_x: f64,
    delta_y: f64,
    modifiers: i64,
) -> FerroStatus {
    status(|| {
        for (value, what) in [(x, "x"), (y, "y"), (delta_x, "delta"), (delta_y, "delta")] {
            finite(value, what)?;
        }
        imp::wheel(window, x, y, delta_x, delta_y, modifiers)
    })
}

/// Simulates a touch contact on the headless window `window`: [`FERRO_HEADLESS_PRESS`] begins
/// the contact `contact` (any number the caller picks; several at once are multi-touch) at `x`,
/// `y`, [`FERRO_HEADLESS_MOVE`] moves it, [`FERRO_HEADLESS_RELEASE`] lifts it there and
/// [`FERRO_HEADLESS_CANCEL`] cancels it. The handlers see a pointer of type
/// [`FERRO_POINTER_TOUCH`](crate::FERRO_POINTER_TOUCH) with an ID of its own per contact. A
/// contact that is not down is [`FERRO_NOT_FOUND`](crate::FERRO_NOT_FOUND), one that is down
/// already [`FERRO_INVALID_STATE`](crate::FERRO_INVALID_STATE). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_headless_touch(
    window: FerroHandle,
    action: i32,
    contact: i64,
    x: f64,
    y: f64,
    modifiers: i64,
) -> FerroStatus {
    status(|| {
        finite(x, "x")?;
        finite(y, "y")?;
        imp::touch(window, action, contact, x, y, modifiers)
    })
}

/// Simulates a key of a device on the headless window `window`: [`FERRO_HEADLESS_PRESS`] or
/// [`FERRO_HEADLESS_RELEASE`] of `key` (the value of `Key`, as
/// [`FERRO_EVENT_KEY`](crate::FERRO_EVENT_KEY) reads it) at `physical_key` (the value of
/// `PhysicalKey`, `0` for none), with `modifiers`, from `device`
/// ([`FERRO_KEY_DEVICE_KEYBOARD`](crate::FERRO_KEY_DEVICE_KEYBOARD), `_GAMEPAD` or `_REMOTE`: the
/// buttons of a gamepad and of a remote arrive as keys, and their arrows move the focus by
/// directional (XY) navigation). The key goes to the focused element, as the platform's does; text
/// is typed with [`ferro_headless_text`]. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_headless_key(
    window: FerroHandle,
    action: i32,
    key: i64,
    physical_key: i64,
    modifiers: i64,
    device: i64,
) -> FerroStatus {
    status(|| imp::key(window, action, key, physical_key, modifiers, device))
}

/// Simulates text typed on the headless window `window` (UTF-8, `length` bytes, as
/// [`ferro_set_str`](crate::ferro_set_str) takes text): a text input event to the focused element,
/// as a keyboard or an input method commits it. UI thread only.
///
/// # Safety
/// `text` points to `length` bytes, as for [`ferro_set_str`](crate::ferro_set_str).
#[no_mangle]
pub unsafe extern "C" fn ferro_headless_text(window: FerroHandle, text: *const c_char, length: i64) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` documents.
        let text = unsafe { crate::strings::borrowed(text, length) }?;
        imp::text(window, text)
    })
}

/// Writes the element of the headless window `window` that has the keyboard focus to `*focused`
/// (a handle with one reference counted), or `0` when nothing has it. UI thread only.
///
/// # Safety
/// `focused` points to a `FerroHandle`.
#[no_mangle]
pub unsafe extern "C" fn ferro_headless_focused(window: FerroHandle, focused: *mut FerroHandle) -> FerroStatus {
    status(|| {
        if focused.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "focused is NULL"));
        }
        let handle = imp::focused(window)?;
        // SAFETY: the caller passes a pointer to a `FerroHandle`.
        unsafe { focused.write(handle) };
        Ok(())
    })
}

/// Writes the accessibility tree of the headless window `window` as JSON (UTF-8) into `buffer`,
/// with a NUL at the end, and its length in bytes (without the NUL) into `*length` when `length`
/// is not `NULL`, as [`ferro_get_str`](crate::ferro_get_str) writes text: when it does not fit in
/// `capacity` bytes nothing is written to `buffer` and
/// [`FERRO_BUFFER_TOO_SMALL`](crate::FERRO_BUFFER_TOO_SMALL) is returned with the length written.
///
/// The tree is what a screen reader reads (the automation peers of the controls), one object per
/// element in the order of the tree: `role` (the control type), `name`, `id` (the automation ID),
/// `class`, `bounds` (`[x, y, width, height]` in the units of the window), `enabled`, `focusable`,
/// `focused`, and when the element has them `help`, `value`, `range` (`[minimum, value,
/// maximum]`), `toggle`, `expand`, `selected` and `children`. Keys come in this order, numbers with
/// at most two decimals and empty texts are left out, so two snapshots of the same state are the
/// same bytes and a golden snapshot is compared as text. UI thread only.
///
/// # Safety
/// `buffer` points to `capacity` bytes (or is `NULL` with a capacity of `0`); `length` is `NULL` or
/// points to an `int64_t`.
#[no_mangle]
pub unsafe extern "C" fn ferro_headless_accessibility(
    window: FerroHandle,
    buffer: *mut c_char,
    capacity: i64,
    length: *mut i64,
) -> FerroStatus {
    status(|| {
        let capacity =
            usize::try_from(capacity).map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "the capacity is negative"))?;
        if buffer.is_null() && capacity > 0 {
            return Err(Error::new(FERRO_NULL_POINTER, "the buffer is NULL"));
        }
        let json = imp::accessibility(window)?;
        // SAFETY: as the caller documents `buffer`, `capacity` and `length`.
        unsafe { write_text(&json, buffer, capacity, length) }
    })
}

/// Writes the pixels of `object` to the file at `path` (UTF-8, `length` bytes, as
/// [`ferro_set_str`](crate::ferro_set_str) takes text) as a PNG, replacing the file: a headless
/// window (its last frame, [`ferro_headless_render`]) or a bitmap (a capture of an element, a PNG
/// read, the difference of a comparison, any bitmap of [`ferro_bitmap_create`](crate::ferro_bitmap_create)).
/// Encoding is the one copy of the pixels; reading and comparing frames need none. The same pixels
/// give the same bytes. [`FERRO_ERROR`](crate::FERRO_ERROR) when the file cannot be written. UI
/// thread only.
///
/// # Safety
/// `path` points to `length` bytes, as for [`ferro_set_str`](crate::ferro_set_str).
#[no_mangle]
pub unsafe extern "C" fn ferro_headless_png_write(
    object: FerroHandle,
    path: *const c_char,
    length: i64,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` documents.
        let path = unsafe { crate::strings::borrowed(path, length) }?;
        if path.is_empty() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the path is empty"));
        }
        let bytes = imp::encode(object)?;
        std::fs::write(path, bytes).map_err(|error| Error::new(crate::FERRO_ERROR, format!("{path}: {error}")))
    })
}

/// Encodes the pixels of `object` (as [`ferro_headless_png_write`] takes it) as a PNG into `data`,
/// and writes its length in bytes into `*length` when `length` is not `NULL`. When it does not fit
/// in `capacity` bytes nothing is written to `data` and
/// [`FERRO_BUFFER_TOO_SMALL`](crate::FERRO_BUFFER_TOO_SMALL) is returned with the length written: a
/// caller asks for the length first with a `NULL` buffer and a capacity of `0`. UI thread only.
///
/// # Safety
/// `data` points to `capacity` bytes (or is `NULL` with a capacity of `0`); `length` is `NULL` or
/// points to an `int64_t`.
#[no_mangle]
pub unsafe extern "C" fn ferro_headless_png_encode(
    object: FerroHandle,
    data: *mut u8,
    capacity: i64,
    length: *mut i64,
) -> FerroStatus {
    status(|| {
        let capacity =
            usize::try_from(capacity).map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "the capacity is negative"))?;
        if data.is_null() && capacity > 0 {
            return Err(Error::new(FERRO_NULL_POINTER, "the buffer is NULL"));
        }
        let bytes = imp::encode(object)?;
        if !length.is_null() {
            // SAFETY: the caller passes NULL or a pointer to an `int64_t`.
            unsafe { length.write(bytes.len() as i64) };
        }
        if bytes.len() > capacity {
            return Err(Error::new(
                crate::FERRO_BUFFER_TOO_SMALL,
                format!("the PNG has {} bytes; the buffer has {capacity}", bytes.len()),
            ));
        }
        // SAFETY: the buffer has `capacity` bytes, and the PNG fits in them.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len()) };
        Ok(())
    })
}

/// A bitmap of the image in the file at `path` (PNG, or another format the renderer decodes): a
/// golden image to compare with ([`ferro_headless_compare`]). Its handle with one reference
/// counted, or `0` with the failure recorded ([`FERRO_ERROR`](crate::FERRO_ERROR) when the file
/// cannot be read or decoded). The bitmap is locked for reading without a copy. UI thread only.
///
/// # Safety
/// `path` points to `length` bytes, as for [`ferro_set_str`](crate::ferro_set_str).
#[no_mangle]
pub unsafe extern "C" fn ferro_headless_png_read(path: *const c_char, length: i64) -> FerroHandle {
    guard(0, || {
        // SAFETY: the caller passes a string as `ferro_set_str` documents.
        let read = unsafe { crate::strings::borrowed(path, length) }.and_then(imp::read_image);
        read.unwrap_or_else(|error| {
            error.record();
            0
        })
    })
}

/// Renders the element `element` of a headless window alone, at `scale` pixels a unit (`1.0` is
/// one), into a new bitmap of `ceil(width * scale)` by `ceil(height * scale)` pixels: its handle with
/// one reference counted, or `0` with the failure recorded
/// ([`FERRO_INVALID_STATE`](crate::FERRO_INVALID_STATE) for an element without a size). The window
/// is laid out first. The bitmap is read through the shared-buffer pattern without a copy,
/// compared, or written as a PNG. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_headless_capture(element: FerroHandle, scale: f64) -> FerroHandle {
    guard(0, || {
        let captured = if scale.is_finite() && scale > 0.0 {
            imp::capture(element, scale)
        } else {
            Err(Error::new(FERRO_INVALID_ARGUMENT, "the scale is not a positive number"))
        };
        captured.unwrap_or_else(|error| {
            error.record();
            0
        })
    })
}

/// Compares the pixels of `actual` and `expected` (headless windows, whose last frames are compared,
/// or bitmaps) in place, with no copy: returns the number of pixels whose colour differs by more
/// than `tolerance` (`0` to `255`) in a channel, so `0` is a match. `0` as the tolerance is an exact
/// comparison; a caller that accepts a few pixels compares the count with its own limit. When `diff`
/// is not `NULL`, a new bitmap of the same size is written to `*diff` (one reference counted): the
/// differing pixels in red over a faded copy of `actual`, for a report.
///
/// The pixels are compared as premultiplied RGBA, so a frame (BGRA) and a PNG read back (RGBA)
/// compare equal when their colours are; 32-bit formats only
/// ([`FERRO_NOT_SUPPORTED`](crate::FERRO_NOT_SUPPORTED) for another). Images of different sizes are
/// [`FERRO_INVALID_ARGUMENT`], with the sizes in [`ferro_last_error`](crate::ferro_last_error). A
/// negative status on a failure. UI thread only.
///
/// # Safety
/// `diff` is `NULL` or points to a `FerroHandle`.
#[no_mangle]
pub unsafe extern "C" fn ferro_headless_compare(
    actual: FerroHandle,
    expected: FerroHandle,
    tolerance: i32,
    diff: *mut FerroHandle,
) -> i64 {
    crate::error::status_or_value(|| {
        if !(0..=255).contains(&tolerance) {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("the tolerance {tolerance} is not 0 to 255")));
        }
        let (count, image) = imp::compare(actual, expected, tolerance as u8, !diff.is_null())?;
        if !diff.is_null() {
            // SAFETY: the caller passes NULL or a pointer to a `FerroHandle`.
            unsafe { diff.write(image) };
        }
        Ok(count)
    })
}

/// Writes `text` and a NUL to `buffer` as [`ferro_get_str`](crate::ferro_get_str) does.
///
/// # Safety
/// `buffer` points to `capacity` bytes; `length` is `NULL` or points to an `int64_t`.
unsafe fn write_text(text: &str, buffer: *mut c_char, capacity: usize, length: *mut i64) -> Result<()> {
    if !length.is_null() {
        // SAFETY: the caller passes NULL or a pointer to an `int64_t`.
        unsafe { length.write(text.len() as i64) };
    }
    if text.len() + 1 > capacity {
        return Err(Error::new(
            crate::FERRO_BUFFER_TOO_SMALL,
            format!("the text needs {} bytes with its NUL; the buffer has {capacity}", text.len() + 1),
        ));
    }
    // SAFETY: the buffer has `capacity` bytes, and the text and its NUL fit in them.
    unsafe {
        std::ptr::copy_nonoverlapping(text.as_ptr(), buffer.cast::<u8>(), text.len());
        buffer.add(text.len()).write(0);
    }
    Ok(())
}

/// The headless platform.
#[cfg(not(target_os = "android"))]
mod imp {
    use super::{
        FERRO_HEADLESS_CANCEL, FERRO_HEADLESS_MOVE, FERRO_HEADLESS_PRESS, FERRO_HEADLESS_RELEASE, FERRO_THEME_DARK,
    };
    use crate::buffers::{BufferProvider, FERRO_BUFFER_WRITE};
    use crate::error::{Error, Result};
    use crate::handles;
    use crate::{FerroHandle, FERRO_INVALID_ARGUMENT};
    use ferroui_base::input::{Key, KeyDeviceType, MouseButton, PhysicalKey, RawInputModifiers};
    use ferroui_base::media::imaging::{Bitmap, PngBitmapEncoderOptions, RenderTargetBitmap};
    #[cfg(feature = "headless")]
    use ferroui_base::media::{BaselinePixelAlignment, TextHintingMode, TextRenderingMode};
    use ferroui_base::media::{Color, FontManagerOptions};
    use ferroui_base::platform::{AlphaFormat, ILockedFramebuffer, PixelFormat, PixelFormats};
    use ferroui_base::platform::{
        DefaultPlatformSettings, IPlatformSettings, PlatformColorValues, PlatformThemeVariant,
    };
    use ferroui_base::styling::ThemeVariant;
    use ferroui_base::threading::{Dispatcher, DispatcherPriority};
    use ferroui_base::FerroLocator;
    use ferroui_base::{FerroObject, PixelSize, Visual};
    use ferroui_base::{Point, Ref, Vector};
    use ferroui_controls::automation::peers::ControlAutomationPeer;
    use ferroui_controls::{AppBuilder, Application};
    use ferroui_controls::{TopLevel, Window};
    use ferroui_fonts_inter::AppBuilderExtension;
    #[allow(unused_imports)]
    use ferroui_headless::{FerroHeadlessPlatform, FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions};
    use ferroui_headless::{HeadlessFrame, HeadlessWindowExtensions, IHeadlessTouchPointer};
    #[cfg(feature = "headless")]
    use ferroui_skia::{SkiaApplicationExtensions, TextRenderingOverride};
    #[cfg(all(
        not(feature = "headless"),
        any(feature = "headless-quartz", feature = "headless-quartz-metal"),
        target_os = "macos"
    ))]
    use ferroui_quartz::QuartzApplicationExtensions;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;
    use std::time::Duration;

    /// Resolves the headless text rendering settings from deterministic defaults, optional
    /// `FERROUI_TEXT_*` environment overrides, and any explicit [`ferro_headless_set_text`] call
    /// (#2428). Deterministic outlines (`contrast = 0.0`, `gamma = 1.0`, `outlines = true`) remain
    /// the default whenever neither environment variables nor [`ferro_headless_set_text`] override
    /// them.
    #[cfg(feature = "headless")]
    pub(crate) fn resolve_headless_text_settings(
        explicit: Option<super::HeadlessTextConfig>,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> (bool, TextRenderingOverride) {
        let mut outlines = true;
        let mut text_override = TextRenderingOverride {
            text_contrast: Some(0.0),
            text_gamma: Some(1.0),
            text_rendering_mode: Some(TextRenderingMode::Antialias),
            text_hinting_mode: Some(TextHintingMode::None),
            baseline_pixel_alignment: Some(BaselinePixelAlignment::Aligned),
        };

        let mut env_contrast_or_gamma = false;
        for key in ferroui_skia::TEXT_OVERRIDE_KEYS {
            let name = format!("{}{}", ferroui_skia::TEXT_OVERRIDE_ENV_PREFIX, key.to_ascii_uppercase());
            let Some(val) = lookup(&name).filter(|text| !text.trim().is_empty()) else {
                continue;
            };
            match text_override.set(key, &val) {
                Ok(()) => {
                    if *key == "contrast" || *key == "gamma" {
                        env_contrast_or_gamma = true;
                    }
                }
                Err(error) => {
                    eprintln!("ferroui-capi: {name}: {error} (headless text override left out)");
                }
            }
        }

        let env_outlines = lookup("FERROUI_TEXT_OUTLINES")
            .filter(|text| !text.trim().is_empty())
            .and_then(|val| match val.trim().to_ascii_lowercase().as_str() {
                "1" | "true" | "on" => Some(true),
                "0" | "false" | "off" => Some(false),
                _ => {
                    eprintln!("ferroui-capi: FERROUI_TEXT_OUTLINES: {val:?} is not on or off (left out)");
                    None
                }
            });
        if let Some(flag) = env_outlines {
            outlines = flag;
        } else if env_contrast_or_gamma {
            // Skia surface contrast/gamma only affect glyph masks, not outline paths.
            outlines = false;
        }

        if let Some(config) = explicit {
            text_override.text_contrast = config.contrast;
            text_override.text_gamma = config.gamma;
            outlines = config.outlines;
        }

        (outlines, text_override)
    }

    /// Applies the resolved headless text rendering settings to `ferroui-skia`.
    #[cfg(feature = "headless")]
    pub(crate) fn apply_headless_text_settings() {
        let explicit = super::HEADLESS_TEXT.lock().ok().and_then(|slot| *slot);
        let (outlines, text_override) = resolve_headless_text_settings(explicit, |name| std::env::var(name).ok());
        ferroui_skia::set_text_as_outlines(outlines);
        ferroui_skia::set_text_rendering_override(text_override);
    }

    #[cfg(not(feature = "headless"))]
    #[allow(dead_code)]
    pub(crate) fn apply_headless_text_settings() {}

    /// Applies updated headless text settings immediately if headless mode is already active on
    /// the UI thread.
    pub(super) fn apply_headless_text_if_active() -> Result<()> {
        if crate::thread::check().is_ok() && crate::app::is_headless() {
            apply_headless_text_settings();
        }
        Ok(())
    }

    /// The builder of a deterministic headless application (docs/c-abi.md, section 37.2): Skia on
    /// the CPU, the embedded Inter family as the default font, text drawn as outlines, unhinted,
    /// antialiased in grey with a fixed contrast and gamma (unless overridden by
    /// [`ferro_headless_set_text`] or `FERROUI_TEXT_*`), and the theme variant and accent given
    /// (`theme` is a checked `FERRO_THEME_*`, `accent` a checked `0xAARRGGBB`).
    pub(crate) fn deterministic_builder(builder: &AppBuilder, theme: i32, accent: i64) -> AppBuilder {
        // Text: the outlines of the glyphs filled by Skia, not the masks of the font scaler of the
        // system, and the same edging, hinting, contrast, gamma and baseline on every surface,
        // unless overridden by `ferro_headless_set_text` or `FERROUI_TEXT_*` (#2428).
        // The frames of headless windows go through the shared-buffer pattern (section 32.1).
        let _ = crate::buffers::register_provider(frames_of);
        apply_headless_text_settings();

        let dark = theme == FERRO_THEME_DARK;
        let colors = PlatformColorValues::new()
            .with_theme_variant(if dark { PlatformThemeVariant::Dark } else { PlatformThemeVariant::Light })
            .with_accent_color1(Color::from_uint32(accent as u32));
        #[cfg(feature = "headless")]
        let builder = builder
            .use_skia()
            .use_headless(FerroHeadlessPlatformOptions {
                use_headless_drawing: false,
                ..FerroHeadlessPlatformOptions::default()
            });
        #[cfg(all(not(feature = "headless"), feature = "headless-quartz-metal", target_os = "macos"))]
        let builder = {
            use ferroui_headless::{FerroHeadlessMetalExtensions, MetalFramePresentation};
            let presentation = if std::env::var("FERROUI_HEADLESS_NO_READBACK").is_ok_and(|v| v.trim() == "1") {
                MetalFramePresentation::Drawn
            } else {
                MetalFramePresentation::Kept
            };
            builder
                .use_headless_metal_with_presentation(
                    FerroHeadlessPlatformOptions {
                        use_headless_drawing: false,
                        ..FerroHeadlessPlatformOptions::default()
                    },
                    presentation,
                )
                .use_quartz()
        };
        #[cfg(all(
            not(feature = "headless"),
            not(feature = "headless-quartz-metal"),
            feature = "headless-quartz",
            target_os = "macos"
        ))]
        let builder = builder
            .use_headless(FerroHeadlessPlatformOptions {
                use_headless_drawing: false,
                ..FerroHeadlessPlatformOptions::default()
            })
            .use_quartz();
        #[cfg(all(
            not(feature = "headless"),
            not(all(any(feature = "headless-quartz", feature = "headless-quartz-metal"), target_os = "macos"))
        ))]
        let builder = builder.use_headless(FerroHeadlessPlatformOptions {
            use_headless_drawing: true,
            ..FerroHeadlessPlatformOptions::default()
        });
        let builder = builder
            .with_inter_font()
            .with(Rc::new(FontManagerOptions {
                default_family_name: Some("fonts:Inter#Inter".into()),
                ..FontManagerOptions::default()
            }));
        #[cfg(feature = "blood-theme")]
        let builder = if crate::app::blood_theme_requested().is_some() {
            use ferroui_themes_blood::BloodAppBuilderExtension;
            builder.with_blood_fonts()
        } else {
            builder
        };
        builder
            // The colours of the platform are the ones given, never the system's.
            .after_platform_services_setup(move |_| {
                let settings = Rc::new(DefaultPlatformSettings::new());
                settings.set_color_values(colors);
                let settings: Rc<dyn IPlatformSettings> = settings;
                FerroLocator::current_mutable().bind::<dyn IPlatformSettings>().to_constant(settings);
            })
            .after_setup(move |builder| {
                if let Some(application) = builder.instance() {
                    let variant = if dark { ThemeVariant::dark() } else { ThemeVariant::light() };
                    application.set_requested_theme_variant(Some(variant));
                }
            })
    }

    /// The top level of a handle, which must be an open window of the headless platform.
    fn window(handle: FerroHandle) -> Result<Ref<TopLevel>> {
        super::check_headless()?;
        let object = handles::get(handle)?;
        let top_level = object.cast::<TopLevel>().ok_or_else(|| {
            Error::new(crate::FERRO_TYPE_MISMATCH, format!("a {} is not a window", object.get_type().name()))
        })?;
        if !ferroui_headless::is_headless_window(&top_level) {
            return Err(Error::new(crate::FERRO_INVALID_STATE, "the window is closed"));
        }
        Ok(top_level)
    }

    /// The modifiers of the input calls (`FERRO_MODIFIER_*`, combined).
    fn modifiers(value: i64) -> Result<RawInputModifiers> {
        let all = crate::FERRO_MODIFIER_ALT
            | crate::FERRO_MODIFIER_CONTROL
            | crate::FERRO_MODIFIER_SHIFT
            | crate::FERRO_MODIFIER_META;
        if value & !all != 0 {
            return Err(Error::new(
                FERRO_INVALID_ARGUMENT,
                format!("{value:#x} is not a combination of FERRO_MODIFIER_*"),
            ));
        }
        Ok(RawInputModifiers::from_bits_truncate(value as i32))
    }

    /// Runs the queued work and renders until nothing is left to do (the work a frame queues, the
    /// frame that work changes), at most a few rounds.
    fn settle() {
        let dispatcher = Dispatcher::ui_thread();
        for _ in 0..4 {
            dispatcher.run_jobs(None);
            FerroHeadlessPlatform::force_render_timer_tick(1);
            if !dispatcher.has_jobs_with_priority(DispatcherPriority::SYSTEM_IDLE) {
                return;
            }
        }
        dispatcher.run_jobs(None);
    }

    pub(super) fn resize(handle: FerroHandle, width: f64, height: f64, scale: f64) -> Result<()> {
        let top_level = window(handle)?;
        if let Some(window) = top_level.cast::<Window>() {
            window.set_width(width);
            window.set_height(height);
        }
        HeadlessWindowExtensions::set_render_scaling(&*top_level, scale);
        top_level.update_layout();
        Ok(())
    }

    pub(super) fn render(handle: FerroHandle) -> Result<i64> {
        let top_level = window(handle)?;
        Dispatcher::ui_thread().run_jobs(None);
        top_level.update_layout();
        settle();
        Ok(ferroui_headless::last_frame_number(&top_level) as i64)
    }

    pub(super) fn advance(seconds: f64) -> Result<()> {
        super::check_headless()?;
        if FerroHeadlessPlatform::manual_time().is_none() {
            return Err(Error::new(
                crate::FERRO_INVALID_STATE,
                "the clock is the machine's: it is advanced after ferro_headless_init only",
            ));
        }
        FerroHeadlessPlatform::advance_time(Duration::from_secs_f64(seconds));
        settle();
        Ok(())
    }

    pub(super) fn time() -> Result<f64> {
        super::check_headless()?;
        FerroHeadlessPlatform::manual_time()
            .map(|time| time.as_secs_f64())
            .ok_or_else(|| Error::new(crate::FERRO_INVALID_STATE, "the clock is the machine's (FERROUI_HEADLESS=1)"))
    }

    fn mouse_button(button: i64) -> Result<MouseButton> {
        match button {
            crate::FERRO_BUTTON_LEFT => Ok(MouseButton::Left),
            crate::FERRO_BUTTON_RIGHT => Ok(MouseButton::Right),
            crate::FERRO_BUTTON_MIDDLE => Ok(MouseButton::Middle),
            _ => Err(Error::new(
                FERRO_INVALID_ARGUMENT,
                format!("{button} is not one of FERRO_BUTTON_LEFT, _RIGHT and _MIDDLE"),
            )),
        }
    }

    pub(super) fn pointer(handle: FerroHandle, action: i32, x: f64, y: f64, button: i64, modifiers: i64) -> Result<()> {
        let top_level = window(handle)?;
        let modifiers = self::modifiers(modifiers)?;
        let point = Point::new(x, y);
        match action {
            FERRO_HEADLESS_PRESS => top_level.mouse_down(point, mouse_button(button)?, modifiers),
            FERRO_HEADLESS_RELEASE => top_level.mouse_up(point, mouse_button(button)?, modifiers),
            FERRO_HEADLESS_MOVE if button == 0 => top_level.mouse_move(point, modifiers),
            FERRO_HEADLESS_MOVE => {
                return Err(Error::new(FERRO_INVALID_ARGUMENT, "a move takes no button (0)"));
            }
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{action} is not a pointer action"))),
        }
        Ok(())
    }

    pub(super) fn wheel(handle: FerroHandle, x: f64, y: f64, delta_x: f64, delta_y: f64, modifiers: i64) -> Result<()> {
        let top_level = window(handle)?;
        let modifiers = self::modifiers(modifiers)?;
        top_level.mouse_wheel(Point::new(x, y), Vector::new(delta_x, delta_y), modifiers);
        Ok(())
    }

    ferroui_base::ferro_thread_local! {
        /// The touch contacts that are down, by window and number.
        static CONTACTS: RefCell<HashMap<(usize, i64), Rc<dyn IHeadlessTouchPointer>>> = RefCell::new(HashMap::new());
    }

    pub(super) fn touch(handle: FerroHandle, action: i32, contact: i64, x: f64, y: f64, modifiers: i64) -> Result<()> {
        let top_level = window(handle)?;
        let modifiers = self::modifiers(modifiers)?;
        let key = (handles::address(&top_level), contact);
        let point = Point::new(x, y);
        let down = CONTACTS.with(|contacts| contacts.borrow().get(&key).cloned());
        match (action, down) {
            (FERRO_HEADLESS_PRESS, None) => {
                let pointer = top_level.touch_begin(point, modifiers);
                CONTACTS.with(|contacts| contacts.borrow_mut().insert(key, pointer));
            }
            (FERRO_HEADLESS_PRESS, Some(_)) => {
                return Err(Error::new(crate::FERRO_INVALID_STATE, format!("the contact {contact} is down already")));
            }
            (FERRO_HEADLESS_MOVE, Some(pointer)) => top_level.touch_move(&*pointer, point, modifiers),
            (FERRO_HEADLESS_RELEASE, Some(pointer)) => {
                CONTACTS.with(|contacts| contacts.borrow_mut().remove(&key));
                top_level.touch_end(&*pointer, point, modifiers);
            }
            (FERRO_HEADLESS_CANCEL, Some(pointer)) => {
                CONTACTS.with(|contacts| contacts.borrow_mut().remove(&key));
                pointer.dispose();
                settle();
            }
            (FERRO_HEADLESS_MOVE | FERRO_HEADLESS_RELEASE | FERRO_HEADLESS_CANCEL, None) => {
                return Err(Error::new(crate::FERRO_NOT_FOUND, format!("the contact {contact} is not down")));
            }
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{action} is not a touch action"))),
        }
        Ok(())
    }

    pub(super) fn key(
        handle: FerroHandle,
        action: i32,
        key: i64,
        physical_key: i64,
        modifiers: i64,
        device: i64,
    ) -> Result<()> {
        let top_level = window(handle)?;
        let modifiers = self::modifiers(modifiers)?;
        let down = match action {
            FERRO_HEADLESS_PRESS => true,
            FERRO_HEADLESS_RELEASE => false,
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{action} is not a key action"))),
        };
        let key = i32::try_from(key)
            .ok()
            .and_then(Key::from_value)
            .ok_or_else(|| Error::new(FERRO_INVALID_ARGUMENT, format!("{key} is not a value of Key")))?;
        let physical_key = i32::try_from(physical_key).ok().and_then(PhysicalKey::from_value).ok_or_else(|| {
            Error::new(FERRO_INVALID_ARGUMENT, format!("{physical_key} is not a value of PhysicalKey"))
        })?;
        let device = match device {
            crate::FERRO_KEY_DEVICE_KEYBOARD => KeyDeviceType::Keyboard,
            crate::FERRO_KEY_DEVICE_GAMEPAD => KeyDeviceType::Gamepad,
            crate::FERRO_KEY_DEVICE_REMOTE => KeyDeviceType::Remote,
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{device} is not a key device"))),
        };
        ferroui_headless::key_event(&top_level, down, key, modifiers, physical_key, None, device);
        Ok(())
    }

    pub(super) fn text(handle: FerroHandle, text: &str) -> Result<()> {
        let top_level = window(handle)?;
        top_level.key_text_input(text);
        Ok(())
    }

    pub(super) fn focused(handle: FerroHandle) -> Result<FerroHandle> {
        let top_level = window(handle)?;
        match top_level.focus_manager().get_focused_element() {
            Some(element) => handles::insert(element.upcast()),
            None => Ok(0),
        }
    }

    pub(super) fn accessibility(handle: FerroHandle) -> Result<String> {
        let top_level = window(handle)?;
        top_level.update_layout();
        let peer = ControlAutomationPeer::create_peer_for_element(&top_level);
        let mut json = String::new();
        super::accessibility::write_peer(&mut json, &peer);
        Ok(json)
    }

    /// The memory of the last frame of a headless window, shared with the frame (no copy).
    struct FrameMemory(HeadlessFrame);

    impl ILockedFramebuffer for FrameMemory {
        fn address(&self) -> *mut u8 {
            // Read only: the frame refuses locks that write.
            self.0.pixels().as_ptr().cast_mut()
        }

        fn with_data(&self, access: &mut dyn FnMut(&mut [u8])) {
            // The pixels are shared with the frame: a copy, whose changes are dropped.
            let mut copy = self.0.pixels().to_vec();
            access(&mut copy);
        }

        fn size(&self) -> PixelSize {
            self.0.size()
        }

        fn row_bytes(&self) -> i32 {
            self.0.row_bytes()
        }

        fn dpi(&self) -> Vector {
            Vector::new(96.0, 96.0)
        }

        fn format(&self) -> PixelFormat {
            self.0.format()
        }

        fn alpha_format(&self) -> AlphaFormat {
            AlphaFormat::Opaque
        }

        fn dispose(&self) {}
    }

    /// The frames of a headless window, for the shared-buffer pattern: read only, the generation is
    /// the number of the last frame.
    struct WindowFrames(Ref<TopLevel>);

    impl BufferProvider for WindowFrames {
        fn lock(&self, access: i32) -> Result<Rc<dyn ILockedFramebuffer>> {
            if access & FERRO_BUFFER_WRITE != 0 {
                return Err(Error::new(crate::FERRO_NOT_SUPPORTED, "the frame of a window is read only"));
            }
            let frame = ferroui_headless::last_frame(&self.0).ok_or_else(|| {
                Error::new(crate::FERRO_INVALID_STATE, "the window has rendered no frame: ferro_headless_render")
            })?;
            Ok(Rc::new(FrameMemory(frame)))
        }

        fn unlocked(&self, _written: bool) {}

        fn generation(&self) -> u64 {
            ferroui_headless::last_frame(&self.0).map_or(0, |frame| frame.number())
        }
    }

    fn frames_of(object: &Ref<FerroObject>) -> Option<Rc<dyn BufferProvider>> {
        let top_level = object.cast::<TopLevel>()?;
        if !ferroui_headless::is_headless_window(&top_level) {
            return None;
        }
        Some(Rc::new(WindowFrames(top_level)))
    }

    /// The pixels of an object as a PNG (one copy, into the encoder).
    pub(super) fn encode(handle: FerroHandle) -> Result<Vec<u8>> {
        crate::thread::check()?;
        let object = handles::get(handle)?;
        crate::buffers::read(&object, |memory| {
            let size = memory.size();
            let length = memory.row_bytes() as usize * size.height.max(0) as usize;
            // SAFETY: the memory of a lock has `row_bytes * height` bytes until it is disposed, after
            // this closure.
            let pixels = unsafe { std::slice::from_raw_parts(memory.address().cast_const(), length) };
            let bitmap = Bitmap::from_pixels(
                memory.format(),
                memory.alpha_format(),
                pixels,
                size,
                Vector::new(96.0, 96.0),
                memory.row_bytes(),
            );
            let mut bytes = Vec::new();
            bitmap
                .save(&mut bytes, &PngBitmapEncoderOptions::default().into())
                .map_err(|error| Error::new(crate::FERRO_ERROR, format!("the PNG encoder: {error}")))?;
            Ok(bytes)
        })
    }

    pub(super) fn read_image(path: &str) -> Result<FerroHandle> {
        crate::thread::check()?;
        if path.is_empty() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the path is empty"));
        }
        let bitmap =
            Bitmap::from_file(path).map_err(|error| Error::new(crate::FERRO_ERROR, format!("{path}: {error}")))?;
        crate::images::insert_fixed(bitmap)
    }

    pub(super) fn capture(handle: FerroHandle, scale: f64) -> Result<FerroHandle> {
        super::check_headless()?;
        let object = handles::get(handle)?;
        let visual = object.cast::<Visual>().ok_or_else(|| {
            Error::new(crate::FERRO_TYPE_MISMATCH, format!("a {} is not an element", object.get_type().name()))
        })?;
        if let Some(top_level) = TopLevel::get_top_level(Some(&*visual)) {
            top_level.update_layout();
        }
        let bounds = visual.bounds();
        let width = (bounds.width * scale).ceil();
        let height = (bounds.height * scale).ceil();
        if !(width >= 1.0 && height >= 1.0 && width <= 16384.0 && height <= 16384.0) {
            return Err(Error::new(
                crate::FERRO_INVALID_STATE,
                format!("the element is {width}x{height} pixels: 1 to 16384 each way are captured"),
            ));
        }
        let target =
            RenderTargetBitmap::with_dpi(PixelSize::new(width as i32, height as i32), Vector::new(96.0, 96.0) * scale);
        target.render(&visual);
        crate::images::insert_fixed(Bitmap::from_ref((*target).platform_impl()))
    }

    /// The order of the red, green, blue and alpha bytes of a pixel of a 32-bit format.
    fn channels(format: PixelFormat) -> Result<[usize; 4]> {
        if format == PixelFormats::RGBA8888 {
            Ok([0, 1, 2, 3])
        } else if format == PixelFormats::BGRA8888 {
            Ok([2, 1, 0, 3])
        } else {
            Err(Error::new(crate::FERRO_NOT_SUPPORTED, format!("{format} is compared: 32-bit RGBA or BGRA only")))
        }
    }

    /// A pixel as premultiplied RGBA.
    #[inline]
    fn premultiplied(pixel: &[u8], order: [usize; 4], alpha: AlphaFormat) -> [u8; 4] {
        let [r, g, b, a] = order.map(|index| pixel[index]);
        match alpha {
            AlphaFormat::Opaque => [r, g, b, 255],
            AlphaFormat::Premul => [r, g, b, a],
            AlphaFormat::Unpremul => {
                let scale = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
                [scale(r), scale(g), scale(b), a]
            }
        }
    }

    /// The rows of the memory of a lock.
    fn rows(memory: &dyn ILockedFramebuffer) -> (*const u8, usize, usize, usize) {
        let size = memory.size();
        (
            memory.address().cast_const(),
            memory.row_bytes() as usize,
            size.width.max(0) as usize,
            size.height.max(0) as usize,
        )
    }

    /// The result of comparing two locked framebuffers in place (#2042, #2368).
    pub(crate) struct PixelDiff {
        pub(crate) differing_pixels: i64,
        pub(crate) total_pixels: i64,
        pub(crate) bounds: [i32; 4],
        pub(crate) diff_image: FerroHandle,
    }

    type RawPixelDiff = (i64, i64, [i32; 4], Option<Vec<u8>>);

    /// Compares two memories in place: the count of differing pixels, total pixels, tight bounding
    /// box of differing pixels (`0, 0, 0, 0` when none differ), and the diff image when asked for.
    fn difference(
        actual: &dyn ILockedFramebuffer,
        expected: &dyn ILockedFramebuffer,
        tolerance: u8,
        image: bool,
    ) -> Result<RawPixelDiff> {
        if actual.size() != expected.size() {
            let (a, e) = (actual.size(), expected.size());
            return Err(Error::new(
                FERRO_INVALID_ARGUMENT,
                format!("the images differ in size: {}x{} and {}x{}", a.width, a.height, e.width, e.height),
            ));
        }
        let (a_order, e_order) = (channels(actual.format())?, channels(expected.format())?);
        let (a_alpha, e_alpha) = (actual.alpha_format(), expected.alpha_format());
        let (a_data, a_stride, width, height) = rows(actual);
        let (e_data, e_stride, _, _) = rows(expected);
        let total = (width as i64).saturating_mul(height as i64);
        // Rows of the same layout that are equal byte for byte are equal: one comparison of memory
        // a row, no work per pixel.
        let same_layout = a_order == e_order && a_alpha == e_alpha && a_alpha != AlphaFormat::Opaque;
        let mut count = 0i64;
        let mut min_x = usize::MAX;
        let mut min_y = usize::MAX;
        let mut max_x = 0usize;
        let mut max_y = 0usize;
        let mut out = image.then(|| vec![0u8; width * height * 4]);
        for y in 0..height {
            // SAFETY: each memory has `height` rows of `width` 4-byte pixels, `stride` bytes apart,
            // for as long as its lock holds, which outlives this call.
            let (a_row, e_row) = unsafe {
                (
                    std::slice::from_raw_parts(a_data.add(y * a_stride), width * 4),
                    std::slice::from_raw_parts(e_data.add(y * e_stride), width * 4),
                )
            };
            if out.is_none() && same_layout && a_row == e_row {
                continue;
            }
            for x in 0..width {
                let a = premultiplied(&a_row[x * 4..x * 4 + 4], a_order, a_alpha);
                let e = premultiplied(&e_row[x * 4..x * 4 + 4], e_order, e_alpha);
                let differs = a.iter().zip(e.iter()).any(|(a, e)| a.abs_diff(*e) > tolerance);
                if differs {
                    count += 1;
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
                if let Some(out) = out.as_mut() {
                    let pixel = &mut out[(y * width + x) * 4..(y * width + x) * 4 + 4];
                    if differs {
                        pixel.copy_from_slice(&[255, 0, 0, 255]);
                    } else {
                        // A light grey of the luminance of the actual pixel.
                        let luma = (u32::from(a[0]) * 77 + u32::from(a[1]) * 150 + u32::from(a[2]) * 29) >> 8;
                        let grey = (191 + luma / 4) as u8;
                        pixel.copy_from_slice(&[grey, grey, grey, 255]);
                    }
                }
            }
        }
        let bounds = if count == 0 {
            [0, 0, 0, 0]
        } else {
            [min_x as i32, min_y as i32, (max_x - min_x + 1) as i32, (max_y - min_y + 1) as i32]
        };
        Ok((count, total, bounds, out))
    }

    pub(super) fn compare(
        actual: FerroHandle,
        expected: FerroHandle,
        tolerance: u8,
        image: bool,
    ) -> Result<(i64, FerroHandle)> {
        crate::thread::check()?;
        let actual = handles::get(actual)?;
        let expected = handles::get(expected)?;
        let (count, pixels, size) = if handles::address(&actual) == handles::address(&expected) {
            crate::buffers::read(&actual, |memory| {
                difference(memory, memory, tolerance, image).map(|(count, _, _, pixels)| (count, pixels, memory.size()))
            })?
        } else {
            crate::buffers::read(&actual, |a| {
                crate::buffers::read(&expected, |e| {
                    difference(a, e, tolerance, image).map(|(count, _, _, pixels)| (count, pixels, a.size()))
                })
            })?
        };
        let handle = match pixels {
            Some(pixels) => crate::images::insert_fixed(Bitmap::from_pixels(
                PixelFormats::RGBA8888,
                AlphaFormat::Premul,
                &pixels,
                size,
                Vector::new(96.0, 96.0),
                size.width * 4,
            ))?,
            None => 0,
        };
        Ok((count, handle))
    }

    /// Compares a headless window's current rendered frame against a decoded reference bitmap in
    /// place without PNG encoding (#2368).
    pub(crate) fn compare_window(
        window: &Ref<Window>,
        reference: &Ref<FerroObject>,
        tolerance: u8,
        want_diff_image: bool,
    ) -> Result<PixelDiff> {
        if !window.is_visible() {
            return Err(Error::new(crate::FERRO_INVALID_STATE, "the window is not shown (ferro_show)"));
        }
        window.update_layout();
        let frame = window
            .capture_rendered_frame()
            .ok_or_else(|| Error::new(crate::FERRO_INVALID_STATE, "the window has rendered no frame"))?;
        let platform = frame.platform_impl().item();
        let actual_readable = platform
            .as_readable_bitmap()
            .ok_or_else(|| Error::new(crate::FERRO_NOT_SUPPORTED, "the headless frame cannot be locked for reading"))?;
        let actual_lock = actual_readable.lock();
        let size = actual_lock.size();
        let (differing_pixels, total_pixels, bounds, pixels) = crate::buffers::read(reference, |expected_lock| {
            difference(&*actual_lock, expected_lock, tolerance, want_diff_image)
        })?;
        let diff_image = match pixels {
            Some(pixels) => crate::images::insert_fixed(Bitmap::from_pixels(
                PixelFormats::RGBA8888,
                AlphaFormat::Premul,
                &pixels,
                size,
                Vector::new(96.0, 96.0),
                size.width * 4,
            ))?,
            None => 0,
        };
        Ok(PixelDiff { differing_pixels, total_pixels, bounds, diff_image })
    }

    /// `ferro_headless_init` on the UI thread: the host-driven mode on the headless platform, with
    /// the manual clock.
    pub(super) fn init(theme: i32, accent: i64) -> Result<()> {
        crate::app::begin_headless()?;
        // Before the platform starts its render timer: frames render when the test asks.
        FerroHeadlessPlatform::use_manual_time();
        let builder =
            deterministic_builder(&AppBuilder::configure::<Application>(), theme, accent).setup_without_starting();
        let Some(application) = builder.instance() else {
            crate::app::abort_hosted();
            return Err(Error::new(crate::FERRO_ERROR, "the application was not set up"));
        };
        #[cfg(feature = "blood-theme")]
        if let Some(variant) = crate::app::blood_theme_requested() {
            ferroui_themes_blood::install_blood_theme(&application, variant);
        } else {
            application.styles().add(crate::app::theme().as_style());
        }
        #[cfg(not(feature = "blood-theme"))]
        application.styles().add(crate::app::theme().as_style());
        Ok(())
    }
}

/// The accessibility tree as JSON ([`ferro_headless_accessibility`]).
#[cfg(not(target_os = "android"))]
mod accessibility {
    use ferroui_base::Ref;
    use ferroui_controls::automation::peers::AutomationPeer;
    use ferroui_controls::automation::provider::{
        IExpandCollapseProvider, IRangeValueProvider, ISelectionItemProvider, IToggleProvider, IValueProvider,
    };

    /// A number with at most two decimals, without a trailing zero; `null` when it is not finite.
    fn number(out: &mut String, value: f64) {
        if !value.is_finite() {
            out.push_str("null");
            return;
        }
        let rounded = (value * 100.0).round() / 100.0;
        // `-0` is `0`.
        let rounded = if rounded == 0.0 { 0.0 } else { rounded };
        out.push_str(&rounded.to_string());
    }

    /// A JSON string.
    fn string(out: &mut String, text: &str) {
        out.push('"');
        for c in text.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                c => out.push(c),
            }
        }
        out.push('"');
    }

    /// The writer of one object: a comma before every key but the first.
    struct Object<'a> {
        out: &'a mut String,
        first: bool,
    }

    impl Object<'_> {
        fn key(&mut self, key: &str) -> &mut String {
            if !self.first {
                self.out.push(',');
            }
            self.first = false;
            string(self.out, key);
            self.out.push(':');
            self.out
        }

        fn text(&mut self, key: &str, value: &str) {
            if !value.is_empty() {
                let out = self.key(key);
                string(out, value);
            }
        }

        fn boolean(&mut self, key: &str, value: bool) {
            self.key(key).push_str(if value { "true" } else { "false" });
        }

        fn numbers(&mut self, key: &str, values: &[f64]) {
            let out = self.key(key);
            out.push('[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                number(out, *value);
            }
            out.push(']');
        }
    }

    /// Writes `peer` and its children.
    pub(super) fn write_peer(out: &mut String, peer: &Ref<AutomationPeer>) {
        out.push('{');
        let mut object = Object { out, first: true };
        object.text("role", &format!("{:?}", peer.get_automation_control_type()));
        object.text("name", &peer.get_name());
        object.text("id", &peer.get_automation_id().unwrap_or_default());
        object.text("class", &peer.get_class_name());
        let bounds = peer.get_bounding_rectangle();
        object.numbers("bounds", &[bounds.x, bounds.y, bounds.width, bounds.height]);
        object.boolean("enabled", peer.is_enabled());
        object.boolean("focusable", peer.is_keyboard_focusable());
        object.boolean("focused", peer.has_keyboard_focus());
        object.text("help", &peer.get_help_text());
        if let Some(value) = peer.get_provider::<dyn IValueProvider>().and_then(|provider| provider.value()) {
            object.text("value", &value);
        }
        if let Some(range) = peer.get_provider::<dyn IRangeValueProvider>() {
            object.numbers("range", &[range.minimum(), range.value(), range.maximum()]);
        }
        if let Some(toggle) = peer.get_provider::<dyn IToggleProvider>() {
            object.text("toggle", &format!("{:?}", toggle.toggle_state()));
        }
        if let Some(expand) = peer.get_provider::<dyn IExpandCollapseProvider>() {
            object.text("expand", &format!("{:?}", expand.expand_collapse_state()));
        }
        if let Some(item) = peer.get_provider::<dyn ISelectionItemProvider>() {
            object.boolean("selected", item.is_selected());
        }
        let children = peer.get_children();
        if !children.is_empty() {
            let out = object.key("children");
            out.push('[');
            for (index, child) in children.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_peer(out, child);
            }
            out.push(']');
        }
        out.push('}');
    }
}

/// Android: the activity of the application owns the platform.
#[cfg(target_os = "android")]
mod imp {
    use crate::error::{Error, Result};
    use crate::FerroHandle;

    fn unsupported<T>() -> Result<T> {
        Err(Error::new(crate::FERRO_NOT_SUPPORTED, "the headless platform is not available on Android"))
    }

    pub(super) fn init(_theme: i32, _accent: i64) -> Result<()> {
        unsupported()
    }

    pub(super) fn apply_headless_text_if_active() -> Result<()> {
        Ok(())
    }

    pub(super) fn resize(_: FerroHandle, _: f64, _: f64, _: f64) -> Result<()> {
        unsupported()
    }

    pub(super) fn render(_: FerroHandle) -> Result<i64> {
        unsupported()
    }

    pub(super) fn advance(_: f64) -> Result<()> {
        unsupported()
    }

    pub(super) fn time() -> Result<f64> {
        unsupported()
    }

    pub(super) fn pointer(_: FerroHandle, _: i32, _: f64, _: f64, _: i64, _: i64) -> Result<()> {
        unsupported()
    }

    pub(super) fn wheel(_: FerroHandle, _: f64, _: f64, _: f64, _: f64, _: i64) -> Result<()> {
        unsupported()
    }

    pub(super) fn touch(_: FerroHandle, _: i32, _: i64, _: f64, _: f64, _: i64) -> Result<()> {
        unsupported()
    }

    pub(super) fn key(_: FerroHandle, _: i32, _: i64, _: i64, _: i64, _: i64) -> Result<()> {
        unsupported()
    }

    pub(super) fn text(_: FerroHandle, _: &str) -> Result<()> {
        unsupported()
    }

    pub(super) fn focused(_: FerroHandle) -> Result<FerroHandle> {
        unsupported()
    }

    pub(super) fn accessibility(_: FerroHandle) -> Result<String> {
        unsupported()
    }

    pub(super) fn encode(_: FerroHandle) -> Result<Vec<u8>> {
        unsupported()
    }

    pub(super) fn read_image(_: &str) -> Result<FerroHandle> {
        unsupported()
    }

    pub(super) fn capture(_: FerroHandle, _: f64) -> Result<FerroHandle> {
        unsupported()
    }

    pub(super) fn compare(_: FerroHandle, _: FerroHandle, _: u8, _: bool) -> Result<(i64, FerroHandle)> {
        unsupported()
    }

    #[allow(dead_code)]
    pub(crate) struct PixelDiff {
        pub(crate) differing_pixels: i64,
        pub(crate) total_pixels: i64,
        pub(crate) bounds: [i32; 4],
        pub(crate) diff_image: FerroHandle,
    }

    #[allow(dead_code)]
    pub(crate) fn compare_window(
        _: &ferroui_base::Ref<ferroui_controls::Window>,
        _: &ferroui_base::Ref<ferroui_base::FerroObject>,
        _: u8,
        _: bool,
    ) -> Result<PixelDiff> {
        unsupported()
    }
}

/// The checks of the calls that need the headless mode.
#[cfg_attr(target_os = "android", allow(dead_code))]
pub(crate) fn check_headless() -> Result<()> {
    thread::check()?;
    if !crate::app::is_headless() {
        return Err(Error::new(
            crate::FERRO_INVALID_STATE,
            "the application is not headless: call ferro_headless_init (or run with FERROUI_HEADLESS=1)",
        ));
    }
    Ok(())
}

#[cfg(all(test, feature = "headless", not(target_os = "android")))]
mod text_config_tests {
    use super::imp::resolve_headless_text_settings;
    use super::{parse_headless_text_args, HeadlessTextConfig};
    use crate::FERRO_INVALID_ARGUMENT;
    use std::collections::HashMap;

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |name| map.get(name).cloned()
    }

    #[test]
    fn parse_args_accepts_explicit_and_skia_default_sentinels() {
        assert_eq!(
            parse_headless_text_args(-1.0, -1.0, 0).unwrap(),
            HeadlessTextConfig { contrast: None, gamma: None, outlines: false }
        );
        assert_eq!(
            parse_headless_text_args(0.5, 0.0, 0).unwrap(),
            HeadlessTextConfig { contrast: Some(0.5), gamma: Some(0.0), outlines: false }
        );
        assert_eq!(
            parse_headless_text_args(0.0, 1.0, 1).unwrap(),
            HeadlessTextConfig { contrast: Some(0.0), gamma: Some(1.0), outlines: true }
        );
    }

    #[test]
    fn parse_args_rejects_invalid_values() {
        assert_eq!(parse_headless_text_args(f64::NAN, 1.0, 0).unwrap_err().code, FERRO_INVALID_ARGUMENT);
        assert_eq!(parse_headless_text_args(1.1, 1.0, 0).unwrap_err().code, FERRO_INVALID_ARGUMENT);
        assert_eq!(parse_headless_text_args(0.5, 4.0, 0).unwrap_err().code, FERRO_INVALID_ARGUMENT);
        assert_eq!(parse_headless_text_args(0.5, f64::INFINITY, 0).unwrap_err().code, FERRO_INVALID_ARGUMENT);
        assert_eq!(parse_headless_text_args(0.5, 1.0, 2).unwrap_err().code, FERRO_INVALID_ARGUMENT);
    }

    #[test]
    fn resolve_keeps_deterministic_outlines_by_default() {
        let (outlines, over) = resolve_headless_text_settings(None, lookup(&[]));
        assert!(outlines);
        assert_eq!(over.text_contrast, Some(0.0));
        assert_eq!(over.text_gamma, Some(1.0));
    }

    #[test]
    fn env_contrast_and_gamma_override_defaults_and_enable_glyph_masks() {
        let (outlines, over) =
            resolve_headless_text_settings(None, lookup(&[("FERROUI_TEXT_CONTRAST", "0.5"), ("FERROUI_TEXT_GAMMA", "srgb")]));
        assert!(!outlines);
        assert_eq!(over.text_contrast, Some(0.5));
        assert_eq!(over.text_gamma, Some(0.0));

        let (outlines_def, over_def) = resolve_headless_text_settings(
            None,
            lookup(&[("FERROUI_TEXT_CONTRAST", "default"), ("FERROUI_TEXT_GAMMA", "default")]),
        );
        assert!(!outlines_def);
        assert_eq!(over_def.text_contrast, None);
        assert_eq!(over_def.text_gamma, None);

        let (outlines_explicit, _) = resolve_headless_text_settings(
            None,
            lookup(&[("FERROUI_TEXT_CONTRAST", "0.5"), ("FERROUI_TEXT_OUTLINES", "1")]),
        );
        assert!(outlines_explicit);
    }

    #[test]
    fn explicit_capi_config_takes_precedence_over_env() {
        let cfg = HeadlessTextConfig { contrast: None, gamma: None, outlines: false };
        let (outlines, over) = resolve_headless_text_settings(
            Some(cfg),
            lookup(&[("FERROUI_TEXT_CONTRAST", "0.2"), ("FERROUI_TEXT_OUTLINES", "1")]),
        );
        assert!(!outlines);
        assert_eq!(over.text_contrast, None);
        assert_eq!(over.text_gamma, None);
    }
}
