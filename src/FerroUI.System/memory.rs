//! An allocator that gives what one thread frees to what it makes next.
//!
//! A user interface makes and drops many small objects of the same few sizes on its thread: a control that appears is some
//! hundred blocks, and one that goes gives as many of the same sizes back. The allocator of the system finds a place for each
//! of them under a lock, and clears what comes back. Here a block that the thread frees waits in the list of its size, as long
//! as all that wait have no more than [`LIMIT`] bytes, so that what is made next is where something was a moment ago.
//!
//! An application takes it by naming it as its allocator:
//!
//! ```
//! use ferroui_system::memory::ThreadMemory;
//!
//! #[global_allocator]
//! static MEMORY: ThreadMemory = ThreadMemory::new();
//! ```
//!
//! Every block is one the allocator of the system gave for the rounded size, whoever asked for it. So any thread may free what
//! another made: the threads that are not the owner go to the system, and so does the owner with what is larger than
//! [`LARGEST`].

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The sizes are multiples of this, which is also the alignment of all blocks.
const STEP: usize = 16;
/// The largest block that waits.
pub const LARGEST: usize = 2048;
/// The bytes that wait at most: about as many as seven thousand elements take.
pub const LIMIT: usize = 8 << 20;

/// Whose blocks wait.
///
/// # Safety
/// `is_here` allocates nothing, and of the threads that live at one time it is `true` on one at most.
pub unsafe trait Owner: 'static {
    fn is_here() -> bool;
}

/// The first thread that asks for memory: that of `main`, which is the one of the user interface on desktops.
pub struct FirstThread;

static FIRST: AtomicUsize = AtomicUsize::new(0);

// SAFETY: the number of a thread is no other one's while it lives.
unsafe impl Owner for FirstThread {
    #[inline(always)]
    fn is_here() -> bool {
        let (first, here) = (FIRST.load(Ordering::Relaxed), thread_token());
        first == here || first == 0 && FIRST.compare_exchange(0, here, Ordering::Relaxed, Ordering::Relaxed).is_ok()
    }
}

/// The blocks that wait, by their size.
pub struct ThreadMemory<O: Owner = FirstThread> {
    /// The first of each size. A block that waits begins with the address of the next one.
    first: [Cell<*mut u8>; LARGEST / STEP],
    /// The bytes of all of them.
    waiting: Cell<usize>,
    of: PhantomData<fn() -> O>,
}

// SAFETY: `first` and `waiting` are reached on the thread of the owner only, and nothing is called meanwhile.
unsafe impl<O: Owner> Sync for ThreadMemory<O> {}

/// The list for a block, and the layout all blocks of the list have. None for one that is too large, or lies on a wider border.
#[inline]
fn list_of(layout: Layout) -> Option<(usize, Layout)> {
    let list = layout.size().wrapping_sub(1) / STEP;
    if list >= LARGEST / STEP || layout.align() > STEP {
        return None;
    }
    // SAFETY: the alignment is a power of two, and the size is small.
    Some((list, unsafe { Layout::from_size_align_unchecked((list + 1) * STEP, STEP) }))
}

impl<O: Owner> ThreadMemory<O> {
    pub const fn new() -> Self {
        Self { first: [const { Cell::new(std::ptr::null_mut()) }; LARGEST / STEP], waiting: Cell::new(0), of: PhantomData }
    }

    /// Whether a block of `size` bytes waits for the thread that asks, or none of that size ever does: on another thread than that of the
    /// owner, and for a larger one than [`LARGEST`].
    #[inline]
    pub fn has(&self, size: usize) -> bool {
        let list = size.wrapping_sub(1) / STEP;
        list >= LARGEST / STEP || !O::is_here() || !self.first[list].get().is_null()
    }

    /// A block that waits in a list.
    #[inline]
    fn take(&self, list: usize) -> Option<*mut u8> {
        let block = self.first[list].get();
        if block.is_null() {
            return None;
        }
        // SAFETY: a block that waits begins with the address of the next one, and belongs to the list alone.
        self.first[list].set(unsafe { block.cast::<*mut u8>().read() });
        self.waiting.set(self.waiting.get() - (list + 1) * STEP);
        Some(block)
    }

    /// Lets a block wait in a list; `false` where enough of them do.
    ///
    /// # Safety
    /// The block is one of the system with the size of the list, and nobody has it any more.
    #[inline]
    unsafe fn keep(&self, list: usize, block: *mut u8) -> bool {
        let waiting = self.waiting.get() + (list + 1) * STEP;
        if waiting > LIMIT {
            return false;
        }
        // SAFETY: a block has room for an address, and is aligned for one.
        unsafe { block.cast::<*mut u8>().write(self.first[list].get()) };
        self.first[list].set(block);
        self.waiting.set(waiting);
        true
    }
}

impl<O: Owner> Default for ThreadMemory<O> {
    fn default() -> Self {
        Self::new()
    }
}

// SAFETY: a block is one of the system for the layout asked for, or for the larger one of its list, and is in a list or with somebody, never
// both. The lists call nothing that allocates.
unsafe impl<O: Owner> GlobalAlloc for ThreadMemory<O> {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's; the layout of a list is not empty.
        unsafe {
            let Some((list, rounded)) = list_of(layout) else { return System.alloc(layout) };
            let waits = if O::is_here() { self.take(list) } else { None };
            waits.unwrap_or_else(|| System.alloc(rounded))
        }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's; the block has room for the layout.
        unsafe {
            if list_of(layout).is_none() {
                return System.alloc_zeroed(layout);
            }
            let block = self.alloc(layout);
            if !block.is_null() {
                block.write_bytes(0, layout.size());
            }
            block
        }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        // SAFETY: the caller's: the block was given for this layout, so it is one of the system for the rounded one.
        unsafe {
            let Some((list, rounded)) = list_of(layout) else { return System.dealloc(block, layout) };
            if !(O::is_here() && self.keep(list, block)) {
                System.dealloc(block, rounded);
            }
        }
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: the caller's: the size is not zero, and is valid with the alignment.
        unsafe {
            let wanted = Layout::from_size_align_unchecked(size, layout.align());
            match (list_of(layout), list_of(wanted)) {
                (None, None) => System.realloc(block, layout, size),
                (Some((before, _)), Some((now, _))) if before == now => block,
                _ => {
                    let other = self.alloc(wanted);
                    if !other.is_null() {
                        other.copy_from_nonoverlapping(block, layout.size().min(size));
                        self.dealloc(block, layout);
                    }
                    other
                }
            }
        }
    }
}

/// A number that tells the calling thread apart from every other live thread, never `0`.
#[doc(hidden)]
#[inline(always)]
pub fn thread_token() -> usize {
    #[cfg(all(target_arch = "aarch64", target_vendor = "apple"))]
    {
        // The base of the thread-specific data of the thread: one register read.
        let token: usize;
        // SAFETY: reads a register that user code may read; no memory, no flags.
        unsafe { std::arch::asm!("mrs {}, tpidrro_el0", out(reg) token, options(nomem, nostack, preserves_flags)) };
        token
    }
    #[cfg(all(unix, not(all(target_arch = "aarch64", target_vendor = "apple"))))]
    {
        extern "C" {
            fn pthread_self() -> usize;
        }
        // SAFETY: `pthread_self` has no preconditions.
        unsafe { pthread_self() }
    }
    #[cfg(windows)]
    {
        extern "system" {
            fn GetCurrentThreadId() -> u32;
        }
        // SAFETY: `GetCurrentThreadId` has no preconditions.
        unsafe { GetCurrentThreadId() as usize }
    }
    #[cfg(not(any(unix, windows)))]
    {
        // A target without threads of its own (WebAssembly without threads): one thread.
        1
    }
}

#[cfg(test)]
#[path = "tests/memory_tests.rs"]
mod tests;
