use super::render_op_arena;
use super::{IRenderDataPayload, RenderDataOpcode};
use crate::rendering::composition::transport::BatchValue;
use std::marker::PhantomData;
use std::ptr::NonNull;

#[derive(Debug, Default)]
enum WriterStorage {
    #[default]
    Empty,
    Heap(Vec<u8>),
    /// Direct pointer into a fixed-address `SharedSlab` pinned by a live refcount on `chunk_idx`.
    /// Eliminates atomic `SHARED_SLAB_TABLE` lookups on every `written()` read.
    Arena {
        chunk_idx: u32,
        ptr: NonNull<u8>,
    },
}

const _: () = assert!(std::mem::size_of::<WriterStorage>() <= 32);

/// Appends the operations of a render data stream to a byte buffer.
///
/// While recording, bytes are appended to a recycled scratch buffer; once finalized
/// ([`seal_into_arena`](Self::seal_into_arena) or [`reserve_exact_in_arena`](Self::reserve_exact_in_arena)),
/// streams up to [`render_op_arena::MAX_SLICE_BYTES`] are packed into a compact
/// [`RenderSlice`](super::RenderSlice) inside [`RenderOpArena`](super::RenderOpArena), eliminating
/// per-visual heap allocations (Modernization Track 4).
#[derive(Debug, Default)]
pub struct RenderDataWriter {
    storage: WriterStorage,
    length: usize,
    _not_send: PhantomData<*const ()>,
}

impl RenderDataWriter {
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of bytes written.
    #[inline]
    pub fn length(&self) -> usize {
        self.length
    }

    /// The bytes written.
    #[inline]
    pub fn written(&self) -> &[u8] {
        if self.length == 0 {
            return &[];
        }
        match &self.storage {
            WriterStorage::Empty => &[],
            WriterStorage::Heap(buffer) => &buffer[..self.length],
            WriterStorage::Arena { ptr, .. } => {
                // SAFETY: `self` owns a live refcount on the fixed-address slab for `&self`, and
                // `self.length` does not exceed the allocated slice length.
                unsafe { std::slice::from_raw_parts(ptr.as_ptr(), self.length) }
            }
        }
    }

    /// Returns whether this writer's recorded bytes currently reside in the slab-pooled `RenderOpArena`.
    #[inline]
    pub fn is_arena_backed(&self) -> bool {
        matches!(self.storage, WriterStorage::Arena { .. })
    }

    /// Ensures mutable heap backing (reusing a thread-local scratch buffer when empty) and
    /// truncates to `self.length` so bytes past a rewind are overwritten.
    #[inline]
    fn ensure_mutable_heap(&mut self) -> &mut Vec<u8> {
        match &mut self.storage {
            WriterStorage::Heap(buffer) => {
                buffer.truncate(self.length);
            }
            WriterStorage::Empty => {
                let mut buf = render_op_arena::take_scratch_buffer();
                buf.clear();
                self.storage = WriterStorage::Heap(buf);
            }
            WriterStorage::Arena { chunk_idx, ptr } => {
                let (chunk_idx, ptr) = (*chunk_idx, *ptr);
                let mut buf = render_op_arena::take_scratch_buffer();
                buf.clear();
                if self.length > 0 {
                    // SAFETY: `self` owns a refcount on `chunk_idx` until `release_chunk` below.
                    let existing = unsafe { std::slice::from_raw_parts(ptr.as_ptr(), self.length) };
                    buf.extend_from_slice(existing);
                }
                render_op_arena::release_chunk(chunk_idx);
                self.storage = WriterStorage::Heap(buf);
            }
        }
        match &mut self.storage {
            WriterStorage::Heap(buffer) => buffer,
            _ => unreachable!(),
        }
    }

    /// Makes room for `size` more bytes and returns them.
    fn advance(&mut self, size: usize) -> &mut [u8] {
        let start = self.length;
        self.length = start + size;
        let buffer = self.ensure_mutable_heap();
        buffer.resize(start + size, 0);
        &mut buffer[start..]
    }

    /// Appends `count` bytes for the caller to fill.
    pub fn reserve(&mut self, count: usize) -> &mut [u8] {
        self.advance(count)
    }

    /// Reserves `count` bytes for a single-shot deserialization directly in [`RenderOpArena`] when
    /// the writer is empty and `count <= MAX_SLICE_BYTES`, avoiding any scratch `Vec` allocation.
    pub(crate) fn reserve_exact_in_arena(&mut self, count: usize) -> &mut [u8] {
        if self.length == 0 && count > 0 && count <= render_op_arena::MAX_SLICE_BYTES {
            self.release_storage();
            if let Some((slice, ptr)) = render_op_arena::alloc_zeroed(count) {
                self.storage = WriterStorage::Arena { chunk_idx: slice.chunk_idx, ptr };
                self.length = count;
                // SAFETY: `ptr` owns `count` disjoint initialized bytes in the slab for `&mut self`.
                return unsafe { std::slice::from_raw_parts_mut(ptr.as_ptr(), count) };
            }
        }
        self.reserve(count)
    }

    /// Packs a finalized heap-backed recording into [`RenderOpArena`] and returns the freed
    /// scratch `Vec<u8>` directly to the caller (avoiding TLS scratch bouncing in hot update paths).
    pub(crate) fn seal_into_arena_taking_scratch(&mut self) -> Option<Vec<u8>> {
        if self.length == 0 {
            self.release_storage();
            return None;
        }
        if self.length > render_op_arena::MAX_SLICE_BYTES {
            return None;
        }
        let existing = match std::mem::take(&mut self.storage) {
            WriterStorage::Heap(buf) => buf,
            other => {
                self.storage = other;
                return None;
            }
        };
        if let Some((slice, ptr)) = render_op_arena::alloc_copy_with_ptr(&existing[..self.length]) {
            self.storage = WriterStorage::Arena { chunk_idx: slice.chunk_idx, ptr };
            Some(existing)
        } else {
            self.storage = WriterStorage::Heap(existing);
            None
        }
    }

    /// Packs a finalized heap-backed recording into the thread-local [`RenderOpArena`] and returns
    /// the scratch `Vec<u8>` to the pool.
    pub(crate) fn seal_into_arena(&mut self) {
        if let Some(scratch) = self.seal_into_arena_taking_scratch() {
            render_op_arena::return_scratch_buffer(scratch);
        }
    }

    /// Drops everything written after `length` bytes.
    pub fn rewind(&mut self, length: usize) {
        self.length = length.min(self.length);
    }

    /// Appends a value.
    pub fn write<T: BatchValue>(&mut self, value: T) {
        let buffer = self.ensure_mutable_heap();
        value.write_to(buffer);
        self.length = buffer.len();
    }

    /// Appends an opcode.
    pub fn write_opcode(&mut self, opcode: RenderDataOpcode) {
        self.write(opcode);
    }

    /// Appends the opcode of a payload, then the payload.
    pub fn write_payload<T: IRenderDataPayload>(&mut self, payload: T) {
        self.write(T::OPCODE);
        self.write(payload);
    }

    fn release_storage(&mut self) {
        match std::mem::take(&mut self.storage) {
            WriterStorage::Empty => {}
            WriterStorage::Heap(buf) => render_op_arena::return_scratch_buffer(buf),
            WriterStorage::Arena { chunk_idx, .. } => render_op_arena::release_chunk(chunk_idx),
        }
    }

    /// Releases the buffer.
    pub fn dispose(&mut self) {
        self.release_storage();
        self.length = 0;
    }

    /// The capacity up to which [`Self::recycle`] keeps a heap scratch buffer.
    const KEPT_CAPACITY: usize = 512;

    /// Empties the writer for another recording and adopts `scratch` directly if bounded, avoiding
    /// a TLS scratch pool round-trip on the next recording.
    pub(crate) fn recycle_with_scratch(&mut self, scratch: Option<Vec<u8>>) {
        match &mut self.storage {
            WriterStorage::Empty => {
                if let Some(mut buf) = scratch {
                    if buf.capacity() <= Self::KEPT_CAPACITY {
                        buf.clear();
                        self.storage = WriterStorage::Heap(buf);
                    } else {
                        render_op_arena::return_scratch_buffer(buf);
                    }
                }
            }
            WriterStorage::Heap(buffer) => {
                if let Some(buf) = scratch {
                    render_op_arena::return_scratch_buffer(buf);
                }
                if buffer.capacity() > Self::KEPT_CAPACITY {
                    self.release_storage();
                } else {
                    buffer.clear();
                }
            }
            WriterStorage::Arena { .. } => {
                self.release_storage();
                if let Some(mut buf) = scratch {
                    if buf.capacity() <= Self::KEPT_CAPACITY {
                        buf.clear();
                        self.storage = WriterStorage::Heap(buf);
                    } else {
                        render_op_arena::return_scratch_buffer(buf);
                    }
                }
            }
        }
        self.length = 0;
    }
}

impl Drop for RenderDataWriter {
    fn drop(&mut self) {
        self.release_storage();
    }
}
