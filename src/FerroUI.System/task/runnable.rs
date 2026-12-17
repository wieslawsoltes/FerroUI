//! Single-allocation, C-ABI-compatible [`Runnable`] task handle.
//!
//! A [`Runnable`] erases a `FnOnce() + Send + 'static` closure into a single heap allocation
//! behind a thin `*mut ()` pointer so native OS dispatchers (such as Apple Grand Central
//! Dispatch `dispatch_async_f`) can schedule Rust tasks through a single C-ABI trampoline
//! without double-boxing or intermediate closure wrappers.

use std::ffi::c_void;
use std::fmt;
use std::mem::ManuallyDrop;

#[repr(C)]
struct VTable {
    run: unsafe fn(*mut Header),
    drop: unsafe fn(*mut Header),
}

#[repr(C)]
struct Header {
    vtable: &'static VTable,
}

#[repr(C)]
struct TaskBox<F> {
    header: Header,
    func: ManuallyDrop<F>,
}

/// Drop guard that frees the `TaskBox<F>` allocation even if `F` unwinds during execution.
struct FreeBoxGuard<F>(*mut TaskBox<F>);

impl<F> Drop for FreeBoxGuard<F> {
    fn drop(&mut self) {
        // SAFETY: `self.0` was created by `Box::into_raw(Box::new(TaskBox { .. }))` and its
        // `ManuallyDrop<F>` payload was already taken by `run_impl`.
        unsafe {
            drop(Box::from_raw(self.0));
        }
    }
}

unsafe fn run_impl<F: FnOnce() + Send + 'static>(header: *mut Header) {
    let bx = header.cast::<TaskBox<F>>();
    let _free_guard = FreeBoxGuard(bx);
    // SAFETY: `bx` is uniquely owned by this `Runnable` and `func` has not been taken or dropped.
    let func = unsafe { ManuallyDrop::take(&mut (*bx).func) };
    func();
}

unsafe fn drop_impl<F: FnOnce() + Send + 'static>(header: *mut Header) {
    let bx = header.cast::<TaskBox<F>>();
    // SAFETY: `bx` is uniquely owned by this `Runnable`; drop `func` in place before freeing box.
    unsafe {
        let mut owned = Box::from_raw(bx);
        ManuallyDrop::drop(&mut owned.func);
    }
}

/// A single-allocation runnable unit of work that can cross threads or C-ABI OS trampolines
/// (`into_raw` / `from_raw`) as a single thin pointer.
pub struct Runnable {
    raw: *mut Header,
}

// SAFETY: `Runnable::new` requires `F: Send + 'static` and `Runnable` uniquely owns its allocation.
unsafe impl Send for Runnable {}

impl Runnable {
    /// Allocates a new [`Runnable`] from `func` in a single heap allocation.
    pub fn new(func: impl FnOnce() + Send + 'static) -> Self {
        fn build<F: FnOnce() + Send + 'static>(func: F) -> Runnable {
            let vtable: &'static VTable = &VTable { run: run_impl::<F>, drop: drop_impl::<F> };
            let boxed = Box::new(TaskBox { header: Header { vtable }, func: ManuallyDrop::new(func) });
            Runnable { raw: Box::into_raw(boxed).cast::<Header>() }
        }
        build(func)
    }

    /// Executes the underlying closure once and frees the allocation.
    pub fn run(self) {
        let raw = self.raw;
        std::mem::forget(self);
        // SAFETY: `raw` is a valid `TaskBox<F>` pointer whose `vtable.run` consumes and frees it.
        unsafe {
            ((*raw).vtable.run)(raw);
        }
    }

    /// Converts this [`Runnable`] into an opaque thin pointer suitable for C-ABI OS dispatchers
    /// (such as `dispatch_async_f`).
    ///
    /// The caller is responsible for eventually passing the returned pointer to
    /// [`Runnable::from_raw`] or [`Runnable::trampoline`] exactly once to avoid leaking memory.
    #[inline]
    pub fn into_raw(self) -> *mut () {
        let raw = self.raw;
        std::mem::forget(self);
        raw.cast::<()>()
    }

    /// Reconstructs a [`Runnable`] from a raw pointer previously produced by [`Runnable::into_raw`].
    ///
    /// # Safety
    /// `ptr` must have been returned by [`Runnable::into_raw`] and must not have been converted
    /// back or executed already.
    #[inline]
    pub unsafe fn from_raw(ptr: *mut ()) -> Self {
        debug_assert!(!ptr.is_null(), "Runnable::from_raw called with null pointer");
        Self { raw: ptr.cast::<Header>() }
    }

    /// C-ABI trampoline that reconstructs and runs a [`Runnable`] created by [`Runnable::into_raw`].
    ///
    /// Suitable as the `work` function argument to Apple's `dispatch_async_f`.
    pub extern "C" fn trampoline(context: *mut c_void) {
        if context.is_null() {
            return;
        }
        // SAFETY: callers pass a pointer obtained from `Runnable::into_raw().cast::<c_void>()`.
        let runnable = unsafe { Self::from_raw(context.cast::<()>()) };
        runnable.run();
    }
}

impl Drop for Runnable {
    fn drop(&mut self) {
        // SAFETY: `self.raw` is uniquely owned and has not been consumed by `run` or `into_raw`.
        unsafe {
            ((*self.raw).vtable.drop)(self.raw);
        }
    }
}

impl fmt::Debug for Runnable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Runnable").field("raw", &self.raw).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn runnable_executes_once_and_drops_payload() {
        struct DropFlag(Arc<AtomicBool>);
        impl Drop for DropFlag {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }

        let ran = Arc::new(AtomicUsize::new(0));
        let dropped = Arc::new(AtomicBool::new(false));
        let flag = DropFlag(dropped.clone());
        let ran_clone = ran.clone();

        let runnable = Runnable::new(move || {
            let _keep = &flag;
            ran_clone.fetch_add(1, Ordering::SeqCst);
        });
        assert!(!dropped.load(Ordering::SeqCst));
        runnable.run();
        assert_eq!(ran.load(Ordering::SeqCst), 1);
        assert!(dropped.load(Ordering::SeqCst));
    }

    #[test]
    fn runnable_drop_without_run_drops_captured_state() {
        struct DropFlag(Arc<AtomicBool>);
        impl Drop for DropFlag {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }

        let dropped = Arc::new(AtomicBool::new(false));
        let flag = DropFlag(dropped.clone());
        let runnable = Runnable::new(move || {
            let _keep = flag;
        });
        drop(runnable);
        assert!(dropped.load(Ordering::SeqCst));
    }

    #[test]
    fn runnable_raw_pointer_and_c_trampoline_round_trip() {
        let ran = Arc::new(AtomicUsize::new(0));
        let ran_clone = ran.clone();
        let runnable = Runnable::new(move || {
            ran_clone.fetch_add(42, Ordering::SeqCst);
        });
        let raw = runnable.into_raw();
        Runnable::trampoline(raw.cast::<c_void>());
        assert_eq!(ran.load(Ordering::SeqCst), 42);
    }

    #[test]
    fn runnable_frees_allocation_on_unwind() {
        let result = std::panic::catch_unwind(|| {
            let r = Runnable::new(|| panic!("boom"));
            r.run();
        });
        assert!(result.is_err());
    }
}
