//! A trace of the UI Automation traffic of the backend (#430; `docs/porting/win32-platform.md`,
//! section 13.8), for finding out what a screen reader asks for and when.
//!
//! With the cargo feature `uia-trace`, every call a client makes on the element, fragment, root,
//! text and text range providers of the backend, and every event the backend raises, is one line
//! of the file named by the environment variable `FERROUI_UIA_TRACE` (`-` writes to the standard
//! error; without the variable nothing is written). Each line has the time since the first line,
//! the thread, the node (`node 12`, `range 7 of node 12`), the call with its arguments, and its
//! outcome. Without the feature the trace is compiled out: the calls run their bodies directly.

use ferroui_microcom::HResult;
use std::fmt::Display;

/// The outcome of a provider call in a trace line: `ok`, or the failure code in hexadecimal.
pub(crate) struct Outcome<'a, T>(pub &'a Result<T, HResult>);

impl<T> Display for Outcome<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            Ok(_) => f.write_str("ok"),
            Err(error) => write!(f, "error {:#010x}", error.0 as u32),
        }
    }
}

/// A node in a trace line: `node 12`.
pub(crate) struct Node(pub i32);

impl Display for Node {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "node {}", self.0)
    }
}

/// A text range in a trace line: `range 7 of node 12`.
pub(crate) struct Range(pub u64, pub i32);

impl Display for Range {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "range {} of node {}", self.0, self.1)
    }
}

/// Runs the body of a provider call and traces it as `subject call -> outcome`.
#[inline(always)]
pub(crate) fn traced<T>(
    subject: impl Display,
    call: impl Display,
    body: impl FnOnce() -> Result<T, HResult>,
) -> Result<T, HResult> {
    let result = body();
    if cfg!(feature = "uia-trace") {
        line(format_args!("{subject} {call} -> {}", Outcome(&result)));
    }
    result
}

/// Traces an event the backend raises and the status the automation core returned.
#[inline(always)]
pub(crate) fn event(subject: impl Display, event: impl Display, status: i32) {
    if cfg!(feature = "uia-trace") {
        line(format_args!("{subject} raise {event} -> {:#010x}", status as u32));
    }
}

#[cfg(feature = "uia-trace")]
fn line(arguments: std::fmt::Arguments<'_>) {
    use std::io::Write;
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;

    struct Sink {
        start: Instant,
        out: Option<Mutex<Box<dyn Write + Send>>>,
    }

    static SINK: OnceLock<Sink> = OnceLock::new();
    let sink = SINK.get_or_init(|| {
        let out: Option<Box<dyn Write + Send>> = match std::env::var_os("FERROUI_UIA_TRACE") {
            None => None,
            Some(target) if target == "-" => Some(Box::new(std::io::stderr())),
            Some(path) => std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .ok()
                .map(|file| Box::new(file) as Box<dyn Write + Send>),
        };
        Sink { start: Instant::now(), out: out.map(Mutex::new) }
    });
    let Some(out) = &sink.out else { return };
    let elapsed = sink.start.elapsed().as_secs_f64() * 1000.0;
    if let Ok(mut out) = out.lock() {
        let _ = writeln!(out, "{elapsed:>12.3} ms {:?} {arguments}", std::thread::current().id());
        let _ = out.flush();
    }
}

#[cfg(not(feature = "uia-trace"))]
#[inline(always)]
fn line(_: std::fmt::Arguments<'_>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_traced_call_returns_the_result_of_its_body() {
        assert_eq!(traced("node 1", "GetPropertyValue 30005", || Ok::<_, HResult>(7)).ok(), Some(7));
        let failed = traced("node 1", "Navigate Parent", || Err::<(), _>(HResult(0x8004_0201)));
        assert_eq!(failed.err().map(|error| error.0), Some(0x8004_0201));
    }

    #[test]
    fn subjects_name_the_node_and_the_range() {
        assert_eq!(Node(12).to_string(), "node 12");
        assert_eq!(Range(7, 12).to_string(), "range 7 of node 12");
    }

    #[test]
    fn an_outcome_is_ok_or_the_failure_code_in_hexadecimal() {
        assert_eq!(Outcome(&Ok::<_, HResult>(())).to_string(), "ok");
        assert_eq!(Outcome(&Err::<(), _>(HResult(0x8004_0201))).to_string(), "error 0x80040201");
    }
}
