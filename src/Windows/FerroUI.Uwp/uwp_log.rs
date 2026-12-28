//! The log of the host: what it does at each step of the life of the
//! application, the warnings and errors of the framework and every panic,
//! written where a crash on the console can be read back.
//!
//! A UWP application on an Xbox has no console and no debugger attached by
//! default. Every line goes to `OutputDebugString` (a debugger, or the
//! debug output of Device Portal, shows it) and to the file
//! `ferroui-uwp.log` in the `LocalState` folder of the package (the
//! `LocalFolder` of the application data), which Device Portal's file
//! explorer downloads; the log of the run before is kept as
//! `ferroui-uwp.previous.log`. The file is opened once the folder is known
//! (`open_file`); lines written before are kept and written then.

use std::fmt::Display;

/// The text of a message template of the framework's log with its values:
/// each `{Name}` placeholder, in order, takes the next value; a placeholder
/// without a value stays as it is.
pub(crate) fn render_template(template: &str, values: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut values = values.iter();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let Some(length) = rest[start..].find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let placeholder = &rest[start..start + length + 1];
        match values.next() {
            Some(value) => out.push_str(&value.to_string()),
            None => out.push_str(placeholder),
        }
        rest = &rest[start + length + 1..];
    }
    out.push_str(rest);
    out
}

/// A line of the log: the milliseconds since the log started, the thread,
/// the level and the text.
pub(crate) fn format_line(elapsed_ms: u128, thread: &str, level: &str, text: &str) -> String {
    format!("[{elapsed_ms:>8} ms] [{thread}] {level}: {text}")
}

#[cfg(windows)]
pub(crate) use imp::*;

#[cfg(windows)]
mod imp {
    use super::{format_line, render_template};
    use ferroui_base::logging::{ILogSink, LogEventLevel, Logger};
    use std::any::Any;
    use std::fmt::Display;
    use std::fs::File;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, OnceLock, PoisonError};
    use std::time::Instant;
    use windows_sys::Win32::System::Diagnostics::Debug::OutputDebugStringW;

    /// The name of the file of the log in the local folder of the package.
    pub(crate) const LOG_FILE_NAME: &str = "ferroui-uwp.log";
    const PREVIOUS_LOG_FILE_NAME: &str = "ferroui-uwp.previous.log";

    enum Target {
        /// The folder is not known yet: the lines wait here.
        Pending(Vec<String>),
        File(File),
        /// The file could not be opened: the debug output alone.
        None,
    }

    struct Log {
        started: Instant,
        target: Mutex<Target>,
    }

    fn log() -> &'static Log {
        static LOG: OnceLock<Log> = OnceLock::new();
        LOG.get_or_init(|| Log {
            started: Instant::now(),
            target: Mutex::new(Target::Pending(Vec::new())),
        })
    }

    fn debug_output(line: &str) {
        let text: Vec<u16> = line.encode_utf16().chain("\r\n\0".encode_utf16()).collect();
        // SAFETY: a terminated string of this frame.
        unsafe { OutputDebugStringW(text.as_ptr()) };
    }

    /// Writes a line to the debug output and to the file of the log.
    pub(crate) fn write_line(level: &str, text: &str) {
        let log = log();
        let thread = std::thread::current();
        let thread = thread
            .name()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{:?}", thread.id()));
        let line = format_line(log.started.elapsed().as_millis(), &thread, level, text);
        debug_output(&line);
        // The lock is not taken again inside: a panic while writing is a
        // poisoned lock the next line ignores.
        let mut target = log.target.lock().unwrap_or_else(PoisonError::into_inner);
        match &mut *target {
            Target::Pending(lines) => {
                if lines.len() < 1000 {
                    lines.push(line);
                }
            }
            Target::File(file) => {
                let _ = writeln!(file, "{line}");
                let _ = file.flush();
            }
            Target::None => {}
        }
    }

    /// Opens the file of the log in `folder` (the local folder of the
    /// package) and writes the lines that waited for it. The log of the run
    /// before is kept beside it.
    pub(crate) fn open_file(folder: &Path) {
        let path: PathBuf = folder.join(LOG_FILE_NAME);
        let _ = std::fs::rename(&path, folder.join(PREVIOUS_LOG_FILE_NAME));
        let opened = File::create(&path);
        let mut target = log().target.lock().unwrap_or_else(PoisonError::into_inner);
        let pending = match std::mem::replace(&mut *target, Target::None) {
            Target::Pending(lines) => lines,
            _ => Vec::new(),
        };
        match opened {
            Ok(mut file) => {
                for line in pending {
                    let _ = writeln!(file, "{line}");
                }
                let _ = file.flush();
                *target = Target::File(file);
                drop(target);
                info(&format!("the log is written to {}", path.display()));
            }
            Err(error) => {
                drop(target);
                warn(&format!(
                    "the log file {} could not be created: {error}",
                    path.display()
                ));
            }
        }
    }

    /// Stops waiting for the folder: the lines go to the debug output alone.
    pub(crate) fn no_file() {
        let mut target = log().target.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(*target, Target::Pending(_)) {
            *target = Target::None;
        }
    }

    #[cfg(feature = "debug-server")]
    pub(crate) fn uptime_ms() -> u64 {
        log().started.elapsed().as_millis() as u64
    }

    pub(crate) fn info(text: &str) {
        write_line("info", text);
    }

    pub(crate) fn warn(text: &str) {
        write_line("warning", text);
    }

    pub(crate) fn error(text: &str) {
        write_line("error", text);
    }

    /// The sink of the framework's log: its warnings and errors, and the
    /// information of the areas the host cares for, into the log of the host.
    struct UwpLogSink;

    impl UwpLogSink {
        fn level_name(level: LogEventLevel) -> &'static str {
            match level {
                LogEventLevel::Verbose => "verbose",
                LogEventLevel::Debug => "debug",
                LogEventLevel::Information => "info",
                LogEventLevel::Warning => "warning",
                LogEventLevel::Error => "error",
                LogEventLevel::Fatal => "fatal",
            }
        }
    }

    impl ILogSink for UwpLogSink {
        fn is_enabled(&self, level: LogEventLevel, _area: &str) -> bool {
            level >= LogEventLevel::Warning
        }

        fn log(
            &self,
            level: LogEventLevel,
            area: &str,
            _source: Option<&dyn Any>,
            message_template: &str,
        ) {
            write_line(
                Self::level_name(level),
                &format!("[{area}] {message_template}"),
            );
        }

        fn log_with_values(
            &self,
            level: LogEventLevel,
            area: &str,
            _source: Option<&dyn Any>,
            message_template: &str,
            property_values: &[&dyn Display],
        ) {
            write_line(
                Self::level_name(level),
                &format!(
                    "[{area}] {}",
                    render_template(message_template, property_values)
                ),
            );
        }
    }

    /// Sends the framework's log to the log of the host and writes every
    /// panic to it (the message, where it happened and the stack), before
    /// the default hook of the standard library runs.
    pub(crate) fn install() {
        Logger::set_sink(Some(Arc::new(UwpLogSink)));
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            #[cfg(feature = "debug-server")]
            crate::debug_server::release_on_panic();
            crate::uwp_gamepad::stop_vibration();
            crate::framework_view::cleanup_raw(false);
            let message = info
                .payload()
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
                .or_else(|| info.payload().downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "a panic without a message".to_owned());
            let location = info
                .location()
                .map(|location| location.to_string())
                .unwrap_or_default();
            error(&format!("panic at {location}: {message}"));
            error(&format!(
                "stack:\n{}",
                std::backtrace::Backtrace::force_capture()
            ));
            default_hook(info);
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_placeholders_take_the_values_in_order() {
        assert_eq!(
            "Unable to load ANGLE: missing",
            render_template("Unable to load ANGLE: {0}", &[&"missing"])
        );
        assert_eq!(
            "a 1 b 2 c",
            render_template("a {First} b {Second} c", &[&1, &2])
        );
        assert_eq!("left {Over}", render_template("left {Over}", &[]));
        assert_eq!("open {brace", render_template("open {brace", &[&3]));
        assert_eq!("no placeholders", render_template("no placeholders", &[&3]));
    }

    #[test]
    fn a_line_has_the_time_the_thread_and_the_level() {
        assert_eq!(
            "[      42 ms] [main] info: started",
            format_line(42, "main", "info", "started")
        );
    }
}
