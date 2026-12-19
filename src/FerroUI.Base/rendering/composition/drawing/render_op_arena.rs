//! Slab-pooled byte arena backing recorded [`RenderDataWriter`](super::RenderDataWriter) streams
//! (Modernization Track 4).
//!
//! Ordinary UI controls record 32–320 bytes of drawing operations. Allocating an individual
//! `Vec<u8>` per `CompositionRenderData` and `ServerCompositionRenderData` generates ~10–20 small
//! allocator blocks per 5-element tile. `RenderOpArena` packs finalized recordings up to
//! [`MAX_SLICE_BYTES`] into recycled 64 KiB fixed-address slabs referenced by compact 12-byte
//! [`RenderSlice`] handles, and returns excess empty slabs during `#889` idle rest.

use crate::utilities::rest_after_burst;
use std::alloc::{alloc, dealloc, Layout};
use std::cell::{Cell, UnsafeCell};
use std::ptr::NonNull;

/// Size of each slab chunk (64 KiB). Fixed after allocation so live [`RenderSlice`] pointers never
/// move even as additional chunks are added to the arena.
pub const CHUNK_BYTES: usize = 64 * 1024;

/// Maximum recording length packed into the slab arena; larger recordings keep a dedicated `Vec`.
pub const MAX_SLICE_BYTES: usize = 4096;

/// Number of empty chunks retained across idle periods before `#889` releases the rest.
const RESTING_FREE_CHUNKS: usize = 2;

/// Alignment of slab chunks and slice offsets inside a chunk.
const SLAB_ALIGN: usize = 8;

/// Compact 12-byte handle to an immutable byte range inside the current thread's [`RenderOpArena`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RenderSlice {
    pub chunk_idx: u32,
    pub offset: u32,
    pub len: u32,
}

const _: () = assert!(std::mem::size_of::<RenderSlice>() == 12);

/// Diagnostics snapshot for tests and memory telemetry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderOpArenaStats {
    pub allocated_chunks: usize,
    pub free_chunks: usize,
    pub live_slices: usize,
    pub live_bytes: usize,
}

struct SlabChunk {
    /// Non-null when backed by a `CHUNK_BYTES`-byte allocation; dangling when released at rest.
    ptr: NonNull<u8>,
    cap: u32,
    cursor: u32,
    live_slices: u32,
}

impl SlabChunk {
    fn allocate() -> Self {
        let layout = Layout::from_size_align(CHUNK_BYTES, SLAB_ALIGN).expect("valid slab layout");
        // SAFETY: `CHUNK_BYTES` is non-zero and `SLAB_ALIGN` is a power of two.
        let raw = unsafe { alloc(layout) };
        let Some(ptr) = NonNull::new(raw) else {
            std::alloc::handle_alloc_error(layout);
        };
        Self { ptr, cap: CHUNK_BYTES as u32, cursor: 0, live_slices: 0 }
    }

    fn release_backing(&mut self) {
        if self.cap != 0 {
            debug_assert_eq!(self.live_slices, 0, "releasing slab chunk with live slices");
            let layout = Layout::from_size_align(self.cap as usize, SLAB_ALIGN).expect("valid slab layout");
            // SAFETY: `self.ptr` was allocated with `layout` in `SlabChunk::allocate`.
            unsafe { dealloc(self.ptr.as_ptr(), layout) };
            self.ptr = NonNull::dangling();
            self.cap = 0;
            self.cursor = 0;
        }
    }
}

impl Drop for SlabChunk {
    fn drop(&mut self) {
        if self.cap != 0 {
            let layout = Layout::from_size_align(self.cap as usize, SLAB_ALIGN).expect("valid slab layout");
            // SAFETY: `self.ptr` was allocated with `layout` in `SlabChunk::allocate`.
            unsafe { dealloc(self.ptr.as_ptr(), layout) };
            self.cap = 0;
        }
    }
}

/// Thread-local slab allocator backing [`RenderSlice`] handles.
pub struct RenderOpArena {
    chunks: Vec<SlabChunk>,
    active_chunk: Option<u32>,
    free_chunks: Vec<u32>,
    empty_slots: Vec<u32>,
    rest_registered: Cell<bool>,
    total_live_slices: usize,
    total_live_bytes: usize,
}

impl Default for RenderOpArena {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOpArena {
    pub const fn new() -> Self {
        Self {
            chunks: Vec::new(),
            active_chunk: None,
            free_chunks: Vec::new(),
            empty_slots: Vec::new(),
            rest_registered: Cell::new(false),
            total_live_slices: 0,
            total_live_bytes: 0,
        }
    }

    #[inline]
    fn align_up(offset: u32) -> u32 {
        (offset + 3) & !3
    }

    fn acquire_chunk(&mut self) -> u32 {
        if let Some(idx) = self.free_chunks.pop() {
            let chunk = &mut self.chunks[idx as usize];
            debug_assert_eq!(chunk.live_slices, 0);
            debug_assert_ne!(chunk.cap, 0);
            chunk.cursor = 0;
            return idx;
        }
        let chunk = SlabChunk::allocate();
        let idx = if let Some(slot) = self.empty_slots.pop() {
            self.chunks[slot as usize] = chunk;
            slot
        } else {
            let idx = self.chunks.len() as u32;
            self.chunks.push(chunk);
            idx
        };
        if self.chunks.len() > RESTING_FREE_CHUNKS {
            self.register_rest_after_burst();
        }
        idx
    }

    fn register_rest_after_burst(&self) {
        rest_after_burst(&self.rest_registered, || {
            || {
                let _ = shrink_current_thread_arena_at_rest();
                true
            }
        });
    }

    /// Reserves `len` bytes in a slab and returns `(slice, dst_ptr)` for the caller to initialize.
    /// Returns `None` if `len == 0` or `len > MAX_SLICE_BYTES`.
    pub fn alloc_raw(&mut self, len: usize) -> Option<(RenderSlice, *mut u8)> {
        if len == 0 || len > MAX_SLICE_BYTES {
            return None;
        }
        let len_u32 = len as u32;
        let chunk_idx = match self.active_chunk {
            Some(idx) => {
                let chunk = &self.chunks[idx as usize];
                let aligned = Self::align_up(chunk.cursor);
                if aligned.saturating_add(len_u32) <= chunk.cap {
                    idx
                } else {
                    // Retire the exhausted active chunk (recycle immediately if already empty).
                    if chunk.live_slices == 0 {
                        let c = &mut self.chunks[idx as usize];
                        c.cursor = 0;
                        self.free_chunks.push(idx);
                    }
                    let next = self.acquire_chunk();
                    self.active_chunk = Some(next);
                    next
                }
            }
            None => {
                let next = self.acquire_chunk();
                self.active_chunk = Some(next);
                next
            }
        };

        let chunk = &mut self.chunks[chunk_idx as usize];
        let offset = Self::align_up(chunk.cursor);
        chunk.cursor = offset + len_u32;
        chunk.live_slices += 1;
        self.total_live_slices += 1;
        self.total_live_bytes += len;

        // SAFETY: `offset + len_u32 <= chunk.cap`, and `chunk.ptr` is backed by `chunk.cap` bytes.
        let dst = unsafe { chunk.ptr.as_ptr().add(offset as usize) };
        Some((RenderSlice { chunk_idx, offset, len: len_u32 }, dst))
    }

    /// Copies `bytes` into the slab arena and returns its 12-byte handle.
    pub fn alloc_copy(&mut self, bytes: &[u8]) -> Option<RenderSlice> {
        let (slice, dst) = self.alloc_raw(bytes.len())?;
        // SAFETY: `dst` points to `bytes.len()` disjoint writable bytes in the slab.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len()) };
        Some(slice)
    }

    /// Pointer to the start of `slice`.
    #[inline]
    pub fn slice_ptr(&self, slice: RenderSlice) -> *const u8 {
        let chunk = &self.chunks[slice.chunk_idx as usize];
        debug_assert!(slice.offset.saturating_add(slice.len) <= chunk.cap);
        // SAFETY: `slice.offset + slice.len <= chunk.cap` while the slice is live.
        unsafe { chunk.ptr.as_ptr().add(slice.offset as usize) }
    }

    /// Releases a live [`RenderSlice`]; recycles its chunk once all slices in that chunk are freed.
    pub fn release(&mut self, slice: RenderSlice) {
        let Some(chunk) = self.chunks.get_mut(slice.chunk_idx as usize) else {
            return;
        };
        if chunk.live_slices == 0 {
            return;
        }
        chunk.live_slices -= 1;
        self.total_live_slices = self.total_live_slices.saturating_sub(1);
        self.total_live_bytes = self.total_live_bytes.saturating_sub(slice.len as usize);
        if chunk.live_slices == 0 {
            chunk.cursor = 0;
            if self.active_chunk != Some(slice.chunk_idx) {
                self.free_chunks.push(slice.chunk_idx);
                if self.free_chunks.len() > RESTING_FREE_CHUNKS {
                    self.register_rest_after_burst();
                }
            }
        }
    }

    /// Releases excess empty slab chunks during `#889` idle rest.
    pub fn shrink_at_rest(&mut self) -> bool {
        let mut freed_any = false;
        while self.free_chunks.len() > RESTING_FREE_CHUNKS {
            if let Some(idx) = self.free_chunks.pop() {
                if let Some(chunk) = self.chunks.get_mut(idx as usize) {
                    if chunk.live_slices == 0 && chunk.cap != 0 {
                        chunk.release_backing();
                        self.empty_slots.push(idx);
                        freed_any = true;
                    }
                }
            }
        }
        freed_any
    }

    pub fn stats(&self) -> RenderOpArenaStats {
        let allocated_chunks = self.chunks.iter().filter(|c| c.cap != 0).count();
        RenderOpArenaStats {
            allocated_chunks,
            free_chunks: self.free_chunks.len(),
            live_slices: self.total_live_slices,
            live_bytes: self.total_live_bytes,
        }
    }
}

/// Maximum concurrently addressable 64 KiB shared slabs (65,536 * 64 KiB = 4 GiB ceiling).
const MAX_SHARED_SLABS: usize = 65_536;

/// Maximum empty shared slabs kept warm in the global pool before eager deallocation.
const MAX_POOLED_FREE_SLABS: usize = 16;

#[repr(C, align(64))]
struct SharedSlab {
    /// Active reference count: `+1` while held as a thread's active slab, plus `+1` per live
    /// [`RenderSlice`]. Transitions `1 -> 0` on the unique thread that drops the final reference.
    /// Padded onto its own 64-byte cache line so atomic refcount updates do not false-share with
    /// recorded opcode bytes in `data[0..60]`.
    ref_count: std::sync::atomic::AtomicU32,
    _pad: [u8; 60],
    data: [u8; CHUNK_BYTES],
}

impl SharedSlab {
    fn allocate() -> *mut Self {
        let layout = Layout::new::<Self>();
        // SAFETY: `SharedSlab` has non-zero size and power-of-two alignment.
        let raw = unsafe { alloc(layout) } as *mut Self;
        if raw.is_null() {
            std::alloc::handle_alloc_error(layout);
        }
        // SAFETY: `raw` is properly aligned and points to uninitialized `SharedSlab` storage;
        // initialize `ref_count = 1` (owned by acquiring thread) without zeroing 64 KiB of data.
        unsafe {
            std::ptr::addr_of_mut!((*raw).ref_count).write(std::sync::atomic::AtomicU32::new(1));
        }
        raw
    }

    unsafe fn deallocate(ptr: *mut Self) {
        let layout = Layout::new::<Self>();
        // SAFETY: `ptr` was allocated with `Layout::new::<Self>()` in `SharedSlab::allocate`.
        unsafe { dealloc(ptr as *mut u8, layout) };
    }
}

static SHARED_SLAB_TABLE: [std::sync::atomic::AtomicPtr<SharedSlab>; MAX_SHARED_SLABS] =
    [const { std::sync::atomic::AtomicPtr::new(std::ptr::null_mut()) }; MAX_SHARED_SLABS];

struct SharedSlabPool {
    next_id: u32,
    free_slabs: Vec<u32>,
    empty_ids: Vec<u32>,
    allocated_chunks: usize,
}

impl SharedSlabPool {
    const fn new() -> Self {
        Self {
            next_id: 0,
            free_slabs: Vec::new(),
            empty_ids: Vec::new(),
            allocated_chunks: 0,
        }
    }
}

static SHARED_SLAB_POOL: std::sync::Mutex<SharedSlabPool> = std::sync::Mutex::new(SharedSlabPool::new());

fn acquire_shared_slab() -> Option<(u32, *mut SharedSlab)> {
    let mut pool = SHARED_SLAB_POOL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(idx) = pool.free_slabs.pop() {
        let ptr = SHARED_SLAB_TABLE[idx as usize].load(std::sync::atomic::Ordering::Acquire);
        debug_assert!(!ptr.is_null());
        // SAFETY: `idx` was in `free_slabs` with `ref_count == 0` and exclusive pool ownership.
        unsafe { (*ptr).ref_count.store(1, std::sync::atomic::Ordering::Release) };
        return Some((idx, ptr));
    }
    let idx = if let Some(slot) = pool.empty_ids.pop() {
        slot
    } else if (pool.next_id as usize) < MAX_SHARED_SLABS {
        let id = pool.next_id;
        pool.next_id += 1;
        id
    } else {
        return None;
    };
    let ptr = SharedSlab::allocate();
    SHARED_SLAB_TABLE[idx as usize].store(ptr, std::sync::atomic::Ordering::Release);
    pool.allocated_chunks += 1;
    Some((idx, ptr))
}

fn release_shared_slab_ref(idx: u32, ptr: *mut SharedSlab) {
    // SAFETY: Caller owned one reference on `*ptr`.
    let prev = unsafe { (*ptr).ref_count.fetch_sub(1, std::sync::atomic::Ordering::AcqRel) };
    debug_assert!(prev >= 1);
    if prev == 1 {
        let mut pool = SHARED_SLAB_POOL.lock().unwrap_or_else(|e| e.into_inner());
        if pool.free_slabs.len() < MAX_POOLED_FREE_SLABS {
            pool.free_slabs.push(idx);
        } else {
            SHARED_SLAB_TABLE[idx as usize].store(std::ptr::null_mut(), std::sync::atomic::Ordering::Release);
            pool.allocated_chunks = pool.allocated_chunks.saturating_sub(1);
            pool.empty_ids.push(idx);
            drop(pool);
            // SAFETY: No references remain (`prev == 1` with `AcqRel`) and table slot is cleared.
            unsafe { SharedSlab::deallocate(ptr) };
            // Only schedule idle rest trim when a large burst (> 1 MiB of slabs) overflowed the
            // warm pool, matching `resting.rs`'s contract (never during steady-state frames).
            let _ = THREAD_SLAB_CACHE.try_with(|cell| {
                // SAFETY: leaf access on current thread; never re-enters `THREAD_SLAB_CACHE`.
                unsafe { (*cell.get()).register_rest() };
            });
        }
    }
}

fn shrink_shared_pool_at_rest() -> bool {
    let mut to_free: Vec<*mut SharedSlab> = Vec::new();
    {
        let mut pool = SHARED_SLAB_POOL.lock().unwrap_or_else(|e| e.into_inner());
        while pool.free_slabs.len() > RESTING_FREE_CHUNKS {
            if let Some(idx) = pool.free_slabs.pop() {
                let ptr = SHARED_SLAB_TABLE[idx as usize]
                    .swap(std::ptr::null_mut(), std::sync::atomic::Ordering::AcqRel);
                if !ptr.is_null() {
                    pool.allocated_chunks = pool.allocated_chunks.saturating_sub(1);
                    pool.empty_ids.push(idx);
                    to_free.push(ptr);
                }
            }
        }
    }
    let freed_any = !to_free.is_empty();
    for ptr in to_free {
        // SAFETY: Slabs popped from `free_slabs` have `ref_count == 0` and table slot cleared.
        unsafe { SharedSlab::deallocate(ptr) };
    }
    freed_any
}

struct ThreadSlabCache {
    active: Option<(u32, *mut SharedSlab)>,
    cursor: u32,
    rest_registered: Cell<bool>,
}

impl ThreadSlabCache {
    const fn new() -> Self {
        Self { active: None, cursor: 0, rest_registered: Cell::new(false) }
    }

    fn alloc_raw(&mut self, len: usize) -> Option<(RenderSlice, *mut u8)> {
        if len == 0 || len > MAX_SLICE_BYTES {
            return None;
        }
        let len_u32 = len as u32;
        let (idx, ptr) = match self.active {
            Some((idx, ptr)) => {
                let aligned = RenderOpArena::align_up(self.cursor);
                if aligned.saturating_add(len_u32) <= CHUNK_BYTES as u32 {
                    (idx, ptr)
                } else if unsafe { (*ptr).ref_count.load(std::sync::atomic::Ordering::Acquire) } == 1 {
                    // All previously allocated slices in this active slab have already been freed.
                    self.cursor = 0;
                    (idx, ptr)
                } else {
                    self.active = None;
                    release_shared_slab_ref(idx, ptr);
                    let next = acquire_shared_slab()?;
                    self.active = Some(next);
                    self.cursor = 0;
                    next
                }
            }
            None => {
                let next = acquire_shared_slab()?;
                self.active = Some(next);
                self.cursor = 0;
                next
            }
        };

        let offset = RenderOpArena::align_up(self.cursor);
        self.cursor = offset + len_u32;
        // SAFETY: `ptr` is live while held in `self.active` (`ref_count >= 1`).
        unsafe { (*ptr).ref_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed) };

        // SAFETY: `offset + len_u32 <= CHUNK_BYTES` and `data` is disjoint from every other slice.
        let dst = unsafe { (*ptr).data.as_mut_ptr().add(offset as usize) };
        Some((RenderSlice { chunk_idx: idx, offset, len: len_u32 }, dst))
    }

    #[cold]
    #[inline(never)]
    fn register_rest(&self) {
        // Return `true` so the thread-global arena stays registered across future bursts.
        rest_after_burst(&self.rest_registered, || {
            || {
                let _ = shrink_current_thread_arena_at_rest();
                true
            }
        });
    }

    fn release_idle_active(&mut self) {
        if let Some((idx, ptr)) = self.active {
            // SAFETY: `self.active` owns one reference on `*ptr`.
            if unsafe { (*ptr).ref_count.load(std::sync::atomic::Ordering::Acquire) } == 1 {
                self.active = None;
                self.cursor = 0;
                release_shared_slab_ref(idx, ptr);
            }
        }
    }
}

impl Drop for ThreadSlabCache {
    fn drop(&mut self) {
        if let Some((idx, ptr)) = self.active.take() {
            release_shared_slab_ref(idx, ptr);
        }
    }
}

crate::ferro_thread_local! {
    static THREAD_SLAB_CACHE: UnsafeCell<ThreadSlabCache> = const { UnsafeCell::new(ThreadSlabCache::new()) };
    static SCRATCH_WRITER_BUF: UnsafeCell<Vec<u8>> = const { UnsafeCell::new(Vec::new()) };
}

/// Copies `bytes` into the shared slab-pooled [`RenderOpArena`] and returns `(slice, direct_ptr)`.
/// Safe to read and release from any thread; `direct_ptr` remains valid until `release(slice)`.
#[inline]
pub(crate) fn alloc_copy_with_ptr(bytes: &[u8]) -> Option<(RenderSlice, NonNull<u8>)> {
    let (slice, dst) = THREAD_SLAB_CACHE
        .try_with(|cell| {
            // SAFETY: leaf access on current thread; does not re-enter `THREAD_SLAB_CACHE`.
            unsafe { (*cell.get()).alloc_raw(bytes.len()) }
        })
        .ok()??;
    // SAFETY: `dst` points to `bytes.len()` disjoint writable bytes inside the slab.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len()) };
    Some((slice, unsafe { NonNull::new_unchecked(dst) }))
}

/// Copies `bytes` into the shared slab-pooled [`RenderOpArena`] (safe to read and release from any thread).
#[cfg(test)]
#[inline]
pub(crate) fn alloc_copy(bytes: &[u8]) -> Option<RenderSlice> {
    alloc_copy_with_ptr(bytes).map(|(slice, _)| slice)
}

/// Reserves `len` zero-initialized bytes in the shared slab-pooled [`RenderOpArena`].
#[inline]
pub(crate) fn alloc_zeroed(len: usize) -> Option<(RenderSlice, NonNull<u8>)> {
    let (slice, ptr) = THREAD_SLAB_CACHE
        .try_with(|cell| {
            // SAFETY: leaf access on current thread; does not re-enter `THREAD_SLAB_CACHE`.
            unsafe { (*cell.get()).alloc_raw(len) }
        })
        .ok()??;
    // SAFETY: `ptr` owns `len` disjoint writable bytes inside the slab.
    unsafe { std::ptr::write_bytes(ptr, 0, len) };
    Some((slice, unsafe { NonNull::new_unchecked(ptr) }))
}

/// Returns a byte slice view of a live `RenderSlice`. Safe from any thread.
///
/// # Safety
/// `slice` must be live (not yet released) and `visible_len <= slice.len`.
#[cfg(test)]
#[inline]
pub(crate) unsafe fn slice_bytes<'a>(slice: RenderSlice, visible_len: usize) -> &'a [u8] {
    debug_assert!(visible_len <= slice.len as usize);
    debug_assert!((slice.chunk_idx as usize) < MAX_SHARED_SLABS);
    debug_assert!(slice.offset.saturating_add(slice.len) <= CHUNK_BYTES as u32);
    let ptr = SHARED_SLAB_TABLE[slice.chunk_idx as usize].load(std::sync::atomic::Ordering::Acquire);
    debug_assert!(!ptr.is_null(), "RenderSlice references released slab {}", slice.chunk_idx);
    // SAFETY: `slice` holds a live refcount on `*ptr`, so `data[offset..offset+visible_len]`
    // remains valid and immutable for the lifetime of the slice owner.
    unsafe { std::slice::from_raw_parts((*ptr).data.as_ptr().add(slice.offset as usize), visible_len) }
}

/// Releases one slice reference on slab `chunk_idx` back to the shared slab pool.
/// Safe from any thread and during thread teardown.
#[inline]
pub(crate) fn release_chunk(chunk_idx: u32) {
    let idx = chunk_idx as usize;
    if idx >= MAX_SHARED_SLABS {
        return;
    }
    let ptr = SHARED_SLAB_TABLE[idx].load(std::sync::atomic::Ordering::Acquire);
    if ptr.is_null() {
        return;
    }
    release_shared_slab_ref(chunk_idx, ptr);
}

/// Releases `slice` back to the shared slab pool. Safe from any thread and during thread teardown.
#[cfg(test)]
#[inline]
pub(crate) fn release(slice: RenderSlice) {
    release_chunk(slice.chunk_idx);
}

/// Takes a recycled scratch `Vec<u8>` for incremental recording before sealing into the slab arena.
#[inline(always)]
pub(crate) fn take_scratch_buffer() -> Vec<u8> {
    SCRATCH_WRITER_BUF
        .try_with(|cell| {
            // SAFETY: leaf access on current thread; does not re-enter `SCRATCH_WRITER_BUF`.
            let mut buf = std::mem::take(unsafe { &mut *cell.get() });
            buf.clear();
            if buf.capacity() < 48 {
                buf.reserve(48);
            }
            buf
        })
        .unwrap_or_else(|_| Vec::with_capacity(48))
}

/// Returns a scratch `Vec<u8>` to the thread-local pool if its capacity is bounded.
#[inline(always)]
pub(crate) fn return_scratch_buffer(mut buf: Vec<u8>) {
    if buf.capacity() == 0 || buf.capacity() > MAX_SLICE_BYTES {
        return;
    }
    buf.clear();
    let _ = SCRATCH_WRITER_BUF.try_with(|cell| {
        // SAFETY: leaf access on current thread; does not re-enter `SCRATCH_WRITER_BUF`.
        let slot = unsafe { &mut *cell.get() };
        if buf.capacity() > slot.capacity() {
            *slot = buf;
        }
    });
}

/// Triggers idle rest compaction on the shared slab pool (primarily for tests/benchmarks).
pub fn shrink_current_thread_arena_at_rest() -> bool {
    let _ = THREAD_SLAB_CACHE.try_with(|cell| {
        // SAFETY: leaf access on current thread; does not re-enter `THREAD_SLAB_CACHE`.
        unsafe { (*cell.get()).release_idle_active() };
    });
    shrink_shared_pool_at_rest()
}

/// Returns a snapshot of the shared slab-pooled [`RenderOpArena`] statistics.
pub fn current_thread_arena_stats() -> RenderOpArenaStats {
    let pool = SHARED_SLAB_POOL.lock().unwrap_or_else(|e| e.into_inner());
    let allocated_chunks = pool.allocated_chunks;
    let free_chunks = pool.free_slabs.len();
    let mut live_slices = 0usize;
    for i in 0..(pool.next_id as usize) {
        let ptr = SHARED_SLAB_TABLE[i].load(std::sync::atomic::Ordering::Acquire);
        if !ptr.is_null() {
            // SAFETY: `SHARED_SLAB_POOL` lock prevents concurrent deallocation of `*ptr`.
            let rc = unsafe { (*ptr).ref_count.load(std::sync::atomic::Ordering::Relaxed) } as usize;
            live_slices = live_slices.saturating_add(rc);
        }
    }
    let active_chunks = allocated_chunks.saturating_sub(free_chunks);
    RenderOpArenaStats {
        allocated_chunks,
        free_chunks,
        live_slices,
        live_bytes: active_chunks.saturating_mul(CHUNK_BYTES),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rendering::composition::drawing::{RenderDataOpcode, RenderDataWriter};

    #[test]
    fn render_slice_packs_many_recordings_into_single_chunk() {
        let mut arena = RenderOpArena::new();
        let mut slices = Vec::new();
        for i in 0..500u32 {
            let payload = [(i & 0xff) as u8; 64];
            let slice = arena.alloc_copy(&payload).expect("small slice fits in arena");
            slices.push((slice, payload));
        }
        let stats = arena.stats();
        assert_eq!(stats.allocated_chunks, 1, "500 x 64B recordings should fit in one 64 KiB slab");
        assert_eq!(stats.live_slices, 500);
        for (slice, expected) in &slices {
            let ptr = arena.slice_ptr(*slice);
            let actual = unsafe { std::slice::from_raw_parts(ptr, slice.len as usize) };
            assert_eq!(actual, expected.as_slice());
        }
        for (slice, _) in slices {
            arena.release(slice);
        }
        assert_eq!(arena.stats().live_slices, 0);
    }

    #[test]
    fn releasing_chunks_recycles_and_shrink_at_rest_frees_excess() {
        let mut arena = RenderOpArena::new();
        // Fill 5 full chunks (each 64 KiB -> 16 slices of 4096 B each).
        let payload = vec![0xA5u8; MAX_SLICE_BYTES];
        let mut slices = Vec::new();
        for _ in 0..(16 * 5) {
            slices.push(arena.alloc_copy(&payload).expect("4 KiB slice fits"));
        }
        assert!(arena.stats().allocated_chunks >= 5);
        for slice in slices {
            arena.release(slice);
        }
        assert_eq!(arena.stats().live_slices, 0);
        assert!(arena.stats().free_chunks >= 4);
        assert!(arena.shrink_at_rest());
        assert!(arena.stats().free_chunks <= RESTING_FREE_CHUNKS);
    }

    #[test]
    fn writer_seal_mutate_and_exact_deserialize_preserve_bytes() {
        let mut writer = RenderDataWriter::new();
        writer.write_opcode(RenderDataOpcode::DrawRectangle);
        writer.write(42i32);
        let before = writer.written().to_vec();

        writer.seal_into_arena();
        assert!(writer.is_arena_backed());
        assert_eq!(writer.written(), before.as_slice());

        // Mutating an arena-backed writer transparently promotes back to mutable scratch.
        writer.write(99i32);
        assert!(!writer.is_arena_backed());
        assert_eq!(writer.length(), before.len() + 4);

        writer.rewind(before.len());
        writer.seal_into_arena();
        assert!(writer.is_arena_backed());
        assert_eq!(writer.written(), before.as_slice());

        // Single-shot deserialize allocates directly in the slab arena.
        let mut server_writer = RenderDataWriter::new();
        let dst = server_writer.reserve_exact_in_arena(before.len());
        dst.copy_from_slice(&before);
        assert!(server_writer.is_arena_backed());
        assert_eq!(server_writer.written(), before.as_slice());
    }

    #[test]
    fn shared_slices_survive_cross_thread_migration_and_producer_exit() {
        let slices: Vec<(RenderSlice, Vec<u8>)> = std::thread::spawn(|| {
            (0..256u32)
                .map(|i| {
                    let payload = vec![(i.wrapping_mul(31) & 0xff) as u8; 128];
                    let slice = alloc_copy(&payload).expect("slice fits in shared slab");
                    (slice, payload)
                })
                .collect()
        })
        .join()
        .expect("producer thread succeeded");

        // Producer thread has exited and dropped its ThreadSlabCache; slices must stay readable
        // and releasable on another thread.
        for (slice, expected) in slices {
            let bytes = unsafe { slice_bytes(slice, expected.len()) };
            assert_eq!(bytes, expected.as_slice());
            release(slice);
        }
    }
}
