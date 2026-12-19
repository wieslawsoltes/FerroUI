//! Chunked 1 MiB bump allocator (`MountArena`) and RAII [`MountArenaScope`] guard for
//! transient declarative mount, build, and reconciliation work in `ferroui-view`.
//!
//! Modeled after GPUI's `element_arena`:
//! - Allocates 1 MiB aligned chunks on demand and advances a linear bump offset with zero
//!   system-allocator calls on the hot path.
//! - Tracks nested mount/patch depth via `scope_depth`; chunk offsets reset to `0` and
//!   registered element destructors run only when the outermost [`MountArenaScope`] drops
//!   (`scope_depth == 0`), guaranteeing safety across nested mounts and unwinds.
//! - Registers with `ferroui_base::utilities::rest_after_burst` so excess chunks beyond the
//!   64 KiB resting budget are returned to the OS allocator once a burst ends.

use crate::element::{Element, PropEntry};
use ferroui_base::utilities::{rest_after_burst, RESTING_BUFFER_BYTES};
use std::alloc::{alloc, dealloc, Layout};
use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::mem::{align_of, needs_drop, size_of};
use std::ops::{Deref, DerefMut};
use std::ptr::{self, NonNull};
use std::rc::Rc;

/// Default chunk size (1 MiB) for steady-state mount/patch bursts.
pub const MOUNT_ARENA_CHUNK_BYTES: usize = 1024 * 1024;

/// Resting chunk size (64 KiB) retained after an idle trim (`#889`).
const RESTING_CHUNK_BYTES: usize = RESTING_BUFFER_BYTES;

/// Maximum recycled transient builder `Vec` buffers kept per thread.
const MAX_POOLED_PROP_VECS: usize = 64;
const MAX_POOLED_CHILD_VECS: usize = 64;

struct Chunk {
    ptr: NonNull<u8>,
    capacity: usize,
    offset: usize,
}

impl Chunk {
    fn new(capacity: usize) -> Self {
        let layout = Layout::from_size_align(capacity, 16).expect("valid chunk layout");
        // SAFETY: `capacity > 0` and alignment is a power of two.
        let raw = unsafe { alloc(layout) };
        let ptr = NonNull::new(raw).unwrap_or_else(|| std::alloc::handle_alloc_error(layout));
        Self { ptr, capacity, offset: 0 }
    }

    #[inline]
    fn alloc_raw(&mut self, size: usize, align: usize) -> Option<NonNull<u8>> {
        let align_mask = align.saturating_sub(1);
        let aligned = (self.offset + align_mask) & !align_mask;
        let end = aligned.checked_add(size)?;
        if end > self.capacity {
            return None;
        }
        self.offset = end;
        // SAFETY: `aligned <= self.capacity` and within the same allocation.
        Some(unsafe { NonNull::new_unchecked(self.ptr.as_ptr().add(aligned)) })
    }
}

impl Drop for Chunk {
    fn drop(&mut self) {
        let layout = Layout::from_size_align(self.capacity, 16).expect("valid chunk layout");
        // SAFETY: matches allocation in `Chunk::new`.
        unsafe { dealloc(self.ptr.as_ptr(), layout) };
    }
}

struct ArenaDropEntry {
    ptr: *mut u8,
    drop_fn: unsafe fn(*mut u8),
}

/// Chunked bump arena storing ephemeral mount/diff values and running their destructors on reset.
pub struct MountArena {
    chunks: Vec<Chunk>,
    active_chunk: usize,
    drops: Vec<ArenaDropEntry>,
    valid: Rc<Cell<bool>>,
    rest_registered: Cell<bool>,
}

impl MountArena {
    /// Creates an empty arena; its first chunk is allocated lazily on first allocation.
    pub fn new() -> Self {
        Self {
            chunks: Vec::new(),
            active_chunk: 0,
            drops: Vec::new(),
            valid: Rc::new(Cell::new(true)),
            rest_registered: Cell::new(false),
        }
    }

    /// Allocates `value` inside the arena and returns a guarded [`ArenaBox`].
    #[inline]
    pub fn alloc<T>(&mut self, value: T) -> ArenaBox<T> {
        let size = size_of::<T>().max(1);
        let align = align_of::<T>().max(1);
        let ptr = self.alloc_layout(size, align).cast::<T>();
        // SAFETY: `ptr` is aligned and has space for `T`.
        unsafe { ptr::write(ptr.as_ptr(), value) };
        if needs_drop::<T>() {
            unsafe fn drop_in_place_erased<T>(raw: *mut u8) {
                unsafe { ptr::drop_in_place(raw as *mut T) };
            }
            self.drops.push(ArenaDropEntry {
                ptr: ptr.as_ptr() as *mut u8,
                drop_fn: drop_in_place_erased::<T>,
            });
        }
        ArenaBox {
            ptr,
            valid: self.valid.clone(),
            _marker: PhantomData,
        }
    }

    /// Allocates a copy-initialized slice of `T: Copy` inside the arena.
    #[inline]
    pub fn alloc_slice_copy<T: Copy>(&mut self, src: &[T]) -> ArenaSlice<T> {
        let len = src.len();
        if len == 0 {
            return ArenaSlice {
                ptr: NonNull::dangling(),
                len: 0,
                valid: self.valid.clone(),
                _marker: PhantomData,
            };
        }
        let byte_len = len.checked_mul(size_of::<T>()).expect("slice byte size overflow");
        let align = align_of::<T>().max(1);
        let ptr = self.alloc_layout(byte_len, align).cast::<T>();
        // SAFETY: `ptr` has space for `len` elements of `T` and does not overlap `src`.
        unsafe { ptr::copy_nonoverlapping(src.as_ptr(), ptr.as_ptr(), len) };
        ArenaSlice {
            ptr,
            len,
            valid: self.valid.clone(),
            _marker: PhantomData,
        }
    }

    #[inline]
    fn alloc_layout(&mut self, size: usize, align: usize) -> NonNull<u8> {
        if let Some(chunk) = self.chunks.get_mut(self.active_chunk) {
            if let Some(ptr) = chunk.alloc_raw(size, align) {
                return ptr;
            }
        }
        self.alloc_layout_slow(size, align)
    }

    #[cold]
    #[inline(never)]
    fn alloc_layout_slow(&mut self, size: usize, align: usize) -> NonNull<u8> {
        // Advance to an existing retained chunk if one fits.
        while self.active_chunk + 1 < self.chunks.len() {
            self.active_chunk += 1;
            if let Some(ptr) = self.chunks[self.active_chunk].alloc_raw(size, align) {
                return ptr;
            }
        }
        let chunk_cap = MOUNT_ARENA_CHUNK_BYTES.max(size.saturating_add(align));
        self.chunks.push(Chunk::new(chunk_cap));
        self.active_chunk = self.chunks.len() - 1;
        self.chunks[self.active_chunk]
            .alloc_raw(size, align)
            .expect("fresh chunk fits requested allocation")
    }

    /// Drops all registered payloads in LIFO order, invalidates outstanding handles, and resets
    /// chunk offsets to zero while retaining chunk memory for the next frame/mount.
    pub fn clear(&mut self) {
        // Flip the old validity flag before running destructors so no stale handle can escape.
        self.valid.set(false);
        self.valid = Rc::new(Cell::new(true));

        while let Some(entry) = self.drops.pop() {
            // SAFETY: each entry was registered once for a live value in this arena.
            unsafe { (entry.drop_fn)(entry.ptr) };
        }
        for chunk in &mut self.chunks {
            chunk.offset = 0;
        }
        self.active_chunk = 0;
        if self.total_capacity() > RESTING_CHUNK_BYTES {
            self.schedule_idle_trim();
        }
    }

    /// Total allocated byte capacity across all retained chunks.
    pub fn total_capacity(&self) -> usize {
        self.chunks.iter().map(|c| c.capacity).sum()
    }

    /// Shrinks retained arena capacity down to at most [`RESTING_CHUNK_BYTES`] (64 KiB) when empty.
    pub fn trim_to_resting(&mut self) -> bool {
        if !self.drops.is_empty() || self.chunks.iter().any(|c| c.offset > 0) {
            return false;
        }
        let before = self.total_capacity();
        if before <= RESTING_CHUNK_BYTES {
            return false;
        }
        self.chunks.clear();
        self.chunks.push(Chunk::new(RESTING_CHUNK_BYTES));
        self.active_chunk = 0;
        if self.drops.capacity() > 256 {
            self.drops.shrink_to(64);
        }
        true
    }

    #[cold]
    #[inline(never)]
    fn schedule_idle_trim(&self) {
        rest_after_burst(&self.rest_registered, || {
            || {
                let arena_trimmed = MOUNT_ARENA
                    .try_with(|cell| {
                        let depth = SCOPE_DEPTH.try_with(|d| d.get()).unwrap_or(1);
                        if depth == 0 {
                            cell.borrow_mut().trim_to_resting()
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);
                let pools_trimmed = trim_builder_pools();
                arena_trimmed || pools_trimmed
            }
        });
    }
}

impl Default for MountArena {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for MountArena {
    fn drop(&mut self) {
        self.valid.set(false);
        while let Some(entry) = self.drops.pop() {
            // SAFETY: each entry was registered once for a live value in this arena.
            unsafe { (entry.drop_fn)(entry.ptr) };
        }
    }
}

/// Safe handle to a value allocated inside [`MountArena`]; panics if dereferenced after reset.
pub struct ArenaBox<T> {
    ptr: NonNull<T>,
    valid: Rc<Cell<bool>>,
    _marker: PhantomData<T>,
}

impl<T> Deref for ArenaBox<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        assert!(self.valid.get(), "ArenaBox dereferenced after MountArena::clear()");
        // SAFETY: valid flag proves the arena chunk has not been reset since allocation.
        unsafe { self.ptr.as_ref() }
    }
}

impl<T> DerefMut for ArenaBox<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        assert!(self.valid.get(), "ArenaBox mutably dereferenced after MountArena::clear()");
        // SAFETY: valid flag proves the arena chunk has not been reset and `&mut self` is exclusive.
        unsafe { self.ptr.as_mut() }
    }
}

/// Safe handle to a `Copy` slice allocated inside [`MountArena`].
pub struct ArenaSlice<T: Copy> {
    ptr: NonNull<T>,
    len: usize,
    valid: Rc<Cell<bool>>,
    _marker: PhantomData<[T]>,
}

impl<T: Copy> Deref for ArenaSlice<T> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        assert!(self.valid.get(), "ArenaSlice dereferenced after MountArena::clear()");
        if self.len == 0 {
            return &[];
        }
        // SAFETY: valid flag proves slice memory is live and initialized.
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len) }
    }
}

ferroui_base::ferro_thread_local! {
    static MOUNT_ARENA: RefCell<MountArena> = RefCell::new(MountArena::new());
    static SCOPE_DEPTH: Cell<u32> = const { Cell::new(0) };
    static PROP_VEC_POOL: RefCell<Vec<Vec<PropEntry>>> = const { RefCell::new(Vec::new()) };
    static CHILD_VEC_POOL: RefCell<Vec<Vec<Element>>> = const { RefCell::new(Vec::new()) };
}

/// RAII scope guard for nested mounts and reconciliations.
///
/// Resets the thread-local [`MountArena`] when the outermost scope exits (`scope_depth == 0`),
/// preventing dangling references during nested draws and avoiding leaks on unwind.
pub struct MountArenaScope {
    _not_send: PhantomData<*const ()>,
}

impl MountArenaScope {
    /// Enters a mount/patch arena scope on the current UI thread.
    #[inline]
    pub fn enter() -> Self {
        SCOPE_DEPTH.with(|depth| depth.set(depth.get() + 1));
        Self { _not_send: PhantomData }
    }

    /// Current nesting depth on this thread.
    #[inline]
    pub fn depth() -> u32 {
        SCOPE_DEPTH.with(|depth| depth.get())
    }
}

impl Drop for MountArenaScope {
    #[inline]
    fn drop(&mut self) {
        let _ = SCOPE_DEPTH.try_with(|depth| {
            let next = depth.get().saturating_sub(1);
            depth.set(next);
            if next == 0 {
                let _ = MOUNT_ARENA.try_with(|arena| arena.borrow_mut().clear());
            }
        });
    }
}

/// Runs `f` with mutable access to the thread-local [`MountArena`].
#[inline]
pub fn with_mount_arena<R>(f: impl FnOnce(&mut MountArena) -> R) -> R {
    MOUNT_ARENA.with(|arena| f(&mut arena.borrow_mut()))
}

/// Rents a recycled `Vec<PropEntry>` for transient `ElementBuilder` property lists.
#[inline]
pub(crate) fn rent_prop_vec(min_cap: usize) -> Vec<PropEntry> {
    PROP_VEC_POOL
        .try_with(|pool| pool.borrow_mut().pop())
        .ok()
        .flatten()
        .unwrap_or_else(|| Vec::with_capacity(min_cap))
}

/// Returns an emptied `Vec<PropEntry>` back to the thread-local pool for reuse.
#[inline]
pub(crate) fn recycle_prop_vec(mut vec: Vec<PropEntry>) {
    vec.clear();
    if vec.capacity() == 0 || vec.capacity() > 64 {
        return;
    }
    let _ = PROP_VEC_POOL.try_with(|pool| {
        let mut pool = pool.borrow_mut();
        if pool.len() < MAX_POOLED_PROP_VECS {
            pool.push(vec);
        }
    });
}

/// Rents a recycled `Vec<Element>` for transient `ElementBuilder` child lists.
#[inline]
pub(crate) fn rent_child_vec(min_cap: usize) -> Vec<Element> {
    CHILD_VEC_POOL
        .try_with(|pool| pool.borrow_mut().pop())
        .ok()
        .flatten()
        .unwrap_or_else(|| Vec::with_capacity(min_cap))
}

/// Returns an emptied `Vec<Element>` back to the thread-local pool for reuse.
#[inline]
pub(crate) fn recycle_child_vec(mut vec: Vec<Element>) {
    vec.clear();
    if vec.capacity() == 0 || vec.capacity() > 128 {
        return;
    }
    let _ = CHILD_VEC_POOL.try_with(|pool| {
        let mut pool = pool.borrow_mut();
        if pool.len() < MAX_POOLED_CHILD_VECS {
            pool.push(vec);
        }
    });
}

fn trim_builder_pools() -> bool {
    let mut trimmed = false;
    let _ = PROP_VEC_POOL.try_with(|pool| {
        let mut pool = pool.borrow_mut();
        if pool.len() > 8 {
            pool.truncate(8);
            pool.shrink_to(8);
            trimmed = true;
        }
    });
    let _ = CHILD_VEC_POOL.try_with(|pool| {
        let mut pool = pool.borrow_mut();
        if pool.len() > 8 {
            pool.truncate(8);
            pool.shrink_to(8);
            trimmed = true;
        }
    });
    trimmed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mount_arena_resets_only_at_outermost_scope_and_runs_drops() {
        let dropped = Rc::new(Cell::new(0usize));
        struct DropCounter(Rc<Cell<usize>>);
        impl Drop for DropCounter {
            fn drop(&mut self) {
                self.0.set(self.0.get() + 1);
            }
        }

        {
            let _outer = MountArenaScope::enter();
            assert_eq!(MountArenaScope::depth(), 1);
            let outer_box = with_mount_arena(|arena| arena.alloc(DropCounter(dropped.clone())));
            {
                let _inner = MountArenaScope::enter();
                assert_eq!(MountArenaScope::depth(), 2);
                let _inner_box = with_mount_arena(|arena| arena.alloc(DropCounter(dropped.clone())));
                let slice = with_mount_arena(|arena| arena.alloc_slice_copy(&[1u32, 2, 3, 4]));
                assert_eq!(&*slice, &[1, 2, 3, 4]);
            }
            // Inner scope exit must NOT clear the arena while outer scope is active.
            assert_eq!(dropped.get(), 0);
            assert_eq!(outer_box.0.get(), 0);
        }
        // Outermost scope drop clears arena and runs both destructors.
        assert_eq!(MountArenaScope::depth(), 0);
        assert_eq!(dropped.get(), 2);
    }

    #[test]
    fn mount_arena_trims_to_resting_budget() {
        let mut arena = MountArena::new();
        let _ = arena.alloc(42u64);
        assert!(arena.total_capacity() >= MOUNT_ARENA_CHUNK_BYTES);
        arena.clear();
        assert!(arena.trim_to_resting());
        assert_eq!(arena.total_capacity(), RESTING_CHUNK_BYTES);
    }
}
