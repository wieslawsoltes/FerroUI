//! The cases of asynchronous operations (docs/c-abi.md, section 21; #2073): the round trip of an
//! operation of the caller (make, attach a completion callback, add a text result, complete, the
//! callback from the dispatcher, read the result, release) against one job posted to the
//! dispatcher and run, the floor of any completion delivered from the dispatcher.

use crate::harness::{measure_n, Measured};
use ferroui_capi::*;
use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering};

static COMPLETED: AtomicU64 = AtomicU64::new(0);
static POSTED: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn on_completed(token: i64, _operation: i64, _status: FerroStatus) -> i64 {
    COMPLETED.fetch_add(token as u64, Ordering::Relaxed);
    0
}

/// `async/operation round trip`: against one posted job.
pub fn round_trip() -> Measured {
    use ferroui_base::threading::{Dispatcher, DispatcherPriority};
    let dispatcher = Dispatcher::ui_thread();
    let rust = measure_n(10_000, |_| {
        dispatcher.post(
            || {
                POSTED.fetch_add(1, Ordering::Relaxed);
            },
            DispatcherPriority::NORMAL,
        );
        dispatcher.run_jobs(None);
    });
    let abi = measure_n(10_000, |_| {
        let operation = ferro_operation_new();
        ferro_operation_on_complete(operation, Some(on_completed), 1);
        // SAFETY: a NUL-terminated literal.
        unsafe {
            ferro_operation_add_str(operation, c"done".as_ptr(), -1);
            ferro_operation_complete(operation, FERRO_OK, std::ptr::null(), 0);
        }
        ferro_run_jobs();
        black_box(ferro_operation_cstr(operation, 0));
        ferro_operation_release(operation);
    });
    assert!(COMPLETED.load(Ordering::Relaxed) > 0);
    Measured::Line { rust: Some(rust), abi }
}
