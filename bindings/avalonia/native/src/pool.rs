//! The memory of what the UI thread makes: a block it frees is given out again to the next that needs one of the size.
//!
//! An element is one block of about a kilobyte, which comes with its object of .NET and goes with it: the collector lets go of many at a
//! time. The allocator of the system finds a place for each of them under a lock. Here a block the UI thread frees waits in the list of its
//! size, as long as all that wait have no more than [`LIMIT`] bytes, so that what is made next is where something was a moment ago.
//!
//! Every block is one the allocator of the system gave for the rounded size, whoever asked for it. So any thread may free what another
//! made: the threads that are not the UI thread go to the system, and so does the UI thread with what is larger than [`LARGEST`].

use ferroui_capi::on_ui_thread;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

/// The sizes are multiples of this, which is also the alignment of all blocks.
const STEP: usize = 16;
const LARGEST: usize = 2048;
/// The bytes that wait at most: about as many as seven thousand elements take.
const LIMIT: usize = 8 << 20;

/// The blocks that wait, by their size.
struct Pool {
    /// The first of each size. A block that waits begins with the address of the next one.
    first: [Cell<*mut u8>; LARGEST / STEP],
    /// The bytes of all of them.
    waiting: Cell<usize>,
}

// SAFETY: `first` and `waiting` are reached on the UI thread only (`on_ui_thread`), and nothing is called meanwhile.
unsafe impl Sync for Pool {}

#[global_allocator]
static POOL: Pool = Pool::new();

/// Whether a block of a size waits, or none ever does. UI thread only.
#[inline]
pub(crate) fn has(size: usize) -> bool {
    let list = size.wrapping_sub(1) / STEP;
    list >= LARGEST / STEP || !on_ui_thread() || !POOL.first[list].get().is_null()
}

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

impl Pool {
    const fn new() -> Self {
        Self { first: [const { Cell::new(std::ptr::null_mut()) }; LARGEST / STEP], waiting: Cell::new(0) }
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

// SAFETY: a block is one of the system for the layout asked for, or for the larger one of its list, and is in a list or with somebody, never
// both. The lists call nothing that allocates.
unsafe impl GlobalAlloc for Pool {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's; the layout of a list is not empty.
        unsafe {
            let Some((list, rounded)) = list_of(layout) else { return System.alloc(layout) };
            let waits = if on_ui_thread() { self.take(list) } else { None };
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
            if !(on_ui_thread() && self.keep(list, block)) {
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::alloc::{alloc, alloc_zeroed, dealloc, realloc};

    fn layout(size: usize, align: usize) -> Layout {
        Layout::from_size_align(size, align).unwrap()
    }

    #[test]
    fn every_size_has_a_list_it_fits_into() {
        for size in 1..=LARGEST {
            let (list, rounded) = list_of(layout(size, 8)).unwrap();
            assert!(rounded.size() >= size && rounded.size() < size + STEP && rounded.size() == (list + 1) * STEP);
        }
        assert!(list_of(layout(LARGEST + 1, 8)).is_none() && list_of(layout(64, 64)).is_none());
    }

    #[test]
    fn blocks_that_wait_have_a_limit() {
        let pool = Pool::new();
        let mut blocks = vec![[0_u64; 256]; LIMIT / LARGEST + 1];
        let last = LARGEST / STEP - 1;
        let places: Vec<*mut u8> = blocks.iter_mut().map(|block| block.as_mut_ptr().cast()).collect();
        // SAFETY: the blocks are this vector's, and as large as the list says.
        assert!(places[1..].iter().all(|block| unsafe { pool.keep(last, *block) }) && !unsafe { pool.keep(last, places[0]) });
        assert!(pool.take(0).is_none());
        // The last one first.
        assert!(places[1..].iter().rev().all(|block| pool.take(last) == Some(*block)) && pool.take(last).is_none());
        assert_eq!(pool.waiting.get(), 0);
    }

    /// Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn memory_keeps_what_is_in_it() {
        assert_eq!(ferroui_capi::ferro_init(), ferroui_capi::FERRO_OK);
        assert!(on_ui_thread());
        let fill = |block: *mut u8, size: usize, with: u8| (0..size).for_each(|at| unsafe { block.add(at).write(with ^ at as u8) });
        let is_filled = |block: *mut u8, size: usize, with: u8| (0..size).all(|at| unsafe { block.add(at).read() } == with ^ at as u8);
        let mut alive: Vec<(usize, Layout, u8)> = Vec::new();
        let mut chance = 9_u64;
        let mut next = |end: usize| {
            chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (chance >> 33) as usize % end
        };
        for round in 0..20_000 {
            let (what, size) = (next(5), [1, 8, 40, 200, 1100, 2040, 2100, 9000][next(8)] + next(30));
            // SAFETY: each block is used with the layout it was given for, until it is freed.
            unsafe {
                if what < 2 || alive.is_empty() {
                    let layout = layout(size, [1, 8, 16, 64][next(4)]);
                    let block = if what == 0 { alloc_zeroed(layout) } else { alloc(layout) };
                    assert!(!block.is_null() && block as usize % layout.align() == 0);
                    assert!(what != 0 || (0..size).all(|at| block.add(at).read() == 0));
                    assert!(alive.iter().all(|(other, taken, _)| *other + taken.size() <= block as usize || block as usize + size <= *other));
                    fill(block, size, round as u8);
                    alive.push((block as usize, layout, round as u8));
                    continue;
                }
                let at = next(alive.len());
                let (block, before, with) = alive.swap_remove(at);
                let block = block as *mut u8;
                assert!(is_filled(block, before.size(), with));
                match what {
                    2 if alive.len() < 300 => {
                        let block = realloc(block, before, size);
                        assert!(is_filled(block, size.min(before.size()), with));
                        fill(block, size, with);
                        alive.push((block as usize, layout(size, before.align()), with));
                    }
                    // Another thread frees it, and what it makes itself is freed here.
                    3 => {
                        let block = block as usize;
                        let made = std::thread::spawn(move || {
                            dealloc(block as *mut u8, before);
                            alloc(layout(size, 8)) as usize
                        });
                        dealloc(made.join().unwrap() as *mut u8, layout(size, 8));
                    }
                    _ => dealloc(block, before),
                }
            }
        }
        for (block, layout, with) in alive {
            // SAFETY: as above.
            unsafe {
                assert!(is_filled(block as *mut u8, layout.size(), with));
                dealloc(block as *mut u8, layout);
            }
        }
    }
}
