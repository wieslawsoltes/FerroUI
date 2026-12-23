//! The memory of a finished recording.
//!
//! A drawing is recorded into a buffer that is used for one recording after another; what is kept of it is a block of its length. Each block is freed
//! on its own: of the recordings made one after another some live for a frame and some for the life of the window, so blocks that shared a piece of
//! memory which is freed as a whole would keep all of it for the one that stays, and a window whose drawings change would grow with every frame
//! (docs/performance-review.md, "Memory that grew with the frames").
//!
//! A recording that takes the place of one as long is written into its block. For the others a thread keeps the blocks it freed last, up to
//! [`KEPT_BYTES`], so the drawings of a frame take those of the frame before and nothing is asked of the allocator.

use super::render_op_arena::{RenderOpArenaStats, MAX_SLICE_BYTES};
use crate::utilities::RESTING_BUFFER_BYTES;
use std::alloc::{alloc_zeroed, dealloc, handle_alloc_error, Layout};
use std::cell::UnsafeCell;
use std::ptr::{self, NonNull};

/// Blocks are of a multiple of this size, as those of the allocator are.
const STEP: usize = 16;

/// The multiples a thread keeps freed blocks of: longer ones go back to the allocator.
const KEPT_SIZES: usize = 32;

/// How much a thread keeps in freed blocks: what a buffer at rest may have, so there is nothing to give back after a burst.
const KEPT_BYTES: usize = RESTING_BUFFER_BYTES;

const _: () = assert!(STEP.is_power_of_two() && MAX_SLICE_BYTES % STEP == 0 && STEP >= size_of::<*mut u8>());

/// The bytes of a recording. All of them are initialized.
#[derive(Debug)]
pub(super) struct RecordingBlock {
    start: NonNull<u8>,
    /// How many times [`STEP`] it has.
    steps: u32,
}

impl RecordingBlock {
    /// A block of at least `length` bytes, 1 to [`MAX_SLICE_BYTES`] of them, which hold anything.
    pub(super) fn new(length: usize) -> Self {
        assert!((1..=MAX_SLICE_BYTES).contains(&length), "a block for a recording of {length} bytes");
        let steps = length.div_ceil(STEP) as u32;
        let kept = BLOCKS.try_with(|blocks| {
            // SAFETY: nothing in `take` comes back here, so this is the only reference.
            let blocks = unsafe { &mut *blocks.get() };
            blocks.live += 1;
            blocks.live_steps += steps as isize;
            blocks.take(steps)
        });
        let start = kept.ok().flatten().unwrap_or_else(|| {
            let layout = layout(steps);
            // SAFETY: the size is not 0.
            NonNull::new(unsafe { alloc_zeroed(layout) }).unwrap_or_else(|| handle_alloc_error(layout))
        });
        Self { start, steps }
    }

    /// Whether [`new`](Self::new) gives a block of this size for `length` bytes, so that another recording can be written into this one.
    #[inline]
    pub(super) fn is_for(&self, length: usize) -> bool {
        length.div_ceil(STEP) == self.steps as usize
    }

    /// The bytes of the recording, and those up to the next [`STEP`].
    #[inline]
    pub(super) fn bytes(&self) -> &[u8] {
        // SAFETY: the block owns these bytes, and all of them were initialized when it was allocated.
        unsafe { std::slice::from_raw_parts(self.start.as_ptr(), self.steps as usize * STEP) }
    }

    #[inline]
    pub(super) fn bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: as for `bytes`, and `self` is the only reference.
        unsafe { std::slice::from_raw_parts_mut(self.start.as_ptr(), self.steps as usize * STEP) }
    }
}

/// A recording of the render thread is dropped by whichever thread closes its compositor: the allocator takes a block back on any thread, and one
/// that is kept is kept by the thread that dropped it.
impl Drop for RecordingBlock {
    fn drop(&mut self) {
        let kept = BLOCKS.try_with(|blocks| {
            // SAFETY: nothing in `keep` comes back here, so this is the only reference.
            let blocks = unsafe { &mut *blocks.get() };
            blocks.live -= 1;
            blocks.live_steps -= self.steps as isize;
            blocks.keep(self.start, self.steps)
        });
        if !kept.unwrap_or(false) {
            // SAFETY: it was allocated with this layout, and nothing refers to it any more.
            unsafe { dealloc(self.start.as_ptr(), layout(self.steps)) };
        }
    }
}

/// The layout of a block of 1 to `MAX_SLICE_BYTES / STEP` steps.
fn layout(steps: u32) -> Layout {
    // SAFETY: the alignment is a power of two, and the size at most `MAX_SLICE_BYTES`.
    unsafe { Layout::from_size_align_unchecked(steps as usize * STEP, STEP) }
}

/// The blocks of a thread.
struct Blocks {
    /// The ones it freed last: for each size a list through their first bytes.
    freed: [*mut u8; KEPT_SIZES],
    freed_count: usize,
    freed_bytes: usize,
    /// The ones it made less those it dropped, and their steps. Below zero where it drops those of another thread.
    live: isize,
    live_steps: isize,
}

crate::ferro_thread_local! {
    static BLOCKS: UnsafeCell<Blocks> = const {
        UnsafeCell::new(Blocks { freed: [ptr::null_mut(); KEPT_SIZES], freed_count: 0, freed_bytes: 0, live: 0, live_steps: 0 })
    };
}

impl Blocks {
    #[inline]
    fn take(&mut self, steps: u32) -> Option<NonNull<u8>> {
        let first = self.freed.get_mut(steps as usize - 1)?;
        let block = NonNull::new(*first)?;
        // SAFETY: a block in a list belongs to it, begins with the next one, and is aligned for a pointer.
        *first = unsafe { block.cast::<*mut u8>().read() };
        // SAFETY: as above. The bytes of the pointer are bytes again for the one who takes the block.
        unsafe { block.cast::<[u8; size_of::<*mut u8>()]>().write([0; size_of::<*mut u8>()]) };
        self.freed_count -= 1;
        self.freed_bytes -= steps as usize * STEP;
        Some(block)
    }

    /// Whether the block is kept: the caller frees it otherwise.
    #[inline]
    fn keep(&mut self, block: NonNull<u8>, steps: u32) -> bool {
        let bytes = self.freed_bytes + steps as usize * STEP;
        let Some(first) = self.freed.get_mut(steps as usize - 1).filter(|_| bytes <= KEPT_BYTES) else { return false };
        // SAFETY: the caller gives the block away, which is aligned for a pointer and has room for one.
        unsafe { block.cast::<*mut u8>().write(*first) };
        *first = block.as_ptr();
        self.freed_count += 1;
        self.freed_bytes = bytes;
        true
    }

    /// Gives the freed blocks back to the allocator, and says whether there were any.
    fn release_freed(&mut self) -> bool {
        let had_any = self.freed_count != 0;
        for steps in 1..=KEPT_SIZES as u32 {
            while let Some(block) = self.take(steps) {
                // SAFETY: a block of this list was allocated with this layout, and nothing refers to it any more.
                unsafe { dealloc(block.as_ptr(), layout(steps)) };
            }
        }
        had_any
    }
}

impl Drop for Blocks {
    fn drop(&mut self) {
        self.release_freed();
    }
}

/// Gives the freed blocks of the thread back to the allocator, and says whether there were any.
pub(super) fn release_freed() -> bool {
    // SAFETY: nothing in the call comes back here, so this is the only reference.
    BLOCKS.try_with(|blocks| unsafe { (*blocks.get()).release_freed() }).unwrap_or(false)
}

/// The blocks of the thread.
pub(super) fn stats() -> RenderOpArenaStats {
    let stats = BLOCKS.try_with(|blocks| {
        // SAFETY: the only reference, for the length of the call.
        let blocks = unsafe { &*blocks.get() };
        let live_slices = blocks.live.max(0) as usize;
        RenderOpArenaStats {
            allocated_chunks: live_slices + blocks.freed_count,
            free_chunks: blocks.freed_count,
            live_slices,
            live_bytes: blocks.live_steps.max(0) as usize * STEP,
        }
    });
    stats.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_of(bytes: &[u8]) -> RecordingBlock {
        let mut block = RecordingBlock::new(bytes.len());
        block.bytes_mut()[..bytes.len()].copy_from_slice(bytes);
        block
    }

    fn freed_bytes() -> usize {
        // SAFETY: the only reference, for the length of the call.
        BLOCKS.with(|blocks| unsafe { (*blocks.get()).freed_bytes })
    }

    #[test]
    fn a_block_has_the_bytes_it_was_made_of_until_it_is_dropped() {
        release_freed();
        let before = stats();
        let bytes = |index: usize| (0..1 + index * 7 % 700).map(|byte| (byte * 31 + index) as u8).collect::<Vec<u8>>();
        let mut blocks: Vec<Option<(Vec<u8>, RecordingBlock)>> = Vec::new();
        for index in 0..4_000 {
            let bytes = bytes(index);
            let block = block_of(&bytes);
            if index % 3 == 0 && index > 64 {
                blocks[index - 64] = None;
            }
            blocks.push(Some((bytes, block)));
        }
        let live: Vec<_> = blocks.into_iter().flatten().collect();
        for (bytes, block) in &live {
            assert_eq!(*bytes, block.bytes()[..bytes.len()]);
        }
        let stats = stats();
        let live_bytes: usize = live.iter().map(|(_, block)| block.bytes().len()).sum();
        assert_eq!((live.len() + before.live_slices, live_bytes + before.live_bytes), (stats.live_slices, stats.live_bytes));
        drop(live);
        assert!((1..=KEPT_BYTES).contains(&freed_bytes()));
        assert_eq!(MAX_SLICE_BYTES, RecordingBlock::new(MAX_SLICE_BYTES).bytes().len());
        assert!(release_freed() && !release_freed());
        assert_eq!((0, before), (freed_bytes(), super::stats()));
    }

    /// Recordings that are made in turn and live for different times: the thread keeps no more of those that went than its limit, and one that is
    /// made again takes the block of the one before.
    #[test]
    fn what_a_thread_keeps_of_freed_blocks_has_an_end() {
        let before = stats().live_slices;
        let mut long: Vec<RecordingBlock> = Vec::new();
        for frame in 0..400 {
            let made: Vec<_> = (0..1_000).map(|index| RecordingBlock::new(40 + index % 90)).collect();
            long.extend(made.into_iter().step_by(1_000 / (1 + frame % 3)));
            assert!(freed_bytes() <= KEPT_BYTES);
        }
        let addresses: std::collections::HashSet<_> = long.iter().map(|block| block.start).collect();
        assert_eq!(addresses.len(), long.len());
        assert_eq!(before + long.len(), stats().live_slices);
        drop(long);
        assert!(freed_bytes() <= KEPT_BYTES);
        let start = RecordingBlock::new(100).start;
        assert_eq!(start, RecordingBlock::new(97).start);
    }

    /// The server objects of a compositor are dropped by the thread that closes it.
    #[test]
    fn a_block_may_be_dropped_by_another_thread() {
        struct Moved(Vec<RecordingBlock>);
        // SAFETY: the blocks are used by one thread at a time.
        unsafe impl Send for Moved {}
        let moved = Moved((0..500).map(|index| block_of(&[index as u8; 60])).collect());
        std::thread::spawn(move || {
            let Moved(blocks) = { moved };
            for (index, block) in blocks.iter().enumerate() {
                assert_eq!([index as u8; 60], block.bytes()[..60]);
            }
            drop(blocks);
            let stats = stats();
            assert_eq!((0, 0), (stats.live_slices, stats.live_bytes));
            assert!(stats.free_chunks > 0 && freed_bytes() <= KEPT_BYTES);
        })
        .join()
        .expect("the other thread");
    }
}
