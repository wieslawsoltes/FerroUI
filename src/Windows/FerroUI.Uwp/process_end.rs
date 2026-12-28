//! The end of the process of the application, as the WinUI integration
//! ends its own (`ferroui_winui::end_process`, docs/porting/winui.md,
//! section 7.7).
//!
//! The view of the application runs on a thread of the system (the thread
//! of the view, not the main thread), and that thread holds the framework
//! in its thread-local values: the dispatcher, the services, the
//! compositor, the context and the device of ANGLE. When a thread ends, the
//! standard library destroys its thread-local values in the TLS callback,
//! under the loader lock, and `ExitProcess` destroys those of the thread
//! that calls it after it has ended every other thread: a destructor there
//! that takes a lock an ended thread held never returns, and releasing a
//! Direct3D device under the loader lock can wait on the driver (the
//! comment of `DisplayCache` in the Windows backend). So the view never
//! returns to the system: once the framework has stopped, the host hands
//! the end of the process to a thread of its own that holds nothing and
//! calls `exit` of the C runtime (the handlers registered with `atexit`,
//! the static destructors of the C++ libraries, then `ExitProcess`), and
//! the thread of the view waits until the system ends it. Its values are
//! never destroyed, as the reference's runtime never finalizes its own.

#[cfg(windows)]
pub use imp::end_process;

/// The exit code of a run that ended in a panic or a failure of the host.
#[cfg(windows)]
pub(crate) const FAILURE_EXIT_CODE: i32 = 101;

#[cfg(windows)]
mod imp {
    use crate::uwp_log;
    use std::ffi::c_void;
    use std::io::Write;

    // The C runtime the standard library links on Windows.
    unsafe extern "C" {
        fn exit(code: i32) -> !;
        fn fflush(stream: *mut c_void) -> i32;
    }

    /// Ends the process with `code` from a thread that holds none of the
    /// values of the calling thread, which waits for the end and never
    /// returns.
    pub fn end_process(code: i32) -> ! {
        uwp_log::info(&format!("the process ends with the code {code}"));
        let _ = std::io::stdout().flush();
        let _ = std::io::stderr().flush();
        // SAFETY: a null stream flushes every stream of the C runtime.
        unsafe { fflush(std::ptr::null_mut()) };
        let spawned = std::thread::Builder::new()
            .name("process end".to_owned())
            .spawn(move || {
                // SAFETY: `exit` of the C runtime, from a thread of its own.
                unsafe { exit(code) }
            });
        if let Err(error) = spawned {
            uwp_log::error(&format!(
                "no thread for the end of the process ({error}): exit from this thread"
            ));
            // SAFETY: as above, on this thread.
            unsafe { exit(code) }
        }
        loop {
            std::thread::park();
        }
    }
}
