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

#[cfg_attr(not(test), global_allocator)]
static POOL: ThreadMemory<UiThread> = ThreadMemory::new();

/// Whether a block of a size waits, or none ever does. UI thread only.
#[inline]
pub(crate) fn has(size: usize) -> bool {
    POOL.has(size)
}

/// How many bytes a thread has, for the tests that ask what stays.
#[cfg(test)]
pub(crate) mod counted {
    use super::POOL;
    use std::alloc::{GlobalAlloc, Layout};
    use std::cell::Cell;

    thread_local! { static BYTES: Cell<isize> = const { Cell::new(0) }; }

    struct Counted;

    fn add(bytes: isize) {
        BYTES.with(|all| all.set(all.get() + bytes));
    }

    // SAFETY: every call goes to the pool as it is.
    unsafe impl GlobalAlloc for Counted {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            add(layout.size() as isize);
            // SAFETY: the caller's.
            unsafe { POOL.alloc(layout) }
        }
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            add(layout.size() as isize);
            // SAFETY: the caller's.
            unsafe { POOL.alloc_zeroed(layout) }
        }
        unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
            add(-(layout.size() as isize));
            // SAFETY: the caller's.
            unsafe { POOL.dealloc(block, layout) }
        }
        unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            add(size as isize - layout.size() as isize);
            // SAFETY: the caller's.
            unsafe { POOL.realloc(block, layout, size) }
        }
    }

    #[global_allocator]
    static ALL: Counted = Counted;

    #[cfg(all(feature = "headless", feature = "skia"))]
    pub(crate) fn bytes() -> isize {
        BYTES.get()
    }
}
