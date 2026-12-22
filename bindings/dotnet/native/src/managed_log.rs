//! What FerroUI logs, given to the sink of an application (`Avalonia.Logging.Logger.Sink`).

use crate::managed::for_call;
use ferroui_base::logging::{ILogSink, LogEventLevel, Logger};
use ferroui_base::FerroObject;
use std::any::Any;
use std::fmt::{Display, Write};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, OnceLock};

/// What .NET does with an event of the log. Any thread.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LogCalls {
    /// Whether the sink takes an event: its level and its area.
    pub takes: unsafe extern "C" fn(i32, *const u8, usize) -> bool,
    /// An event the sink takes: its level and its area, the object it is from, null for one .NET has no object for, its template, and the texts of its
    /// values one after the other with a 0 between two, null for an event without values.
    pub log: unsafe extern "C" fn(i32, *const u8, usize, *const FerroObject, *const u8, usize, *const u8, usize),
}

static CALLS: OnceLock<LogCalls> = OnceLock::new();
/// The level below which the sink takes nothing.
static LEAST: AtomicI32 = AtomicI32::new(0);

/// The sink of FerroUI while .NET has one.
struct NetSink(LogCalls);

impl NetSink {
    fn give(&self, level: LogEventLevel, area: &str, source: Option<&dyn Any>, template: &str, values: Option<&str>) {
        let source = source.and_then(<dyn Any>::downcast_ref::<FerroObject>).map_or(std::ptr::null(), std::ptr::from_ref);
        let (values, length) = values.map_or((std::ptr::null(), 0), |values| (values.as_ptr(), values.len()));
        // SAFETY: .NET gave the function, which takes what lies here while it is called.
        unsafe { (self.0.log)(level as i32, area.as_ptr(), area.len(), source, template.as_ptr(), template.len(), values, length) };
    }
}

impl ILogSink for NetSink {
    fn is_enabled(&self, level: LogEventLevel, area: &str) -> bool {
        // SAFETY: as in `give`.
        level as i32 >= LEAST.load(Ordering::Relaxed) && unsafe { (self.0.takes)(level as i32, area.as_ptr(), area.len()) }
    }

    fn log(&self, level: LogEventLevel, area: &str, source: Option<&dyn Any>, message_template: &str) {
        self.give(level, area, source, message_template, None);
    }

    fn log_with_values(&self, level: LogEventLevel, area: &str, source: Option<&dyn Any>, message_template: &str, property_values: &[&dyn Display]) {
        let mut values = String::new();
        for (at, value) in property_values.iter().enumerate() {
            if at > 0 {
                values.push('\0');
            }
            let _ = write!(values, "{value}");
        }
        self.give(level, area, source, message_template, Some(&values));
    }
}

/// Sets what .NET does with an event of the log. Once, before `ferro_avalonia_log_follow`.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_log_calls(calls: *const LogCalls) {
    // SAFETY: the caller's.
    let _ = CALLS.set(unsafe { *calls });
}

/// Gives the events of the log to .NET from now on, which has a sink that takes none below the level `least`; or no more, with -1. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_log_follow(least: i32) {
    let calls = for_call(CALLS.get()).filter(|_| least >= 0);
    LEAST.store(least, Ordering::Relaxed);
    Logger::set_sink(calls.map(|calls| -> Arc<dyn ILogSink + Send + Sync> { Arc::new(NetSink(*calls)) }));
}
