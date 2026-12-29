use std::cell::{Cell, OnceCell};
use std::fmt;
use std::mem::ManuallyDrop;
use std::ops::{Deref, DerefMut};
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// A handle to something counted: a clone of it raises a count of what it points to.
///
/// The list below is the whole of it. A type a program names is never in it, so what
/// [`OptionCell::get`] does for a clone that reads its own cell holds for every such type.
///
/// # Safety
/// The clone runs no code but that, so it reaches no [`OptionCell`].
pub unsafe trait CountedHandle: Clone {}

// SAFETY: the clone of each is the one of the standard library, which raises a count.
unsafe impl<T: ?Sized> CountedHandle for Rc<T> {}
// SAFETY: as above.
unsafe impl<T: ?Sized> CountedHandle for Weak<T> {}
// SAFETY: as above.
unsafe impl<T: ?Sized> CountedHandle for Arc<T> {}

/// A weak handle stored in an [`OptionCell`] that can be upgraded in place
/// without taking the handle out of the cell.
///
/// Implemented for [`std::rc::Weak`], [`std::sync::Weak`], and (in `ferroui-base`)
/// `WeakRef<T>`.
pub trait WeakOptionCellValue {
    /// The strong handle returned when the referent is alive.
    type Strong;

    /// Upgrades the weak reference without mutating the enclosing [`OptionCell`].
    fn upgrade_in_place(&self) -> Option<Self::Strong>;
}

impl<T: ?Sized> WeakOptionCellValue for std::rc::Weak<T> {
    type Strong = std::rc::Rc<T>;

    #[inline]
    fn upgrade_in_place(&self) -> Option<std::rc::Rc<T>> {
        std::rc::Weak::upgrade(self)
    }
}

impl<T: ?Sized> WeakOptionCellValue for std::sync::Weak<T> {
    type Strong = std::sync::Arc<T>;

    #[inline]
    fn upgrade_in_place(&self) -> Option<std::sync::Arc<T>> {
        std::sync::Weak::upgrade(self)
    }
}

/// A field that holds an optional handle (an `Rc`, an `Arc`, or a value made
/// of them) and is read by cloning it.
///
/// It is what `RefCell<Option<T>>` is used for when every read clones the value
/// and every write replaces it, without the borrow flag: the cell is as large
/// as `Option<T>`, eight bytes less than the `RefCell`, which is what an object
/// with several such fields (a composition visual has eight) is smaller by for
/// each of them.
///
/// A read takes the value out, clones it and puts it back, so the clone of `T`
/// must not read the cell it is in. A clone that increments reference counts
/// does not. A write puts the new value in before the old one is dropped, so
/// what the old value does when it is dropped can read the cell and sees the
/// new value.
pub struct OptionCell<T> {
    /// Dropped by the cell, where it holds one: most of these fields hold nothing when their
    /// object goes, and are not worth a call each.
    value: ManuallyDrop<Cell<Option<T>>>,
}

impl<T> Drop for OptionCell<T> {
    #[inline(always)]
    fn drop(&mut self) {
        if std::mem::needs_drop::<T>() && self.is_some() {
            Self::let_go(self.value.take());
        }
    }
}

impl<T> OptionCell<T> {
    #[inline(never)]
    fn let_go(value: Option<T>) {
        drop(value);
    }

    /// A cell that holds nothing.
    #[inline]
    pub const fn new() -> Self {
        Self { value: ManuallyDrop::new(Cell::new(None)) }
    }

    /// Replaces the value. The old value is dropped after the cell holds the
    /// new one.
    #[inline]
    pub fn set(&self, value: Option<T>) {
        drop(self.value.replace(value));
    }

    /// Replaces the value and returns the one the cell held.
    #[inline]
    pub fn replace(&self, value: Option<T>) -> Option<T> {
        self.value.replace(value)
    }

    /// Takes the value out: the cell holds nothing afterwards.
    #[inline]
    pub fn take(&self) -> Option<T> {
        self.value.take()
    }

    /// Calls `read` with the value, without cloning it. `read` must not read the cell.
    #[inline]
    pub fn with<R>(&self, read: impl FnOnce(Option<&T>) -> R) -> R {
        let value = self.value.take();
        let result = read(value.as_ref());
        self.value.set(value);
        result
    }

    /// The value where it is, without taking it out.
    ///
    /// # Safety
    /// Nothing writes the cell while the reference is used.
    #[inline(always)]
    pub unsafe fn peek(&self) -> Option<&T> {
        // SAFETY: the cell is not `Sync`, and the caller keeps writes away.
        unsafe { (*self.value.as_ptr()).as_ref() }
    }

    /// Whether the cell holds a value, without cloning it.
    #[inline]
    pub fn is_some(&self) -> bool {
        // SAFETY: the cell is not `Sync`, and nothing runs between taking the pointer and the end
        // of the read, so nothing writes to the cell while the value is looked at.
        unsafe { (*self.value.as_ptr()).is_some() }
    }
}

impl<T: WeakOptionCellValue> OptionCell<T> {
    /// The object the handle of the cell points to, if the cell holds one and the object is
    /// alive: what `with` and an upgrade give, without taking the handle out and putting it back.
    /// The parents of an element are read this way in every walk up a tree.
    #[inline]
    pub fn upgrade(&self) -> Option<T::Strong> {
        // SAFETY: as in `is_some`. The upgrade of a weak handle reads and writes the counts of
        // the allocation it points to and runs no code of the object, so it cannot reach the
        // cell while the handle is looked at.
        unsafe { (*self.value.as_ptr()).as_ref() }.and_then(WeakOptionCellValue::upgrade_in_place)
    }
}

impl<T> OptionCell<T> {
    /// What [`get`](Self::get) gives, of a handle: it is cloned where it is, not taken out and
    /// put back. This is the read for a cell every element is asked for in a layout pass.
    #[inline]
    pub fn handle(&self) -> Option<T>
    where
        T: CountedHandle,
    {
        // SAFETY: the clone of a counted handle reaches no cell, so nothing writes this one while
        // the handle is read.
        unsafe { self.peek() }.cloned()
    }
}

#[cfg(any(test, feature = "test-probes"))]
crate::ferro_thread_local! {
    /// How often a read took the value out of its cell and put it back.
    #[doc(hidden)]
    pub static READ_BY_TAKING: Cell<u32> = const { Cell::new(0) };
}

impl<T: Clone> OptionCell<T> {
    /// A clone of the value.
    #[inline]
    pub fn get(&self) -> Option<T> {
        #[cfg(any(test, feature = "test-probes"))]
        READ_BY_TAKING.with(|reads| reads.set(reads.get() + 1));
        let value = self.value.take();
        let result = value.clone();
        self.value.set(value);
        result
    }
}

impl<T> Default for OptionCell<T> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone + fmt::Debug> fmt::Debug for OptionCell<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.get().fmt(f)
    }
}

/// What few objects of a type have, in memory of its own that is made when it is asked for: a
/// `OnceCell<Box<T>>`, and used as one.
///
/// An element has about ten of them, all empty in most elements. That one is empty is seen where
/// its object goes, without a call: the compiler makes a function of what a `OnceCell` of a box
/// does when it goes, and calls it for each.
///
/// Public for the controls of the framework; not part of the documented API.
#[doc(hidden)]
pub struct RareCell<T>(ManuallyDrop<OnceCell<Box<T>>>);

impl<T> RareCell<T> {
    /// A cell that holds nothing.
    #[inline]
    pub const fn new() -> Self {
        Self(ManuallyDrop::new(OnceCell::new()))
    }

    #[inline(never)]
    fn let_go(value: Option<Box<T>>) {
        drop(value);
    }
}

impl<T> Default for RareCell<T> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Deref for RareCell<T> {
    type Target = OnceCell<Box<T>>;

    #[inline(always)]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> DerefMut for RareCell<T> {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<T> Drop for RareCell<T> {
    #[inline(always)]
    fn drop(&mut self) {
        if self.0.get().is_some() {
            Self::let_go(self.0.take());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::OptionCell;
    use std::cell::RefCell;
    use std::mem::size_of;
    use std::rc::Rc;

    trait Named {
        fn name(&self) -> &str;
    }

    struct Item(&'static str);

    impl Named for Item {
        fn name(&self) -> &str {
            self.0
        }
    }

    #[test]
    fn a_new_cell_holds_nothing() {
        let cell: OptionCell<Rc<dyn Named>> = OptionCell::new();
        assert!(cell.get().is_none());
    }

    #[test]
    fn a_read_clones_the_value_and_leaves_it_in_the_cell() {
        let item: Rc<dyn Named> = Rc::new(Item("first"));
        let cell = OptionCell::new();
        cell.set(Some(item.clone()));

        let read = cell.get().expect("the value that was set");
        assert!(Rc::ptr_eq(&read, &item));
        assert_eq!(Rc::strong_count(&item), 3);

        drop(read);
        assert_eq!(cell.get().map(|value| value.name().to_string()).as_deref(), Some("first"));
        assert_eq!(Rc::strong_count(&item), 2);
    }

    #[test]
    fn a_write_drops_the_value_it_replaces() {
        let first: Rc<dyn Named> = Rc::new(Item("first"));
        let second: Rc<dyn Named> = Rc::new(Item("second"));
        let cell = OptionCell::new();

        cell.set(Some(first.clone()));
        cell.set(Some(second.clone()));
        assert_eq!(Rc::strong_count(&first), 1);
        assert_eq!(Rc::strong_count(&second), 2);

        cell.set(None);
        assert!(cell.get().is_none());
        assert_eq!(Rc::strong_count(&second), 1);
    }

    #[test]
    fn the_value_that_is_replaced_is_dropped_after_the_cell_holds_the_new_one() {
        struct ReadsTheCellWhenDropped {
            cell: Rc<OptionCell<Rc<Holder>>>,
            seen: Rc<RefCell<Vec<&'static str>>>,
        }

        struct Holder {
            name: &'static str,
            on_drop: Option<ReadsTheCellWhenDropped>,
        }

        impl Drop for Holder {
            fn drop(&mut self) {
                if let Some(reader) = &self.on_drop {
                    let current = reader.cell.get().map(|holder| holder.name).unwrap_or("nothing");
                    reader.seen.borrow_mut().push(current);
                }
            }
        }

        let cell = Rc::new(OptionCell::new());
        let seen = Rc::new(RefCell::new(Vec::new()));
        cell.set(Some(Rc::new(Holder {
            name: "old",
            on_drop: Some(ReadsTheCellWhenDropped { cell: cell.clone(), seen: seen.clone() }),
        })));

        cell.set(Some(Rc::new(Holder { name: "new", on_drop: None })));
        assert_eq!(*seen.borrow(), ["new"]);

        cell.set(None);
    }

    #[test]
    fn a_value_is_taken_or_replaced_without_a_clone() {
        let first: Rc<dyn Named> = Rc::new(Item("first"));
        let second: Rc<dyn Named> = Rc::new(Item("second"));
        let cell = OptionCell::new();
        assert!(!cell.is_some());

        cell.set(Some(first.clone()));
        assert!(cell.is_some());
        assert_eq!(Rc::strong_count(&first), 2);

        let old = cell.replace(Some(second.clone())).expect("the value that was set");
        assert!(Rc::ptr_eq(&old, &first));
        assert_eq!(Rc::strong_count(&first), 2);

        let taken = cell.take().expect("the value that replaced it");
        assert!(Rc::ptr_eq(&taken, &second));
        assert!(!cell.is_some());
        assert!(cell.get().is_none());
    }

    #[test]
    fn the_cell_is_as_large_as_the_value() {
        assert_eq!(size_of::<OptionCell<Rc<dyn Named>>>(), size_of::<Option<Rc<dyn Named>>>());
        assert_eq!(size_of::<OptionCell<Rc<dyn Named>>>(), 2 * size_of::<usize>());
        assert!(size_of::<RefCell<Option<Rc<dyn Named>>>>() > size_of::<OptionCell<Rc<dyn Named>>>());
    }
}
