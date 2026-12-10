//! Diagnostics and logging (#2079): the log sink with its level filter and the sink it keeps, the
//! rendering of message templates, the location of a failure, and the checks of the calls of a
//! window.

use super::support::*;
use crate::*;
use ferroui_base::logging::{ILogSink, LogEventLevel, Logger};
use std::ffi::{c_char, CStr};
use std::fmt::Display;
use std::sync::Mutex;

/// The records of the area of these tests the sink received: other tests may log meanwhile.
static RECORDS: Mutex<Vec<(i64, i64, String)>> = Mutex::new(Vec::new());
/// The tests that set the process-wide sink: one at a time.
static SINK_TESTS: Mutex<()> = Mutex::new(());

unsafe extern "C" fn on_log(token: i64, level: i64, area: *const c_char, message: *const c_char) -> i64 {
    // SAFETY: NUL-terminated strings borrowed for the call.
    let (area, message) = unsafe { (CStr::from_ptr(area), CStr::from_ptr(message)) };
    if area.to_bytes() == b"CApiTest" {
        RECORDS.lock().unwrap().push((token, level, message.to_string_lossy().into_owned()));
    }
    0
}

fn log(level: LogEventLevel, template: &str, values: &[&dyn Display]) {
    let sink = Logger::sink().expect("a sink is set");
    if sink.is_enabled(level, "CApiTest") {
        sink.log_with_values(level, "CApiTest", None, template, values);
    }
}

#[test]
fn the_log_sink_receives_records_from_its_level_up() {
    let _serial = SINK_TESTS.lock().unwrap_or_else(|error| error.into_inner());
    RECORDS.lock().unwrap().clear();
    let before = Logger::sink();
    assert_eq!(ferro_log_set_sink(Some(on_log), 7, FERRO_LOG_WARNING), FERRO_OK, "{}", last_error());
    log(LogEventLevel::Information, "not sent", &[]);
    log(LogEventLevel::Warning, "Binding to {Path} failed: {Reason}", &[&"Text", &42]);
    log(LogEventLevel::Error, "no {Placeholder} value", &[]);
    assert_eq!(
        *RECORDS.lock().unwrap(),
        [
            (7, FERRO_LOG_WARNING, "Binding to Text failed: 42".to_string()),
            (7, FERRO_LOG_ERROR, "no {Placeholder} value".to_string())
        ]
    );
    // Replaced, then taken out: the sink of before is back.
    assert_eq!(ferro_log_set_sink(Some(on_log), 8, FERRO_LOG_VERBOSE), FERRO_OK);
    log(LogEventLevel::Debug, "debug", &[]);
    assert_eq!(RECORDS.lock().unwrap().last(), Some(&(8, FERRO_LOG_DEBUG, "debug".to_string())));
    assert_eq!(ferro_log_set_sink(None, 0, FERRO_LOG_VERBOSE), FERRO_OK);
    assert_eq!(Logger::sink().is_some(), before.is_some());
    assert_eq!(ferro_log_set_sink(Some(on_log), 0, 9), FERRO_INVALID_ARGUMENT);
}

#[test]
fn message_templates_are_rendered_in_order() {
    let render = crate::diagnostics::render;
    assert_eq!(render("{A} and {B}", &[&1, &"two"]), "1 and two");
    assert_eq!(render("{A} and {B}", &[&1]), "1 and {B}");
    assert_eq!(render("no placeholders", &[&1]), "no placeholders");
    assert_eq!(render("open { brace", &[&1]), "open { brace");
}

#[test]
fn the_location_of_a_failure_is_given_with_the_feature() {
    ui(|| {
        assert_eq!(ferro_release(0), FERRO_BAD_HANDLE);
        // SAFETY: never NULL, NUL-terminated.
        let location = unsafe { CStr::from_ptr(ferro_last_error_location()) }.to_string_lossy().into_owned();
        if cfg!(feature = "error-locations") {
            assert!(location.contains(".rs:") && !location.contains('/'), "{location}");
        } else {
            assert_eq!(location, "");
        }
        ferro_clear_error();
        // SAFETY: as above.
        assert_eq!(unsafe { CStr::from_ptr(ferro_last_error_location()) }.to_bytes(), b"");
    });
}

#[test]
fn window_diagnostics_need_a_window() {
    ui(|| {
        let button = create("Button");
        let (mut passes, mut last) = (0i64, 0.0f64);
        // SAFETY: pointers to locals; a NUL-terminated literal.
        unsafe {
            assert_eq!(ferro_diagnostics_layout(button, &mut passes, &mut last), FERRO_INVALID_STATE);
            assert_eq!(ferro_diagnostics_layout(button, std::ptr::null_mut(), &mut last), FERRO_NULL_POINTER);
            assert_eq!(ferro_devtools_attach(button, c"F12".as_ptr(), -1), FERRO_INVALID_STATE);
        }
        assert_eq!(ferro_diagnostics_set_overlays(button, FERRO_OVERLAY_FPS), FERRO_INVALID_STATE);
        assert_eq!(ferro_diagnostics_set_overlays(button, 64), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_diagnostics_overlays(button), i64::from(FERRO_INVALID_STATE));
        assert_eq!(ferro_release(button), FERRO_OK);
    });
}
