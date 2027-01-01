//! A list whose only item is in the list itself, for an object that stays where it is.

use std::marker::{PhantomData, PhantomPinned};
use std::mem::{ManuallyDrop, MaybeUninit};
use std::ops::Deref;
use std::ptr::NonNull;

/// A list that has its only item in its own place, and asks for a block of memory with the second one.
///
/// It is read far more often than it is made, so no reader asks which of the two it is: the list has the address of its items. That of an only item is within
/// the list, which therefore stays where it is from the first one on ([`insert`](Self::insert)).
pub(super) struct Placed<T> {
    items: NonNull<T>,
    count: u32,
    /// So many items have room where they are: none at first, 1 in the list itself, more in a block that the list owns.
    room: u32,
    own: MaybeUninit<T>,
    /// It owns items; and `items` may point into the list, so a list that is borrowed alone is not one that is reached in no other way.
    owns: PhantomData<(T, PhantomPinned)>,
}

impl<T> Default for Placed<T> {
    #[inline]
    fn default() -> Self {
        const { assert!(size_of::<T>() > 0) };
        Self { items: NonNull::dangling(), count: 0, room: 0, own: MaybeUninit::uninit(), owns: PhantomData }
    }
}

impl<T> Deref for Placed<T> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        // SAFETY: so many items are there, in a block of the list or in the list itself, which did not move since they came.
        unsafe { std::slice::from_raw_parts(self.items.as_ptr(), self.count as usize) }
    }
}

impl<T> Placed<T> {
    /// # Safety
    /// The list is where it stays: it is not moved again, and dropped there.
    #[inline]
    pub unsafe fn insert(&mut self, at: usize, item: T) {
        let count = self.count as usize;
        assert!(at <= count, "no place at {at} of {count}");
        if self.count == self.room {
            if self.room == 0 {
                // SAFETY: a place in the list has an address.
                self.items = unsafe { NonNull::new_unchecked(std::ptr::addr_of_mut!(self.own).cast()) };
                self.room = 1;
            } else {
                self.take_room(count * 2);
            }
        }
        // SAFETY: there is room for one more behind the last, and the place is one of them.
        unsafe {
            let place = self.items.as_ptr().add(at);
            if at < count {
                std::ptr::copy(place, place.add(1), count - at);
            }
            place.write(item);
        }
        self.count += 1;
    }

    /// Makes room for `count` items at once.
    pub fn reserve(&mut self, count: usize) {
        if count > 1 && count > self.room as usize {
            self.take_room(count);
        }
    }

    pub fn remove(&mut self, at: usize) -> T {
        let count = self.count as usize;
        assert!(at < count, "no item at {at} of {count}");
        self.count -= 1;
        // SAFETY: the item is there, and is the one that called for no longer; those behind it move up.
        unsafe {
            let place = self.items.as_ptr().add(at);
            let item = place.read();
            if at + 1 < count {
                std::ptr::copy(place.add(1), place, count - at - 1);
            }
            item
        }
    }

    /// Goes to a block with room for `room` items, more than there are.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn take_room(&mut self, room: usize) {
        let mut block = ManuallyDrop::new(Vec::<T>::with_capacity(room));
        // SAFETY: the block has room for more items than there are, and is another one than they are in, which nobody reads them from any more.
        unsafe {
            std::ptr::copy_nonoverlapping(self.items.as_ptr(), block.as_mut_ptr(), self.count as usize);
            self.release_block();
            self.items = NonNull::new_unchecked(block.as_mut_ptr());
        }
        self.room = block.capacity() as u32;
    }

    /// # Safety
    /// Nobody reads the items where they are any more.
    unsafe fn release_block(&mut self) {
        if self.room > 1 {
            // SAFETY: that of a vector with this capacity (`take_room`), without what was in it.
            drop(unsafe { Vec::from_raw_parts(self.items.as_ptr(), 0, self.room as usize) });
        }
    }
}

impl<T> Drop for Placed<T> {
    fn drop(&mut self) {
        // SAFETY: as in `deref`; nobody asks for the items after this.
        unsafe {
            std::ptr::slice_from_raw_parts_mut(self.items.as_ptr(), self.count as usize).drop_in_place();
            self.release_block();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Placed;
    use std::rc::Rc;

    fn is_in_itself<T>(list: &Placed<T>) -> bool {
        std::ptr::from_ref(list).cast::<u8>().wrapping_add(std::mem::offset_of!(Placed<T>, own)) == list.as_ptr().cast()
    }

    #[test]
    fn it_has_the_items_of_a_vector_and_the_only_one_in_itself() {
        let item = Rc::new(());
        for room in 0..5 {
            for count in 0..12_usize {
                let (mut placed, mut list) = (Box::new(Placed::<(usize, Rc<()>)>::default()), Vec::new());
                placed.reserve(room);
                for number in 0..count {
                    // At each place in turn, the last one often.
                    let at = if number % 3 == 0 { number / 2 } else { number };
                    // SAFETY: the list is in a box of its own until its end.
                    unsafe { placed.insert(at, (number, item.clone())) };
                    list.insert(at, (number, item.clone()));
                    assert_eq!(**placed, *list);
                    assert_eq!(is_in_itself(&placed), number == 0 && room < 2, "{number} with room for {room}");
                }
                assert_eq!(Rc::strong_count(&item), 1 + 2 * count);
                for number in 0..count / 2 {
                    let at = number % list.len();
                    assert_eq!(placed.remove(at), list.remove(at));
                    assert_eq!(**placed, *list);
                }
                // What is left goes with the list.
                drop(placed);
                assert_eq!(Rc::strong_count(&item), 1 + list.len());
            }
        }
    }

    #[test]
    fn an_only_item_that_comes_again_needs_no_block() {
        let mut placed = Box::new(Placed::<Box<usize>>::default());
        for number in 0..3 {
            // SAFETY: as above.
            unsafe { placed.insert(0, Box::new(number)) };
            assert!(is_in_itself(&placed));
            assert_eq!(*placed.remove(0), number);
            assert!(placed.is_empty());
        }
    }

    #[test]
    #[should_panic(expected = "no item at 1 of 1")]
    fn an_item_that_is_not_there_is_not_taken() {
        let mut placed = Box::new(Placed::<Box<usize>>::default());
        // SAFETY: as above.
        unsafe { placed.insert(0, Box::new(7)) };
        placed.remove(1);
    }
}
