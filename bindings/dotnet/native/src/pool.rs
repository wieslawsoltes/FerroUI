//! The memory of what the UI thread makes: a block it frees is given out again to the next that needs one of the size
//! (`ferroui_system::memory`).
//!
//! An element is one block of about a kilobyte, which comes with its object of .NET and goes with it: the collector lets go of many at a
//! time.

use ferroui_base::memory::{Owner, ThreadMemory};
use ferroui_capi::on_ui_thread;

/// The thread that started the library.
struct UiThread;

// SAFETY: one thread is the UI thread for good, and the question is a comparison.
unsafe impl Owner for UiThread {
    #[inline(always)]
    fn is_here() -> bool {
        on_ui_thread()
    }
}

#[global_allocator]
static POOL: ThreadMemory<UiThread> = ThreadMemory::new();

/// Whether a block of a size waits, or none ever does. UI thread only.
#[inline]
pub(crate) fn has(size: usize) -> bool {
    POOL.has(size)
}
