pub use ferroui_platform_core::utilities::{OptionCell, WeakOptionCellValue};

use crate::type_system::{ObjectType, Ref, WeakRef};

impl<T: ObjectType> WeakOptionCellValue for WeakRef<T> {
    type Strong = Ref<T>;

    #[inline]
    fn upgrade_in_place(&self) -> Option<Ref<T>> {
        self.upgrade()
    }
}

/// Extension trait adding zero-refcount `with_live` access to [`OptionCell<WeakRef<T>>`].
pub(crate) trait OptionCellWeakExt<T: ObjectType> {
    /// Borrows the live object referenced by the cell without incrementing its strong count.
    ///
    /// # Safety
    /// `f` must be a leaf operation that neither writes this cell nor drops the referenced object.
    unsafe fn with_live<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R>;
}

impl<T: ObjectType> OptionCellWeakExt<T> for OptionCell<WeakRef<T>> {
    #[inline(always)]
    unsafe fn with_live<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        unsafe { self.peek() }.and_then(|weak| unsafe { weak.with_live(f) })
    }
}

#[cfg(test)]
mod tests {
    use super::OptionCell;
    use crate::{FerroObject, WeakRef};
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

    #[test]
    fn the_object_of_a_weak_handle_is_read_while_the_handle_stays_in_the_cell() {
        let cell: OptionCell<WeakRef<FerroObject>> = OptionCell::new();
        assert!(!cell.is_some());
        assert!(cell.upgrade().is_none());

        let object = FerroObject::new();
        cell.set(Some(object.downgrade()));
        assert!(cell.is_some());
        let read = cell.upgrade().expect("the object is alive");
        assert!(std::ptr::eq(&*read, &*object));
        // The handle is where it was: a second read gives the object again.
        assert!(cell.upgrade().is_some());

        drop(read);
        drop(object);
        assert!(cell.is_some());
        assert!(cell.upgrade().is_none());
    }
}
