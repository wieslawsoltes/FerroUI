//! Sorting with one body for all types.
//!
//! `slice::sort_by` is compiled again for every type and every comparison, about 6 KB each time.
//! That pays where a sort runs in every frame or over thousands of items. A sort of a few items,
//! or one that runs when a document is loaded or a control is created, costs less as a call:
//! [`SharedSort`] sorts the places of the items in one body, with the comparison behind a
//! pointer, and then moves the items as bytes. Each use adds the comparison only
//! (docs/binary-size.md, section 4.40).

use std::cmp::Ordering;

use smallvec::SmallVec;

/// Sorts a slice in the order of `slice::sort_by` without a copy of the sort for the type.
pub trait SharedSort<T> {
    /// `slice::sort_by`: stable, and in any order that is no order at all without a loss of items.
    /// If `compare` panics, the slice is as it was.
    fn sort_shared_by(&mut self, compare: impl FnMut(&T, &T) -> Ordering);

    /// `slice::sort_by_key`, in the same way.
    fn sort_shared_by_key<K: Ord>(&mut self, key: impl FnMut(&T) -> K);
}

impl<T> SharedSort<T> for [T] {
    #[inline]
    fn sort_shared_by(&mut self, mut compare: impl FnMut(&T, &T) -> Ordering) {
        let items: *mut T = self.as_mut_ptr();
        // SAFETY: the places are below the length of the slice, and nothing writes to the slice
        // while places are compared.
        let mut places = |a: u32, b: u32| unsafe { compare(&*items.add(a as usize), &*items.add(b as usize)) };
        // SAFETY: `items` points to `len` items of the size given.
        unsafe { sort_places(items.cast(), size_of::<T>(), self.len(), &mut places) }
    }

    #[inline]
    fn sort_shared_by_key<K: Ord>(&mut self, mut key: impl FnMut(&T) -> K) {
        self.sort_shared_by(|a, b| key(a).cmp(&key(b)));
    }
}

/// Sorts `count` items of `size` bytes by their places.
///
/// # Safety
/// `items` points to `count` items of `size` bytes that nothing else reads or writes, except
/// `compare`, which only reads items at the places it is given.
#[inline(never)]
unsafe fn sort_places(items: *mut u8, size: usize, count: usize, compare: &mut dyn FnMut(u32, u32) -> Ordering) {
    if count < 2 {
        return;
    }
    let count = u32::try_from(count).expect("a list of more than 2^32 items is sorted with `sort_by`");
    // Most lists that are sorted are in their order.
    if (1..count).all(|place| compare(place - 1, place) != Ordering::Greater) {
        return;
    }
    let mut order: SmallVec<[u32; 32]> = (0..count).collect();
    order.sort_by(|a, b| compare(*a, *b));
    // `order[place]` is where the item of `place` is now. Each cycle of the permutation is walked
    // once, and a place that is done names itself.
    for start in 0..order.len() {
        let mut place = start;
        loop {
            let from = std::mem::replace(&mut order[place], place as u32) as usize;
            if from == start {
                break;
            }
            // SAFETY: both places are below `count`, and `from` is not `place`: a place that names
            // itself is the start of its cycle or is done.
            unsafe { std::ptr::swap_nonoverlapping(items.add(place * size), items.add(from * size), size) };
            place = from;
        }
    }
}
