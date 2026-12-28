//! The memory of the finished recordings of [`RenderDataWriter`](super::RenderDataWriter).
//!
//! Ordinary UI controls record 32 to 320 bytes of drawing operations, and a window has tens of thousands of recordings. One of up to
//! [`MAX_SLICE_BYTES`] is kept in a block of its length (`recording_block`), each freed on its own; the
//! functions of this module say what the calling thread has of them. [`RenderOpArena`] is the slab allocator for recordings that go together.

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

/// Diagnostics snapshot for tests and memory telemetry: of the slabs of an arena, or of the blocks of a thread
/// ([`current_thread_arena_stats`]), where each block is a chunk of its own.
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

crate::ferro_thread_local! {
    static SCRATCH_WRITER_BUF: UnsafeCell<Vec<u8>> = const { UnsafeCell::new(Vec::new()) };
}

/// Takes a recycled scratch `Vec<u8>` for incremental recording before it is sealed into a block.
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

/// Gives the freed blocks the calling thread keeps for its next recordings back to the allocator (primarily for tests and benchmarks: there are never
/// many of them). Returns whether there were any.
pub fn shrink_current_thread_arena_at_rest() -> bool {
    super::recording_block::release_freed()
}

/// Returns what the finished recordings of the calling thread take: `live_*` are those it made less those it freed, `free_chunks` the freed blocks it
/// keeps for the next ones.
pub fn current_thread_arena_stats() -> RenderOpArenaStats {
    super::recording_block::stats()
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

        // Single-shot deserialize writes directly into the block.
        let mut server_writer = RenderDataWriter::new();
        let dst = server_writer.reserve_exact_in_arena(before.len());
        dst.copy_from_slice(&before);
        assert!(server_writer.is_arena_backed());
        assert_eq!(server_writer.written(), before.as_slice());
    }

    /// A drawing that is made again, as long as before: neither thread gives its block back to take another one.
    #[test]
    fn a_recording_is_written_where_the_one_it_replaces_was() {
        let recording = |values: std::ops::Range<i32>| {
            let mut writer = RenderDataWriter::new();
            values.for_each(|value| writer.write(value));
            writer
        };
        let blocks = || {
            let stats = current_thread_arena_stats();
            (stats.live_slices, stats.free_chunks)
        };
        let mut shown = recording(0..12);
        shown.seal_into_arena();
        let (place, before) = (shown.written().as_ptr(), blocks());

        // The UI thread seals the new recording while it holds the one before; 11 values need as many steps as 12.
        for values in [100..112, 200..211] {
            let mut next = recording(values.clone());
            let scratch = next.seal_into_arena_taking_scratch(Some(&mut shown));
            assert_eq!((next.written().as_ptr(), blocks()), (place, before));
            assert_eq!(next.written(), recording(values).written());
            assert!(scratch.is_some() && shown.written().is_empty() && !shown.is_arena_backed());
            shown = next;
        }

        // The render thread empties the recording, then reads the new one.
        shown.recycle_with_scratch(None);
        assert_eq!((0, blocks()), (shown.length(), before));
        shown.reserve_exact_in_arena(48).fill(7);
        assert_eq!((shown.written().as_ptr(), blocks()), (place, before));
        assert_eq!(shown.written(), [7u8; 48]);

        // One of another length has a block of its own, and that of the one before is freed.
        let mut longer = recording(0..40);
        longer.seal_into_arena_taking_scratch(Some(&mut shown));
        assert_eq!((shown.written(), blocks().0), (&[7u8; 48][..], before.0 + 1));
        shown.recycle_with_scratch(None);
        shown.reserve_exact_in_arena(200).fill(9);
        assert_eq!((shown.written(), blocks().0), (&[9u8; 200][..], before.0 + 1));
        drop((longer, shown));
        assert_eq!(before.0 - 1, blocks().0);
    }

    /// A drawing that is made again may be of any other length, also one that has no block: the render thread reads it where the one before left its
    /// block.
    #[test]
    fn a_recording_of_any_length_is_read_after_one_of_any_other() {
        let lengths = [1, 16, 17, 96, 512, 513, MAX_SLICE_BYTES, MAX_SLICE_BYTES + 1, 5_000, 3 * MAX_SLICE_BYTES];
        let before = current_thread_arena_stats().live_slices;
        for (first, second) in lengths.iter().flat_map(|first| lengths.map(|second| (*first, second))) {
            let mut shown = RenderDataWriter::new();
            for (length, byte) in [(first, 1u8), (second, 2), (first, 3)] {
                shown.recycle_with_scratch(None);
                shown.reserve_exact_in_arena(length).fill(byte);
                assert_eq!(vec![byte; length], shown.written(), "{first} bytes, then {second}");
                let has_block = length <= MAX_SLICE_BYTES;
                assert_eq!((has_block, before + has_block as usize), (shown.is_arena_backed(), current_thread_arena_stats().live_slices));
            }
        }
        assert_eq!(before, current_thread_arena_stats().live_slices);
    }

    /// Room asked for after a finished recording follows its bytes, and room asked for after a rewind has nothing of what was written there.
    #[test]
    fn room_is_made_behind_what_was_written() {
        for finished in [false, true] {
            for (kept, room) in [(48, 40), (48, 5_000), (20, 8), (20, 100), (0, 30)] {
                let mut writer = RenderDataWriter::new();
                (0..48).for_each(|_| writer.write(7u8));
                if finished {
                    writer.seal_into_arena();
                }
                writer.rewind(kept);
                assert_eq!(vec![0u8; room], writer.reserve(room), "{room} bytes behind {kept}, finished: {finished}");
                assert_eq!((kept + room, &[7u8; 48][..kept]), (writer.length(), &writer.written()[..kept]));
            }
        }
    }

    /// A window whose drawings change makes recordings that live for a frame between recordings that stay. The room of those that went is that of the
    /// next ones: with pieces of memory that were freed as a whole, each one that stayed kept all of its piece, and the window grew with its frames.
    #[test]
    fn recordings_that_stay_do_not_keep_the_room_of_those_that_went() {
        const FRAMES: usize = 400;
        const DRAWINGS: usize = 200;
        let recording = |frame: usize, drawing: usize| {
            let mut writer = RenderDataWriter::new();
            (0..8 + drawing % 24).for_each(|value| writer.write((frame * DRAWINGS + drawing * 31 + value) as i32));
            writer.seal_into_arena();
            writer
        };
        let mut staying: Vec<(usize, RenderDataWriter)> = Vec::new();
        let mut shown: Vec<RenderDataWriter> = (0..DRAWINGS).map(|drawing| recording(0, drawing)).collect();
        let mut rooms = std::collections::HashSet::new();
        for frame in 1..=FRAMES {
            for (drawing, shown) in shown.iter_mut().enumerate() {
                *shown = recording(frame, drawing);
                rooms.insert(shown.written().as_ptr() as usize / 16);
            }
            staying.push((frame, recording(frame, frame % DRAWINGS)));
        }
        for (frame, writer) in &staying {
            assert_eq!(recording(*frame, frame % DRAWINGS).written(), writer.written());
        }
        // Each drawing has one recording at a time, and one more while it is made again; those that stay may take a room that was used before.
        assert!(rooms.len() <= 2 * DRAWINGS + FRAMES, "{} recordings in turn had {} rooms", FRAMES * DRAWINGS, rooms.len());
    }
}
