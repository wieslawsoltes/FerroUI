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
    Some((list, layout_of(list)))
}

/// The layout of the blocks of a list.
#[inline]
fn layout_of(list: usize) -> Layout {
    // SAFETY: the alignment is a power of two, and the size is small.
    unsafe { Layout::from_size_align_unchecked((list + 1) * STEP, STEP) }
}

/// The layout the system is asked for a block without a list. Those that do not need a wider border all have the one of the lists, which is
/// not told again where a block is asked for. None for one that no memory is large enough for.
#[inline]
fn without_list(layout: Layout) -> Option<Layout> {
    if layout.align() > STEP { Some(layout) } else { Layout::from_size_align(layout.size(), STEP).ok() }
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

impl<O: Owner> ThreadMemory<O> {
    /// A block of `size` bytes that lies on the border of the lists. Null only where the system has none and the size has no list.
    ///
    /// # Safety
    /// The size is not zero.
    // Called from every place where something is made: a function of its own, which needs no more than the size.
    #[inline(never)]
    unsafe fn give(&self, size: usize) -> *mut u8 {
        let list = size.wrapping_sub(1) / STEP;
        if list >= LARGEST / STEP {
            let layout = Layout::from_size_align(size, STEP);
            // SAFETY: the caller's.
            return layout.map_or(std::ptr::null_mut(), |layout| unsafe { System.alloc(layout) });
        }
        match if O::is_here() { self.take(list) } else { None } {
            Some(block) => block,
            None => new_of(list),
        }
    }
}

/// A new block for a list, from the system. Without memory for so small a block the process ends here, as it does everywhere such a block is
/// made: nobody else has to look.
#[inline(never)]
fn new_of(list: usize) -> *mut u8 {
    let layout = layout_of(list);
    // SAFETY: the layout of a list is not empty.
    let block = unsafe { System.alloc(layout) };
    if block.is_null() {
        std::alloc::handle_alloc_error(layout);
    }
    block
}

// SAFETY: a block is one of the system, for the layout of its list or for `without_list` of the one asked for, and is in a list or with
// somebody, never both. The lists call nothing that allocates.
//
// `alloc` is what a program has at each place where it makes something: there it is the size and a call, and nothing looks for null after a
// size that has a list. The others are functions of their own. Without that, whole-program optimization writes the lists out at every place
// (docs/binary-size.md, section 4.40).
unsafe impl<O: Owner> GlobalAlloc for ThreadMemory<O> {
    #[inline(always)]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.align() > STEP {
            // SAFETY: the caller's.
            return unsafe { System.alloc(layout) };
        }
        // SAFETY: the caller's: the size is not zero. A size with a list is never answered with null.
        unsafe {
            let block = self.give(layout.size());
            if layout.size() <= LARGEST {
                std::hint::assert_unchecked(!block.is_null());
            }
            block
        }
    }

    #[inline(never)]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's; the block has room for the layout.
        unsafe {
            if list_of(layout).is_none() {
                return without_list(layout).map_or(std::ptr::null_mut(), |layout| System.alloc_zeroed(layout));
            }
            let block = self.alloc(layout);
            block.write_bytes(0, layout.size());
            block
        }
    }

    #[inline(never)]
    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        // SAFETY: the caller's: the block was given for this layout, so it is one of the system for the one of its list, or for `without_list`.
        unsafe {
            let layout = match list_of(layout) {
                Some((list, _)) if O::is_here() && self.keep(list, block) => return,
                Some((_, rounded)) => rounded,
                None => without_list(layout).unwrap_unchecked(),
            };
            System.dealloc(block, layout);
        }
    }

    #[inline(never)]
    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: the caller's: the size is not zero, and is valid with the alignment.
        unsafe {
            let wanted = Layout::from_size_align_unchecked(size, layout.align());
            match (list_of(layout), list_of(wanted)) {
                (None, None) => match without_list(wanted) {
                    Some(_) => System.realloc(block, without_list(layout).unwrap_unchecked(), size),
                    None => std::ptr::null_mut(),
                },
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
