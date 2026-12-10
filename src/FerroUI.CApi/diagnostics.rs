//! Diagnostics and logging (#2079, docs/c-abi.md, section 25).
//!
//! - **A log sink**: the framework's log records (level, area, message) reach a C function, from
//!   a level up ([`ferro_log_set_sink`]).
//! - **Where a failure was detected** ([`ferro_last_error_location`]), beside the code and the
//!   message of the last failure, in a library built with the feature `error-locations`.
//! - **DevTools** of a window ([`ferro_devtools_attach`]), in a library built with the feature
//!   `devtools`.
//! - **Performance counters** the framework keeps: the layout passes of a window and the time of
//!   the last one, and the debug overlays of its renderer (frames per second, dirty rectangles,
//!   layout and render time graphs).

use crate::error::{status, Error, Result};
use crate::transfer::top_level_of;
use crate::{thread, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_NULL_POINTER};
use ferroui_base::logging::{ILogSink, LogEventLevel, Logger};
use ferroui_base::rendering::RendererDebugOverlays;
use std::any::Any;
use std::ffi::{c_char, CString};
use std::fmt::{Display, Write as _};
use std::sync::{Arc, Mutex, PoisonError};

/// The function of a log sink ([`ferro_log_set_sink`]): called with its token, the level of the
/// record (`0` verbose to `5` fatal), the area (`Layout`, `Binding`, `Visual`, ...) and the message,
/// both NUL-terminated and borrowed for the call. It is called on the thread that logs, which may
/// be any thread. The result is ignored.
pub type FerroLogFn =
    Option<unsafe extern "C" fn(token: i64, level: i64, area: *const c_char, message: *const c_char) -> i64>;

/// [`ferro_log_set_sink`]: every record.
pub const FERRO_LOG_VERBOSE: i64 = 0;
/// Records for debugging.
pub const FERRO_LOG_DEBUG: i64 = 1;
/// Information.
pub const FERRO_LOG_INFORMATION: i64 = 2;
/// Warnings: something the application should look at (a binding that failed).
pub const FERRO_LOG_WARNING: i64 = 3;
/// Errors.
pub const FERRO_LOG_ERROR: i64 = 4;
/// Failures the framework cannot go on after.
pub const FERRO_LOG_FATAL: i64 = 5;

/// [`ferro_diagnostics_set_overlays`]: a frames-per-second counter.
pub const FERRO_OVERLAY_FPS: i64 = 1;
/// The rectangles drawn again in each frame.
pub const FERRO_OVERLAY_DIRTY_RECTS: i64 = 2;
/// A graph of the time of the layout passes.
pub const FERRO_OVERLAY_LAYOUT_TIME: i64 = 4;
/// A graph of the time of the render passes.
pub const FERRO_OVERLAY_RENDER_TIME: i64 = 8;

fn level_of(level: i64) -> Result<LogEventLevel> {
    Ok(match level {
        FERRO_LOG_VERBOSE => LogEventLevel::Verbose,
        FERRO_LOG_DEBUG => LogEventLevel::Debug,
        FERRO_LOG_INFORMATION => LogEventLevel::Information,
        FERRO_LOG_WARNING => LogEventLevel::Warning,
        FERRO_LOG_ERROR => LogEventLevel::Error,
        FERRO_LOG_FATAL => LogEventLevel::Fatal,
        _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{level} is not a log level (0 to 5)"))),
    })
}

/// A sink that hands the records of the framework to a C function.
struct ForeignSink {
    function: unsafe extern "C" fn(i64, i64, *const c_char, *const c_char) -> i64,
    token: i64,
    minimum: LogEventLevel,
    /// The sink that was set before, which keeps receiving the records.
    previous: Option<Arc<dyn ILogSink + Send + Sync>>,
}

/// A message template with its `{Placeholders}` replaced by `values`, in order.
pub(crate) fn render(template: &str, values: &[&dyn Display]) -> String {
    let mut message = String::with_capacity(template.len());
    let mut values = values.iter();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}') else { break };
        message.push_str(&rest[..start]);
        match values.next() {
            Some(value) => {
                let _ = write!(message, "{value}");
            }
            None => message.push_str(&rest[start..start + end + 1]),
        }
        rest = &rest[start + end + 1..];
    }
    message.push_str(rest);
    message
}

impl ForeignSink {
    fn send(&self, level: LogEventLevel, area: &str, message: &str) {
        let area = CString::new(area.replace('\0', "")).unwrap_or_default();
        let message = CString::new(message.replace('\0', "")).unwrap_or_default();
        // SAFETY: the caller gave a function of the `FerroLogFn` signature; the strings live for the
        // call.
        unsafe { (self.function)(self.token, level as i64, area.as_ptr(), message.as_ptr()) };
    }
}

impl ILogSink for ForeignSink {
    fn is_enabled(&self, level: LogEventLevel, area: &str) -> bool {
        level >= self.minimum || self.previous.as_ref().is_some_and(|previous| previous.is_enabled(level, area))
    }

    fn log(&self, level: LogEventLevel, area: &str, source: Option<&dyn Any>, message_template: &str) {
        if level >= self.minimum {
            self.send(level, area, message_template);
        }
        if let Some(previous) = &self.previous {
            if previous.is_enabled(level, area) {
                previous.log(level, area, source, message_template);
            }
        }
    }

    fn log_with_values(
        &self,
        level: LogEventLevel,
        area: &str,
        source: Option<&dyn Any>,
        message_template: &str,
        property_values: &[&dyn Display],
    ) {
        if level >= self.minimum {
            self.send(level, area, &render(message_template, property_values));
        }
        if let Some(previous) = &self.previous {
            if previous.is_enabled(level, area) {
                previous.log_with_values(level, area, source, message_template, property_values);
            }
        }
    }
}

/// The sink this module set, to take it out again ([`ferro_log_set_sink`] with `NULL`).
static INSTALLED: Mutex<Option<Arc<ForeignSink>>> = Mutex::new(None);

/// Sends the log records of the framework from `minimum_level` up (`FERRO_LOG_VERBOSE` to
/// `FERRO_LOG_FATAL`) to `function(token, level, area, message)` (see [`FerroLogFn`]); a sink the
/// application set before keeps receiving them. A second call replaces the function; `NULL` takes
/// it out. Records are logged on any thread, so the function is called on any thread. Any thread.
#[no_mangle]
pub extern "C" fn ferro_log_set_sink(function: FerroLogFn, token: i64, minimum_level: i64) -> FerroStatus {
    status(|| {
        let minimum = level_of(minimum_level)?;
        let mut installed = INSTALLED.lock().unwrap_or_else(PoisonError::into_inner);
        // The sink before ours: the current one, unless it is ours, then the one ours forwards to.
        let current = Logger::sink();
        let previous = match (&*installed, current) {
            (Some(ours), Some(current))
                if std::ptr::addr_eq(Arc::as_ptr(&current), Arc::as_ptr(ours) as *const ForeignSink) =>
            {
                ours.previous.clone()
            }
            (_, current) => current,
        };
        match function {
            Some(function) => {
                let sink = Arc::new(ForeignSink { function, token, minimum, previous });
                *installed = Some(sink.clone());
                Logger::set_sink(Some(sink));
            }
            None => {
                *installed = None;
                Logger::set_sink(previous);
            }
        }
        Ok(())
    })
}

/// Where the library detected the last failure of the calling thread: the file and line of the
/// check in the sources of the library (`values.rs:52`), beside its code
/// ([`ferro_last_error_code`](crate::ferro_last_error_code)) and message
/// ([`ferro_last_error`](crate::ferro_last_error)). NUL-terminated, valid until the next failure on
/// the thread. An empty string in a library built without the feature `error-locations` (which
/// costs nothing then), and for a failure that was a panic. Any thread.
#[no_mangle]
pub extern "C" fn ferro_last_error_location() -> *const c_char {
    crate::error::last_location()
}

/// Attaches the developer tools to the window of `element`: they open on `gesture` (UTF-8, `length`
/// bytes, negative for NUL-terminated: `F12`, `Ctrl+Shift+D`; `NULL` with `0` for `F12`) and show
/// the logical and visual trees, the properties and their value sources, the routed events and the
/// layout. [`crate::FERRO_NOT_SUPPORTED`] in a library built without the feature `devtools`. UI
/// thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_devtools_attach(
    element: FerroHandle,
    gesture: *const c_char,
    length: i64,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` takes it.
        let gesture = unsafe { crate::strings::borrowed(gesture, length) }?;
        thread::check()?;
        let top_level = top_level_of(element)?;
        attach_devtools(&top_level, if gesture.is_empty() { "F12" } else { gesture })
    })
}

#[cfg(feature = "devtools")]
fn attach_devtools(top_level: &ferroui_controls::TopLevel, gesture: &str) -> Result<()> {
    use ferroui_diagnostics::diagnostics::DevTools;
    let gesture = ferroui_base::input::KeyGesture::parse(gesture)
        .map_err(|error| Error::new(FERRO_INVALID_ARGUMENT, format!("'{gesture}' is not a key gesture: {error}")))?;
    // Attached for the life of the window: the handler holds the window weakly.
    let _ = DevTools::attach_with_gesture(top_level, gesture);
    Ok(())
}

#[cfg(not(feature = "devtools"))]
fn attach_devtools(_top_level: &ferroui_controls::TopLevel, _gesture: &str) -> Result<()> {
    Err(Error::new(
        crate::FERRO_NOT_SUPPORTED,
        "the library was built without the developer tools (the feature `devtools`)",
    ))
}

/// Writes the layout passes the window of `element` has run to `*passes` and the time of the last
/// one in milliseconds to `*last_ms`. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_diagnostics_layout(
    element: FerroHandle,
    passes: *mut i64,
    last_ms: *mut f64,
) -> FerroStatus {
    status(|| {
        if passes.is_null() || last_ms.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "a result pointer is NULL"));
        }
        thread::check()?;
        let timing = top_level_of(element)?.renderer_diagnostics().last_layout_pass_timing();
        // SAFETY: the caller passes pointers to an `int64_t` and a `double`.
        unsafe {
            passes.write(i64::from(timing.pass_counter));
            last_ms.write(timing.elapsed.as_secs_f64() * 1000.0);
        }
        Ok(())
    })
}

/// Sets the debug overlays the renderer of the window of `element` draws: `FERRO_OVERLAY_FPS`,
/// `FERRO_OVERLAY_DIRTY_RECTS`, `FERRO_OVERLAY_LAYOUT_TIME`, `FERRO_OVERLAY_RENDER_TIME`, combined
/// (`0`: none). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_diagnostics_set_overlays(element: FerroHandle, overlays: i64) -> FerroStatus {
    status(|| {
        let overlays = i32::try_from(overlays).ok().and_then(RendererDebugOverlays::from_bits).ok_or_else(|| {
            Error::new(FERRO_INVALID_ARGUMENT, format!("{overlays} is not a set of FERRO_OVERLAY_* flags"))
        })?;
        thread::check()?;
        top_level_of(element)?.renderer_diagnostics().set_debug_overlays(overlays);
        Ok(())
    })
}

/// The debug overlays the renderer of the window of `element` draws, or a negative status. UI
/// thread only.
#[no_mangle]
pub extern "C" fn ferro_diagnostics_overlays(element: FerroHandle) -> i64 {
    crate::error::status_or_value(|| {
        thread::check()?;
        Ok(i64::from(top_level_of(element)?.renderer_diagnostics().debug_overlays().bits()))
    })
}
