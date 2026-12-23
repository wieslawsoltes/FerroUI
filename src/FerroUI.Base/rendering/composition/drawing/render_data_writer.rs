use super::recording_block::RecordingBlock;
use super::render_op_arena;
use super::{IRenderDataPayload, RenderDataOpcode};
use crate::rendering::composition::transport::BatchValue;
use std::marker::PhantomData;

#[derive(Debug, Default)]
enum WriterStorage {
    #[default]
    Empty,
    Heap(Vec<u8>),
    /// A finished recording, in a block of its length.
    Block(RecordingBlock),
}

const _: () = assert!(std::mem::size_of::<WriterStorage>() <= 32);

/// Appends the operations of a render data stream to a byte buffer.
///
/// While recording, bytes are appended to a recycled scratch buffer; once finalized
/// ([`seal_into_arena`](Self::seal_into_arena) or [`reserve_exact_in_arena`](Self::reserve_exact_in_arena)),
/// streams up to [`render_op_arena::MAX_SLICE_BYTES`] are kept in a block of their length, which
/// a thread takes from the blocks it freed before (`recording_block`).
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
            WriterStorage::Block(block) => &block.bytes()[..self.length],
        }
    }

    /// Returns whether this writer's recorded bytes are those of a finished recording, in a block of their length.
    #[inline]
    pub fn is_arena_backed(&self) -> bool {
        matches!(self.storage, WriterStorage::Block(_))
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
            WriterStorage::Block(block) => {
                let mut buf = render_op_arena::take_scratch_buffer();
                buf.extend_from_slice(&block.bytes()[..self.length]);
                self.storage = WriterStorage::Heap(buf);
            }
        }
        match &mut self.storage {
            WriterStorage::Heap(buffer) => buffer,
            _ => unreachable!(),
        }
    }

    /// Makes room for `size` more bytes and returns them. The length grows after the buffer has: a
    /// block that is left for the next recording, or that holds a finished one, has no more bytes than
    /// were written into it.
    fn advance(&mut self, size: usize) -> &mut [u8] {
        let start = self.length;
        let buffer = self.ensure_mutable_heap();
        buffer.resize(start + size, 0);
        self.length = start + size;
        &mut self.ensure_mutable_heap()[start..]
    }

    /// Appends `count` bytes for the caller to fill.
    pub fn reserve(&mut self, count: usize) -> &mut [u8] {
        self.advance(count)
    }

    /// Reserves `count` bytes for a single-shot deserialization directly in a block when the writer
    /// is empty and `count <= MAX_SLICE_BYTES`, avoiding any scratch `Vec` allocation: in the block
    /// [`Self::recycle_with_scratch`] left it where that is as long. The caller writes all of them:
    /// they hold anything before.
    pub(crate) fn reserve_exact_in_arena(&mut self, count: usize) -> &mut [u8] {
        if self.length != 0 || count == 0 || count > render_op_arena::MAX_SLICE_BYTES {
            return self.reserve(count);
        }
        let block = self.take_block_for(count).unwrap_or_else(|| {
            self.release_storage();
            RecordingBlock::new(count)
        });
        self.storage = WriterStorage::Block(block);
        self.length = count;
        match &mut self.storage {
            WriterStorage::Block(block) => &mut block.bytes_mut()[..count],
            _ => unreachable!(),
        }
    }

    /// Takes the block of the recording for another one of `length` bytes, if that needs as long a
    /// block: the writer is empty then.
    fn take_block_for(&mut self, length: usize) -> Option<RecordingBlock> {
        match std::mem::take(&mut self.storage) {
            WriterStorage::Block(block) if block.is_for(length) => {
                self.length = 0;
                Some(block)
            }
            other => {
                self.storage = other;
                None
            }
        }
    }

    /// Copies a finalized heap-backed recording into a block of its length and returns the freed
    /// scratch `Vec<u8>` directly to the caller (avoiding TLS scratch bouncing in hot update paths).
    /// The block is that of `replaced`, the recording this one takes the place of, where it is as
    /// long: a drawing that is made again (another colour, another number) is written where it was.
    pub(crate) fn seal_into_arena_taking_scratch(&mut self, replaced: Option<&mut RenderDataWriter>) -> Option<Vec<u8>> {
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
        let mut block = replaced
            .and_then(|replaced| replaced.take_block_for(self.length))
            .unwrap_or_else(|| RecordingBlock::new(self.length));
        block.bytes_mut()[..self.length].copy_from_slice(&existing[..self.length]);
        self.storage = WriterStorage::Block(block);
        Some(existing)
    }

    /// Copies a finalized heap-backed recording into a block of its length and returns the scratch
    /// `Vec<u8>` to the pool.
    pub(crate) fn seal_into_arena(&mut self) {
        if let Some(scratch) = self.seal_into_arena_taking_scratch(None) {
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
            WriterStorage::Empty | WriterStorage::Block(_) => {}
            WriterStorage::Heap(buf) => render_op_arena::return_scratch_buffer(buf),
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
    /// a TLS scratch pool round-trip on the next recording. Without one a block stays, for a
    /// recording as long that is read next ([`Self::reserve_exact_in_arena`]).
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
            WriterStorage::Block(_) => {
                if let Some(mut buf) = scratch {
                    self.release_storage();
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
