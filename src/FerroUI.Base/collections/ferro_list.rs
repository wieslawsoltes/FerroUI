use super::IFerroListItemValidator;
use crate::data::model::{CollectionChange, Event, INotifyCollectionChanged, INotifyPropertyChanged};
pub use ferroui_system::collections::specialized::{
    NotifyCollectionChangedAction, NotifyCollectionChangedEventArgs, SharedNotifyCollectionChangedEventArgs,
};
use crate::utilities::{HandlerList, WeakEventSender};
use ferroui_system::cell::RefCell;
use std::cell::Cell;
use std::rc::{Rc, Weak};

/// Describes the action notified on a clear of a [`FerroList`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ResetBehavior {
    /// Clearing the list notifies a with a [`NotifyCollectionChangedAction::Reset`].
    #[default]
    Reset,
    /// Clearing the list notifies a with a [`NotifyCollectionChangedAction::Remove`].
    Remove,
}

/// The signature of a collection changed handler.
pub type CollectionChangedHandler<T> = dyn for<'a> Fn(&NotifyCollectionChangedEventArgs<'a, T>);

/// A notifying list.
///
/// Enumeration works on a snapshot, so the list may be modified from within
/// an enumeration or a change notification. The snapshot shares storage with
/// the list and is only copied if the list is modified while it is alive.
///
/// The list is a reference object: the value is a shared handle, clones
/// refer to the same list and handles compare by identity.
pub struct FerroList<T>(Rc<FerroListData<T>>);

/// Where the items of a list are now, for a language binding that reads them there: the first of them, how many there are, and a number
/// that is another one after every change, by which who goes through the list finds that it is no more the one it began with.
#[cfg(feature = "language-binding")]
#[repr(C)]
pub struct ListView {
    pub items: Cell<*const u8>,
    pub count: Cell<u32>,
    pub version: Cell<u32>,
}

#[cfg_attr(feature = "language-binding", repr(C))]
struct FerroListData<T> {
    /// It is the first, so that the lists of all types have it at the same place.
    #[cfg(feature = "language-binding")]
    view: ListView,
    items: RefCell<Rc<Vec<T>>>,
    collection_changed: HandlerList<CollectionChangedHandler<T>>,
    /// The untyped form of the collection changed event
    /// ([`INotifyCollectionChanged`]). Its handlers share their tokens with
    /// the typed ones, so that one change runs all of them in subscription
    /// order, as the single event of the original.
    untyped_collection_changed: Event<CollectionChange>,
    property_changed: Event<str>,
    validator: RefCell<Option<ListValidator<T>>>,
    reset_behavior: Cell<ResetBehavior>,
    /// Rules were made of these setters or animations: they are looked at again after a change ([`note_rules`](FerroList::note_rules)).
    has_rules: Cell<bool>,
    /// About where the last `index_of_distinct` found its item. It lies between two fields that
    /// leave room for no more, so a long list counts in steps (`found_step` there).
    found_at: Cell<u16>,
    /// How many changes were raised (`changes`).
    #[cfg(feature = "language-binding")]
    changes: Cell<u32>,
}

/// The validator of a list: one set through
/// [`set_validate`](FerroList::set_validate), whose routine can be read back
/// and replaced, or any other.
enum ListValidator<T> {
    Item(Rc<ItemValidator<T>>),
    Other(Rc<dyn IFerroListItemValidator<T>>),
}

impl<T> Clone for ListValidator<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Item(validator) => Self::Item(validator.clone()),
            Self::Other(validator) => Self::Other(validator.clone()),
        }
    }
}

struct ItemValidator<T> {
    validate: RefCell<Rc<dyn Fn(&T)>>,
}

impl<T> IFerroListItemValidator<T> for ItemValidator<T> {
    fn validate(&self, item: &T) {
        let validate = self.validate.borrow().clone();
        validate(item)
    }
}

/// The weak form of a [`FerroList`] handle.
pub struct WeakFerroList<T>(Weak<FerroListData<T>>);

impl<T> Clone for WeakFerroList<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: 'static> WeakEventSender for FerroList<T> {
    type Weak = WeakFerroList<T>;

    fn downgrade_sender(&self) -> WeakFerroList<T> {
        WeakFerroList(Rc::downgrade(&self.0))
    }

    fn upgrade_sender(weak: &WeakFerroList<T>) -> Option<Self> {
        weak.0.upgrade().map(FerroList)
    }

    fn sender_address(&self) -> usize {
        Rc::as_ptr(&self.0) as *const () as usize
    }
}

impl<T> Clone for FerroList<T> {
    #[inline]
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> PartialEq for FerroList<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.ptr_eq(other)
    }
}

impl<T> FerroList<T> {
    /// Whether two handles refer to the same list.
    #[inline]
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<T> std::fmt::Debug for FerroList<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FerroList({})", self.0.items.borrow().len())
    }
}

impl<T: Clone> Default for FerroList<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone> FerroList<T> {
    /// Creates an empty list.
    pub fn new() -> Self {
        Self(Rc::new(FerroListData {
            #[cfg(feature = "language-binding")]
            view: ListView { items: Cell::new(std::ptr::null()), count: Cell::new(0), version: Cell::new(0) },
            items: RefCell::new(Rc::new(Vec::new())),
            collection_changed: HandlerList::new(),
            untyped_collection_changed: Event::new(),
            property_changed: Event::new(),
            validator: RefCell::new(None),
            reset_behavior: Cell::new(ResetBehavior::Reset),
            has_rules: Cell::new(false),
            found_at: Cell::new(0),
            #[cfg(feature = "language-binding")]
            changes: Cell::new(0),
        }))
    }

    /// Creates a list with initial items.
    pub fn from_items(items: impl IntoIterator<Item = T>) -> Self {
        let list = Self::new();
        let mut inner = list.0.items.borrow_mut();
        *inner = Rc::new(items.into_iter().collect());
        list.show(&inner);
        drop(inner);
        list
    }

    /// The items are here from now on, for who reads them in place ([`ListView`]).
    #[inline(always)]
    fn show(&self, _items: &[T]) {
        #[cfg(feature = "language-binding")]
        {
            self.0.view.items.set(_items.as_ptr().cast());
            self.0.view.count.set(_items.len() as u32);
        }
    }

    /// As [`show`](Self::show), after a change.
    #[inline(always)]
    fn show_changed(&self, items: &[T]) {
        self.show(items);
        #[cfg(feature = "language-binding")]
        self.0.view.version.set(self.0.view.version.get().wrapping_add(1));
    }

    /// Where the items are, for a language binding.
    #[cfg(feature = "language-binding")]
    #[doc(hidden)]
    pub fn view(&self) -> &ListView {
        &self.0.view
    }

    /// Subscribes to changes. Returns a token for
    /// [`remove_collection_changed`](Self::remove_collection_changed).
    pub fn add_collection_changed(&self, handler: Rc<CollectionChangedHandler<T>>) -> u64 {
        self.0.collection_changed.add(handler)
    }

    /// Unsubscribes a handler.
    pub fn remove_collection_changed(&self, token: u64) -> bool {
        self.0.collection_changed.remove(token)
    }

    /// How many changes the list raised so far, with the one that is being told. A handler that changes the list has its change told
    /// before the first one reaches the handlers after it: a follower that finds two more than at the last time it was told has to read
    /// the list instead.
    #[cfg(feature = "language-binding")]
    #[doc(hidden)]
    #[inline]
    pub fn changes(&self) -> u32 {
        self.0.changes.get()
    }

    /// Every change from now on is one of the setters of the styles ([`crate::styling::setters_changed`]).
    pub(crate) fn note_rules(&self) {
        self.0.has_rules.set(true);
    }

    /// Whether anything is subscribed to changes, typed or untyped.
    pub fn has_collection_changed_subscribers(&self) -> bool {
        !self.0.collection_changed.is_empty() || self.0.untyped_collection_changed.has_handlers()
    }

    /// How many are subscribed to changes, typed and untyped.
    #[doc(hidden)]
    pub fn collection_changed_handler_count(&self) -> usize {
        self.0.collection_changed.len() + self.0.untyped_collection_changed.handler_count()
    }

    /// The number of items in the list.
    #[inline]
    pub fn count(&self) -> usize {
        self.0.items.borrow().len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.0.items.borrow().is_empty()
    }

    /// The number of items the list can hold before its storage grows.
    pub fn capacity(&self) -> usize {
        self.0.items.borrow().capacity()
    }

    /// Sets the number of items the list can hold before its storage grows.
    ///
    /// # Panics
    /// Panics if `capacity` is less than the number of items, as the
    /// managed original throws.
    pub fn set_capacity(&self, capacity: usize) {
        let mut items = self.0.items.borrow_mut();
        assert!(capacity >= items.len(), "capacity was less than the current size.");
        if capacity == items.capacity() {
            return;
        }
        // The storage of a snapshot that is still alive is left to the snapshot.
        let mut resized = Vec::with_capacity(capacity);
        resized.extend(items.iter().cloned());
        *items = Rc::new(resized);
        self.show(&items);
    }

    /// The reset behavior of the list.
    pub fn reset_behavior(&self) -> ResetBehavior {
        self.0.reset_behavior.get()
    }

    pub fn set_reset_behavior(&self, value: ResetBehavior) {
        self.0.reset_behavior.set(value)
    }

    /// The validation routine that is invoked for every item before it is
    /// added to the list.
    pub fn validate(&self) -> Option<Rc<dyn Fn(&T)>>
    where
        T: 'static,
    {
        match self.0.validator.borrow().as_ref() {
            None => None,
            Some(ListValidator::Item(item_validator)) => Some(item_validator.validate.borrow().clone()),
            Some(ListValidator::Other(other)) => {
                let other = other.clone();
                Some(Rc::new(move |item: &T| other.validate(item)))
            }
        }
    }

    /// Sets a validation routine that is invoked for every item before it is
    /// added to the list; it rejects an item by panicking.
    pub fn set_validate(&self, value: Option<Rc<dyn Fn(&T)>>)
    where
        T: 'static,
    {
        let Some(value) = value else {
            self.set_validator(None);
            return;
        };

        let current = self.0.validator.borrow().clone();
        if let Some(ListValidator::Item(item_validator)) = current {
            *item_validator.validate.borrow_mut() = value;
        } else {
            *self.0.validator.borrow_mut() =
                Some(ListValidator::Item(Rc::new(ItemValidator { validate: RefCell::new(value) })));
        }
    }

    /// The validator that is invoked for every item before it is added to the
    /// list.
    pub fn validator(&self) -> Option<Rc<dyn IFerroListItemValidator<T>>>
    where
        T: 'static,
    {
        match self.0.validator.borrow().as_ref()? {
            ListValidator::Item(item_validator) => Some(item_validator.clone()),
            ListValidator::Other(other) => Some(other.clone()),
        }
    }

    pub fn set_validator(&self, value: Option<Rc<dyn IFerroListItemValidator<T>>>) {
        *self.0.validator.borrow_mut() = value.map(ListValidator::Other);
    }

    /// The item at `index`. Panics if out of range.
    #[inline]
    pub fn get(&self, index: usize) -> T {
        self.0.items.borrow()[index].clone()
    }

    /// The item at `index`, if in range.
    #[inline]
    pub fn try_get(&self, index: usize) -> Option<T> {
        self.0.items.borrow().get(index).cloned()
    }

    /// Replaces the item at `index`.
    pub fn set(&self, index: usize, value: T)
    where
        T: PartialEq,
    {
        crate::unless_refused!(self.validate_item(&value), return);
        let old = self.get(index);
        if old != value {
            self.modify(|items| items[index] = value.clone());
            self.notify(NotifyCollectionChangedEventArgs {
                action: NotifyCollectionChangedAction::Replace,
                new_items: std::slice::from_ref(&value),
                old_items: std::slice::from_ref(&old),
                new_starting_index: index as i32,
                old_starting_index: index as i32,
            });
        }
    }

    /// A snapshot of the items. It stays valid and unchanged if the list is
    /// modified.
    #[inline]
    pub fn snapshot(&self) -> Rc<Vec<T>> {
        self.0.items.borrow().clone()
    }

    /// Upstream `InnerForTests` of the list that can be mutated while it is enumerated: the identity of the storage. For unit tests
    /// only: it does not keep the storage alive, as a snapshot would.
    #[cfg(test)]
    pub(crate) fn inner_for_tests(&self) -> *const Vec<T> {
        Rc::as_ptr(&self.0.items.borrow())
    }

    /// Copies the items into a vector.
    pub fn to_vec(&self) -> Vec<T> {
        self.0.items.borrow().as_ref().clone()
    }

    /// Calls `f` for each item of a snapshot of the list.
    pub fn for_each(&self, mut f: impl FnMut(&T)) {
        if self.is_empty() {
            return;
        }
        for item in self.snapshot().iter() {
            f(item);
        }
    }

    /// Adds an item to the collection.
    pub fn add(&self, item: T) {
        crate::unless_refused!(self.validate_item(&item), return);
        self.put(self.count(), item);
    }

    /// The list has the only one of the item, and who hears of it reads it there: a handler that changes the list meanwhile leaves this storage.
    fn put(&self, index: usize, item: T) {
        self.modify(|items| items.insert(index, item));
        let items = self.snapshot();
        self.notify_add(items.get(index).map_or(&[], std::slice::from_ref), index);
    }

    /// Adds multiple items to the collection.
    pub fn add_range(&self, items: impl IntoIterator<Item = T>) {
        self.insert_range(self.count(), items)
    }

    /// Inserts an item at the specified index.
    pub fn insert(&self, index: usize, item: T) {
        crate::unless_refused!(self.validate_item(&item), return);
        self.put(index, item);
    }

    /// Inserts multiple items at the specified index.
    pub fn insert_range(&self, index: usize, items: impl IntoIterator<Item = T>) {
        let items = items.into_iter();
        // A few items, as the children of most elements are, are not worth a list of their own
        // on the heap (desktop-performance.md, section 9.75); a long range is collected as it
        // always was.
        if items.size_hint().1.is_some_and(|most| most <= 4) {
            let added: smallvec::SmallVec<[T; 4]> = items.collect();
            self.insert_items(index, &added);
        } else {
            let added: Vec<T> = items.collect();
            self.insert_items(index, &added);
        }
    }

    /// Inserts the items of `added` at `index` and tells the handlers once.
    fn insert_items(&self, index: usize, added: &[T]) {
        if added.is_empty() {
            return;
        }
        crate::unless_refused!({
            for item in added {
                self.validate_item(item);
            }
        }, return);
        self.modify(|list| {
            list.splice(index..index, added.iter().cloned());
        });
        self.notify_add(added, index);
    }

    /// Moves an item to a new index.
    pub fn move_item(&self, old_index: usize, new_index: usize) {
        let item = self.get(old_index);
        self.modify(|items| {
            let item = items.remove(old_index);
            items.insert(new_index, item);
        });
        self.notify(NotifyCollectionChangedEventArgs {
            action: NotifyCollectionChangedAction::Move,
            new_items: std::slice::from_ref(&item),
            old_items: std::slice::from_ref(&item),
            new_starting_index: new_index as i32,
            old_starting_index: old_index as i32,
        });
    }

    /// Moves multiple items to a new index.
    pub fn move_range(&self, old_index: usize, count: usize, new_index: usize) {
        let moved: Vec<T> = self.get_range(old_index, count);
        let mut insert_at = new_index as isize;
        if new_index > old_index {
            insert_at -= count as isize - 1;
        }
        let insert_at = insert_at as usize;
        self.modify(|items| {
            items.drain(old_index..old_index + count);
            items.splice(insert_at..insert_at, moved.iter().cloned());
        });
        self.notify(NotifyCollectionChangedEventArgs {
            action: NotifyCollectionChangedAction::Move,
            new_items: &moved,
            old_items: &moved,
            new_starting_index: new_index as i32,
            old_starting_index: old_index as i32,
        });
    }

    /// Reorders the items in place according to permutation `order` (`new[i] = old[order[i]]`)
    /// without emitting `Remove` or `Add` notifications.
    ///
    /// Panics if `order` is not a permutation of `0..self.count()`.
    pub fn reorder_by_indices(&self, order: &[usize]) {
        if !self.reorder_without_notify(order) {
            return;
        }
        self.notify(NotifyCollectionChangedEventArgs {
            action: NotifyCollectionChangedAction::Move,
            new_items: &[],
            old_items: &[],
            new_starting_index: -1,
            old_starting_index: -1,
        });
    }

    /// Reorders the items in place according to permutation `order` (`new[i] = old[order[i]]`)
    /// without emitting collection-changed notifications. Returns `true` if the order changed.
    ///
    /// Panics if `order` is not a permutation of `0..self.count()`.
    pub fn reorder_without_notify(&self, order: &[usize]) -> bool {
        let len = self.count();
        assert_eq!(order.len(), len, "reorder_by_indices length mismatch");
        if len <= 1 {
            if len == 1 {
                assert_eq!(order[0], 0, "reorder_by_indices out of bounds");
            }
            return false;
        }
        let mut seen = vec![false; len];
        let mut identity = true;
        for (i, &src) in order.iter().enumerate() {
            assert!(src < len, "reorder_by_indices index {src} out of bounds for length {len}");
            assert!(!seen[src], "reorder_by_indices duplicate index {src}");
            seen[src] = true;
            if src != i {
                identity = false;
            }
        }
        if identity {
            return false;
        }
        let mut items = self.0.items.borrow_mut();
        let next: Vec<T> = order.iter().map(|&src| items[src].clone()).collect();
        *items = Rc::new(next);
        self.show_changed(&items);
        true
    }

    /// Removes the item at the specified index.
    pub fn remove_at(&self, index: usize) {
        self.take_at(index);
    }

    /// Removes the item at the specified index, and gives it back.
    pub(crate) fn take_at(&self, index: usize) -> T {
        let item = self.modify(|items| items.remove(index));
        self.notify_remove(std::slice::from_ref(&item), index);
        item
    }

    /// Removes a range of elements from the collection.
    pub fn remove_range(&self, index: usize, count: usize) {
        if count == 0 {
            return;
        }
        let items = self.0.items.borrow();
        let removed = &items[index..index + count];
        // One item needs no list of its own.
        if removed.len() == 1 {
            drop(items);
            return self.remove_at(index);
        }
        let removed = removed.to_vec();
        drop(items);
        self.modify(|items| {
            items.drain(index..index + count);
        });
        self.notify_remove(&removed, index);
    }

    /// Replaces the contents and publishes one reset after validation succeeds.
    /// Returns whether the list changed. Existing snapshots retain their items.
    pub fn replace_all(&self, items: impl IntoIterator<Item = T>) -> bool
    where
        T: PartialEq,
    {
        let items: Vec<T> = items.into_iter().collect();
        let old = self.snapshot();
        if old.as_slice() == items.as_slice() {
            return false;
        }
        crate::unless_refused!({
            for item in &items {
                self.validate_item(item);
            }
        }, return false);
        let count_changed = old.len() != items.len();
        let items = Rc::new(items);
        self.show_changed(&items);
        *self.0.items.borrow_mut() = items;
        self.notify(NotifyCollectionChangedEventArgs {
            action: NotifyCollectionChangedAction::Reset,
            new_items: &[],
            old_items: &[],
            new_starting_index: -1,
            old_starting_index: -1,
        });
        if count_changed {
            self.notify_count_changed();
        }
        true
    }

    /// Removes all items from the collection.
    pub fn clear(&self) {
        if self.count() > 0 {
            let subscribed = self.has_collection_changed_subscribers() || self.0.has_rules.get();
            let removed = subscribed && self.0.reset_behavior.get() == ResetBehavior::Remove;
            // Upstream `_inner.Clear()`: the storage is cleared in place and keeps its capacity. While a
            // snapshot is alive the storage is left to it (upstream `OnMutating` of the list that can be
            // enumerated while it changes).
            enum Old<T> {
                Owned(Vec<T>),
                Shared(Rc<Vec<T>>),
            }
            let old = {
                // Before they go: what goes with the last of them may look.
                self.show_changed(&[]);
                let mut items = self.0.items.borrow_mut();
                match Rc::get_mut(&mut items) {
                    Some(inner) => {
                        let old = if removed { inner.clone() } else { Vec::new() };
                        inner.clear();
                        Old::Owned(old)
                    }
                    None => Old::Shared(std::mem::replace(&mut *items, Rc::new(Vec::new()))),
                }
            };
            if subscribed {
                let old_slice: &[T] = match &old {
                    Old::Owned(v) => v,
                    Old::Shared(r) => r,
                };
                match self.0.reset_behavior.get() {
                    ResetBehavior::Reset => self.notify(NotifyCollectionChangedEventArgs {
                        action: NotifyCollectionChangedAction::Reset,
                        new_items: &[],
                        old_items: &[],
                        new_starting_index: -1,
                        old_starting_index: -1,
                    }),
                    ResetBehavior::Remove => self.notify(NotifyCollectionChangedEventArgs {
                        action: NotifyCollectionChangedAction::Remove,
                        new_items: &[],
                        old_items: old_slice,
                        new_starting_index: -1,
                        old_starting_index: 0,
                    }),
                }
            }

            self.notify_count_changed();
        }
    }

    /// Copies the items into `array`, starting at `array_index`.
    ///
    /// # Panics
    /// Panics if `array` is too small, as the managed original throws.
    pub fn copy_to(&self, array: &mut [T], array_index: usize) {
        let items = self.0.items.borrow();
        assert!(
            array_index <= array.len() && array.len() - array_index >= items.len(),
            "Destination array was not long enough. Check the destination index, length, and the array's lower bounds."
        );
        array[array_index..array_index + items.len()].clone_from_slice(&items);
    }

    /// Gets a range of items from the collection.
    pub fn get_range(&self, index: usize, count: usize) -> Vec<T> {
        self.0.items.borrow()[index..index + count].to_vec()
    }

    /// Ensures that the capacity of the list is at least `capacity`.
    pub fn ensure_capacity(&self, capacity: usize) {
        // Adapted from List<T> implementation.
        let current_capacity = self.capacity();
        if current_capacity < capacity {
            let mut new_capacity = if current_capacity == 0 { 4 } else { current_capacity * 2 };

            if new_capacity < capacity {
                new_capacity = capacity;
            }

            self.set_capacity(new_capacity);
        }
    }

    #[inline(never)]
    fn validate_item(&self, item: &T) {
        let validator = {
            let borrowed = self.0.validator.borrow();
            if borrowed.is_none() {
                return;
            }
            borrowed.clone()
        };
        match validator {
            None => {}
            Some(ListValidator::Item(validator)) => validator.validate(item),
            Some(ListValidator::Other(validator)) => validator.validate(item),
        }
    }

    fn modify<R>(&self, f: impl FnOnce(&mut Vec<T>) -> R) -> R {
        let mut items = self.0.items.borrow_mut();
        let items = Rc::make_mut(&mut items);
        // They may be in a list of their own by now, and a change that is refused leaves them there.
        self.show(items);
        let result = f(items);
        self.show_changed(items);
        result
    }

    #[inline(never)]
    fn notify(&self, e: NotifyCollectionChangedEventArgs<'_, T>) {
        #[cfg(feature = "language-binding")]
        self.0.changes.set(self.0.changes.get().wrapping_add(1));
        if self.0.has_rules.get() {
            crate::styling::setters_changed();
        }
        raise_collection_changed(&self.0.collection_changed, &self.0.untyped_collection_changed, &e);
    }

    #[inline(never)]
    fn notify_add(&self, items: &[T], index: usize) {
        self.notify(NotifyCollectionChangedEventArgs {
            action: NotifyCollectionChangedAction::Add,
            new_items: items,
            old_items: &[],
            new_starting_index: index as i32,
            old_starting_index: -1,
        });

        self.notify_count_changed();
    }

    fn notify_count_changed(&self) {
        if self.0.property_changed.has_handlers() {
            self.0.property_changed.raise("Count");
        }
    }

    #[inline(never)]
    fn notify_remove(&self, items: &[T], index: usize) {
        self.notify(NotifyCollectionChangedEventArgs {
            action: NotifyCollectionChangedAction::Remove,
            new_items: &[],
            old_items: items,
            new_starting_index: -1,
            old_starting_index: index as i32,
        });

        self.notify_count_changed();
    }
}

/// Runs the typed and the untyped handlers of a collection changed event in
/// subscription order (their tokens come from one counter).
#[inline(never)]
pub(super) fn raise_collection_changed<T>(
    typed: &HandlerList<CollectionChangedHandler<T>>,
    untyped: &Event<CollectionChange>,
    e: &NotifyCollectionChangedEventArgs<'_, T>,
) {
    let has_untyped = untyped.has_handlers();
    if typed.is_empty() && !has_untyped {
        return;
    }
    if !has_untyped {
        let typed = typed.snapshot();
        for (_, handler) in typed.iter() {
            handler(e);
        }
        return;
    }
    let typed = typed.snapshot();
    let untyped = untyped.snapshot();
    let change = CollectionChange {
        action: e.action,
        new_starting_index: e.new_starting_index,
        new_count: e.new_items.len(),
        old_starting_index: e.old_starting_index,
        old_count: e.old_items.len(),
    };
    let mut untyped = untyped.iter().peekable();
    for (token, handler) in typed.iter() {
        while let Some((_, earlier)) = untyped.next_if(|(other, _)| *other < token) {
            earlier(&change);
        }
        handler(e);
    }
    for (_, handler) in untyped {
        handler(&change);
    }
}

impl<T> INotifyCollectionChanged for FerroList<T> {
    fn collection_changed(&self) -> &Event<CollectionChange> {
        &self.0.untyped_collection_changed
    }
}

impl<T> INotifyPropertyChanged for FerroList<T> {
    fn property_changed(&self) -> &Event<str> {
        &self.0.property_changed
    }
}

impl<T: Clone + PartialEq> FerroList<T> {
    /// Tests whether the collection contains an item.
    pub fn contains(&self, item: &T) -> bool {
        self.0.items.borrow().contains(item)
    }

    /// The index of an item in the collection.
    pub fn index_of(&self, item: &T) -> Option<usize> {
        self.0.items.borrow().iter().position(|i| i == item)
    }

    /// The index of an item in a list that has every item once, as the children of a panel are.
    /// What asks for one item asks for one near it next (children that leave a panel one after the
    /// other, rows that ask for their index), and in the order of the list or against it: the
    /// search goes outward from the item it found last, and not from the first one every time.
    #[doc(hidden)]
    pub fn index_of_distinct(&self, item: &T) -> Option<usize> {
        let items = self.0.items.borrow();
        // One for every list of up to 65,535 items.
        let found_step = (items.len() >> u16::BITS) + 1;
        let found_at = usize::from(self.0.found_at.get()) * found_step;
        let (before, after) = items.split_at(found_at.min(items.len()));
        let index = (0..before.len().max(after.len())).find_map(|distance| {
            if after.get(distance) == Some(item) {
                return Some(before.len() + distance);
            }
            before.len().checked_sub(distance + 1).filter(|&index| before[index] == *item)
        })?;
        self.0.found_at.set((index / found_step) as u16);
        Some(index)
    }

    /// Removes an item from the collection. Returns true if it was present.
    pub fn remove(&self, item: &T) -> bool {
        match self.index_of(item) {
            Some(index) => {
                self.remove_at(index);
                true
            }
            None => false,
        }
    }

    /// Where `items` are, in order, a run of the list that no item of `items` precedes or follows
    /// (`None` when they are not, or are too few to be worth looking for).
    fn contiguous_run(&self, items: &[T]) -> Option<usize> {
        if items.len() < 8 {
            return None;
        }
        let list = self.0.items.borrow();
        let start = list.iter().position(|item| *item == items[0])?;
        let end = start + items.len();
        if end > list.len() || list[start..end] != *items {
            return None;
        }
        let outside = |index: usize| !items.contains(&list[index]);
        if (start > 0 && !outside(start - 1)) || (end < list.len() && !outside(end)) {
            return None;
        }
        Some(start)
    }

    /// Removes multiple items from the collection.
    ///
    /// Each run of adjacent items that are removed is notified as one
    /// removal, from the end of the list to its start.
    pub fn remove_all(&self, items: impl IntoIterator<Item = T>) {
        // The original collects the items into a hash set. Every managed
        // object can be hashed; Rust item types need not be, so the set is not
        // ported and membership is a linear search by equality, which keeps
        // the behaviour without a `Hash` bound.
        let h_items: Vec<T> = items.into_iter().collect();
        // An addition (FerroUI deviation, desktop-performance.md section 9.21): items that are one
        // run of the list (a panel cleared, a range removed) are removed as that run, which the
        // search below notifies as one removal too, without searching the items for every item
        // of the list (quadratic in their number).
        if let Some(start) = self.contiguous_run(&h_items) {
            self.remove_range(start, h_items.len());
            return;
        }
        let mut counter = 0;

        let mut i = self.count();
        while i > 0 {
            i -= 1;
            let contained = h_items.contains(&self.0.items.borrow()[i]);
            if contained {
                counter += 1;
            } else if counter > 0 {
                self.remove_range(i + 1, counter);
                counter = 0;
            }
        }

        if counter > 0 {
            self.remove_range(0, counter);
        }
    }
}

#[cfg(test)]
mod tests {
    //! Not ported: `Can_CopyTo_Array_Of_Base_Type` (copies into an array of
    //! a base element type through array covariance, which Rust does not
    //! have), and the `*_With_Null_Should_Throw_Exception` tests (no null
    //! arguments in Rust).

    /// The list has the only one of an item, and a handler that changes the list reads the item it was told of all the same.
    #[test]
    fn an_item_that_is_added_is_not_copied() {
        use std::{cell::Cell, cell::RefCell, rc::Rc};

        struct Item(i32, Rc<Cell<u32>>);

        impl Clone for Item {
            fn clone(&self) -> Self {
                self.1.set(self.1.get() + 1);
                Item(self.0, self.1.clone())
            }
        }

        let copies = Rc::new(Cell::new(0));
        let item = |number| Item(number, copies.clone());
        let list = super::FerroList::new();
        list.add(item(1));
        let told = Rc::new(RefCell::new(Vec::new()));
        let (tell, changed) = (told.clone(), list.clone());
        list.add_collection_changed(Rc::new(move |e: &super::NotifyCollectionChangedEventArgs<'_, Item>| {
            if e.new_items.first().is_some_and(|item| item.0 == 4) {
                changed.clear();
            }
            tell.borrow_mut().push((e.new_starting_index, e.new_items.first().map(|item| item.0)));
        }));
        list.add(item(2));
        list.insert(0, item(3));
        assert_eq!(copies.get(), 0);
        assert_eq!(list.to_vec().iter().map(|item| item.0).collect::<Vec<_>>(), [3, 1, 2]);
        list.add(item(4));
        assert_eq!(*told.borrow(), [(1, Some(2)), (0, Some(3)), (-1, None), (3, Some(4))]);
        assert!(list.is_empty());
    }

    #[test]
    fn capacity_is_read_and_set() {
        let list = super::FerroList::from_items([1, 2, 3]);
        list.set_capacity(16);
        assert_eq!(list.capacity(), 16);
        assert_eq!(list.to_vec(), vec![1, 2, 3]);
        // A snapshot taken before keeps its items.
        let snapshot = list.snapshot();
        list.set_capacity(3);
        assert_eq!(list.capacity(), 3);
        assert_eq!(*snapshot, vec![1, 2, 3]);
    }

    #[test]
    #[should_panic(expected = "capacity was less than the current size.")]
    fn capacity_below_the_count_is_rejected() {
        super::FerroList::from_items([1, 2, 3]).set_capacity(2);
    }

    use super::*;

    fn tracked(list: &FerroList<i32>) -> Rc<RefCell<Vec<(NotifyCollectionChangedAction, Vec<i32>, Vec<i32>, i32, i32)>>> {
        let log = Rc::new(RefCell::new(Vec::new()));
        let l = log.clone();
        list.add_collection_changed(Rc::new(move |e: &NotifyCollectionChangedEventArgs<'_, i32>| {
            l.borrow_mut().push((
                e.action,
                e.new_items.to_vec(),
                e.old_items.to_vec(),
                e.new_starting_index,
                e.old_starting_index,
            ));
        }));
        log
    }

    type Logged = (NotifyCollectionChangedAction, Vec<i32>, Vec<i32>, i32, i32);

    /// Upstream `AssertEvent`: the changes `action` raises.
    fn assert_event(items: &FerroList<i32>, action: impl FnOnce(), expected_events: &[Logged]) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let l = log.clone();
        let token = items.add_collection_changed(Rc::new(move |e: &NotifyCollectionChangedEventArgs<'_, i32>| {
            l.borrow_mut().push((e.action, e.new_items.to_vec(), e.old_items.to_vec(), e.new_starting_index, e.old_starting_index));
        }));
        action();
        items.remove_collection_changed(token);
        assert_eq!(*log.borrow(), expected_events);
    }

    fn strings(items: impl IntoIterator<Item = String>) -> FerroList<String> {
        FerroList::from_items(items)
    }

    fn removals(list: &FerroList<String>) -> Rc<RefCell<Vec<(NotifyCollectionChangedAction, i32, Vec<String>)>>> {
        let log = Rc::new(RefCell::new(Vec::new()));
        let l = log.clone();
        list.add_collection_changed(Rc::new(move |e: &NotifyCollectionChangedEventArgs<'_, String>| {
            l.borrow_mut().push((e.action, e.old_starting_index, e.old_items.to_vec()));
        }));
        log
    }

    /// An item that counts how often it is compared.
    #[derive(Clone)]
    struct Compared(usize, Rc<Cell<usize>>);

    impl PartialEq for Compared {
        fn eq(&self, other: &Self) -> bool {
            self.1.set(self.1.get() + 1);
            self.0 == other.0
        }
    }

    // Not from the reference tests.
    #[test]
    fn an_item_near_the_last_one_is_found_with_a_few_compares_however_long_the_list_is() {
        for count in [100, 10_000, 200_000] {
            let compared = Rc::new(Cell::new(0));
            let item = |index| Compared(index, compared.clone());
            let list = FerroList::from_items((0..count).map(item));
            let search = |index| {
                compared.set(0);
                let found = list.index_of_distinct(&item(index));
                (found, compared.take())
            };

            for (near, index) in [(false, 40), (true, 40), (true, 41), (true, 39), (true, 30), (true, 47)] {
                let (found, compares) = search(index);
                assert_eq!(found, Some(index));
                assert!(!near || compares <= 48, "{compares} compares for item {index} of {count}");
            }

            // Every fourth item leaves, one after the other.
            for (removed, index) in (count - 50..count).step_by(4).enumerate() {
                let (found, compares) = search(index);
                assert_eq!(found, Some(index - removed));
                assert!(removed == 0 || compares <= 16, "{compares} compares for item {index} of {count}");
                list.remove_at(index - removed);
                assert_eq!(search(index).0, None);
            }
            assert_eq!(search(0).0, Some(0));
            assert_eq!(search(count - 1).0, Some(list.count() - 1));

            list.clear();
            assert_eq!(search(2), (None, 0));
        }
    }

    // Not from the reference tests: a few items are collected without a list on the heap and
    // many as before (desktop-performance.md, section 9.75); the handlers are told the same.
    #[test]
    fn a_range_is_one_change_whether_it_has_a_few_items_or_many() {
        for count in [1, 4, 5, 64] {
            let list = FerroList::from_items([-1, -2]);
            let range: Vec<i32> = (0..count).collect();
            // An iterator that does not know how long it is at most is collected as a long range.
            for unknown_length in [false, true] {
                let mut source = range.clone().into_iter();
                let items: Box<dyn Iterator<Item = i32>> = if unknown_length {
                    Box::new(std::iter::from_fn(move || source.next()))
                } else {
                    Box::new(source)
                };
                assert_event(
                    &list,
                    || list.insert_range(1, items),
                    &[(NotifyCollectionChangedAction::Add, range.clone(), vec![], 1, -1)],
                );
                assert_eq!(list.to_vec()[1..1 + range.len()], range[..]);
                list.remove_range(1, range.len());
            }
            list.insert_range(0, std::iter::empty());
            assert_eq!(list.to_vec(), vec![-1, -2]);
        }
    }

    #[test]
    fn items_passed_to_constructor_should_appear_in_list() {
        let items = [1, 2, 3];
        let target = FerroList::from_items(items);

        assert_eq!(target.to_vec(), items);
    }

    #[test]
    #[should_panic]
    fn insert_range_past_end_should_throw_exception() {
        let target = FerroList::<i32>::new();

        target.insert_range(1, vec![1]);
    }

    #[test]
    fn move_should_move_one_item() {
        let target = FerroList::from_items([1, 2, 3]);

        assert_event(&target, || target.move_item(0, 1), &[(NotifyCollectionChangedAction::Move, vec![1], vec![1], 1, 0)]);

        assert_eq!(target.to_vec(), [2, 1, 3]);
    }

    #[test]
    fn move_should_update_collection() {
        let target = FerroList::from_items([1, 2, 3]);

        target.move_item(2, 0);

        assert_eq!(target.to_vec(), [3, 1, 2]);
    }

    #[test]
    fn move_range_should_update_collection() {
        let target = FerroList::from_items([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);

        target.move_range(4, 3, 0);

        assert_eq!(target.to_vec(), [5, 6, 7, 1, 2, 3, 4, 8, 9, 10]);
    }

    #[test]
    fn move_range_can_move_to_end() {
        let target = FerroList::from_items([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);

        target.move_range(0, 5, 9);

        assert_eq!(target.to_vec(), [6, 7, 8, 9, 10, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn move_range_raises_correct_collection_changed_event() {
        let target = FerroList::from_items([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);

        let moved = vec![1, 2, 3, 4, 5, 6, 7, 8, 9];
        assert_event(
            &target,
            || target.move_range(0, 9, 9),
            &[(NotifyCollectionChangedAction::Move, moved.clone(), moved, 9, 0)],
        );

        assert_eq!(target.to_vec(), [10, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    }

    #[test]
    fn move_range_should_move_one_item() {
        let target = FerroList::from_items([1, 2, 3]);

        assert_event(&target, || target.move_range(0, 1, 1), &[(NotifyCollectionChangedAction::Move, vec![1], vec![1], 1, 0)]);

        assert_eq!(target.to_vec(), [2, 1, 3]);
    }

    #[test]
    fn adding_item_should_raise_collection_changed() {
        let target = FerroList::from_items([1, 2]);
        let log = tracked(&target);

        target.add(3);

        assert_eq!(*log.borrow(), vec![(NotifyCollectionChangedAction::Add, vec![3], vec![], 2, -1)]);
    }

    #[test]
    fn adding_items_should_raise_collection_changed() {
        let target = FerroList::from_items([1, 2]);
        let log = tracked(&target);

        target.add_range([3, 4]);

        assert_eq!(*log.borrow(), vec![(NotifyCollectionChangedAction::Add, vec![3, 4], vec![], 2, -1)]);
    }

    #[test]
    fn add_range_i_enumerable_should_raise_count_property_changed() {
        let target = FerroList::from_items([1, 2, 3, 4, 5]);
        let raised = Rc::new(Cell::new(false));
        let r = raised.clone();
        let t = target.clone();

        target.property_changed().add(Rc::new(move |e: &str| {
            assert_eq!(e, "Count");
            assert_eq!(t.count(), 7);
            r.set(true);
        }));

        target.add_range(6..8);

        assert!(raised.get());
    }

    #[test]
    fn add_range_items_should_raise_correct_collection_changed() {
        let target = FerroList::<Rc<i32>>::new();

        let event_items = Rc::new(RefCell::new(Vec::new()));
        let e = event_items.clone();

        target.add_collection_changed(Rc::new(move |args: &NotifyCollectionChangedEventArgs<'_, Rc<i32>>| {
            e.borrow_mut().extend(args.new_items.iter().cloned());
        }));

        target.add_range((0..10).map(Rc::new));

        let event_items = event_items.borrow();
        let target = target.to_vec();
        assert_eq!(event_items.len(), target.len());
        assert!(event_items.iter().zip(&target).all(|(a, b)| Rc::ptr_eq(a, b)));
    }

    #[test]
    fn replacing_item_should_raise_collection_changed() {
        let target = FerroList::from_items([1, 2]);
        let log = tracked(&target);

        target.set(1, 3);

        assert_eq!(*log.borrow(), vec![(NotifyCollectionChangedAction::Replace, vec![3], vec![2], 1, 1)]);
    }

    #[test]
    fn inserting_item_should_raise_collection_changed() {
        let target = FerroList::from_items([1, 2]);
        let log = tracked(&target);

        target.insert(1, 3);

        assert_eq!(*log.borrow(), vec![(NotifyCollectionChangedAction::Add, vec![3], vec![], 1, -1)]);
    }

    #[test]
    fn inserting_items_should_raise_collection_changed() {
        let target = FerroList::from_items([1, 2]);
        let log = tracked(&target);

        target.insert_range(1, [3, 4]);

        assert_eq!(*log.borrow(), vec![(NotifyCollectionChangedAction::Add, vec![3, 4], vec![], 1, -1)]);
    }

    #[test]
    fn removing_item_should_raise_collection_changed() {
        let target = FerroList::from_items([1, 2, 3]);
        let log = tracked(&target);

        target.remove(&3);

        assert_eq!(*log.borrow(), vec![(NotifyCollectionChangedAction::Remove, vec![], vec![3], -1, 2)]);
    }

    #[test]
    fn moving_item_should_raise_collection_changed() {
        let target = FerroList::from_items([1, 2, 3]);
        let log = tracked(&target);

        target.move_item(2, 0);

        assert_eq!(*log.borrow(), vec![(NotifyCollectionChangedAction::Move, vec![3], vec![3], 0, 2)]);
    }

    #[test]
    fn moving_items_should_raise_collection_changed() {
        let target = FerroList::from_items([1, 2, 3]);
        let log = tracked(&target);

        target.move_range(1, 2, 0);

        assert_eq!(*log.borrow(), vec![(NotifyCollectionChangedAction::Move, vec![2, 3], vec![2, 3], 0, 1)]);
    }

    #[test]
    fn clearing_items_should_raise_collection_changed_reset() {
        let target = FerroList::from_items([1, 2, 3]);
        let log = tracked(&target);

        target.clear();

        assert_eq!(*log.borrow(), vec![(NotifyCollectionChangedAction::Reset, vec![], vec![], -1, -1)]);
    }

    #[test]
    fn clearing_items_should_raise_collection_changed_remove() {
        let target = FerroList::from_items([1, 2, 3]);
        target.set_reset_behavior(ResetBehavior::Remove);
        let log = tracked(&target);

        target.clear();

        assert_eq!(*log.borrow(), vec![(NotifyCollectionChangedAction::Remove, vec![], vec![1, 2, 3], -1, 0)]);
    }

    #[test]
    fn can_copy_to_array_of_same_type() {
        let target = FerroList::from_items(["foo", "bar", "baz"].map(String::from));
        let mut result = vec![String::new(); 3];

        target.copy_to(&mut result, 0);

        assert_eq!(target.to_vec(), result);
    }

    #[test]
    fn remove_all_should_send_single_notification_for_sequential_range() {
        let target = strings((0..10).map(|x| format!("Item {x}")));
        let to_remove = ["Item 5", "Item 6", "Item 7"].map(String::from);
        let log = removals(&target);

        target.remove_all(to_remove.clone());

        assert_eq!(*log.borrow(), vec![(NotifyCollectionChangedAction::Remove, 5, to_remove.to_vec())]);
    }

    #[test]
    fn remove_all_should_send_single_notification_for_sequential_range_with_duplicate_source_items() {
        let target = strings((0..20).map(|x| format!("Item {}", x / 2)));
        let to_remove = ["Item 5", "Item 6", "Item 7"].map(String::from);
        let log = removals(&target);

        target.remove_all(to_remove);

        let expected = ["Item 5", "Item 5", "Item 6", "Item 6", "Item 7", "Item 7"].map(String::from).to_vec();
        assert_eq!(*log.borrow(), vec![(NotifyCollectionChangedAction::Remove, 10, expected)]);
    }

    #[test]
    fn remove_all_should_send_multiple_notifications_for_non_sequential_range() {
        let target = strings((0..10).map(|x| format!("Item {x}")));
        let to_remove = [["Item 2", "Item 3"].map(String::from), ["Item 5", "Item 6"].map(String::from)];
        let log = removals(&target);

        target.remove_all(to_remove.concat());

        assert_eq!(
            *log.borrow(),
            vec![
                (NotifyCollectionChangedAction::Remove, 5, to_remove[1].to_vec()),
                (NotifyCollectionChangedAction::Remove, 2, to_remove[0].to_vec()),
            ]
        );
    }

    #[test]
    fn remove_all_should_send_multiple_notifications_for_sequential_range_with_nonsequential_duplicate_source_items() {
        let items: Vec<String> = (0..10).map(|x| format!("Item {x}")).collect();
        let target = strings(items.iter().chain(&items).cloned());
        let to_remove = ["Item 5", "Item 6", "Item 7"].map(String::from);
        let log = removals(&target);

        target.remove_all(to_remove.clone());

        assert_eq!(
            *log.borrow(),
            vec![
                (NotifyCollectionChangedAction::Remove, 15, to_remove.to_vec()),
                (NotifyCollectionChangedAction::Remove, 5, to_remove.to_vec()),
            ]
        );
    }

    #[test]
    fn remove_all_should_not_send_notification_for_items_not_present() {
        let target = strings((0..10).map(|x| format!("Item {x}")));
        let to_remove = ["Item 5", "Item 6", "Item 7", "Not present"].map(String::from);
        let log = removals(&target);

        target.remove_all(to_remove.clone());

        assert_eq!(*log.borrow(), vec![(NotifyCollectionChangedAction::Remove, 5, to_remove[..3].to_vec())]);
    }

    #[test]
    fn remove_all_should_handle_empty_list() {
        let target = FerroList::<String>::new();
        let to_remove = ["Item 5", "Item 6", "Item 7"].map(String::from);
        let log = removals(&target);

        target.remove_all(to_remove);

        assert!(log.borrow().is_empty());
    }

    /// Not from upstream: typed and untyped handlers run in subscription
    /// order, as the handlers of the single event of the original.
    #[test]
    fn typed_and_untyped_handlers_run_in_subscription_order() {
        let target = FerroList::from_items([1]);
        let log = Rc::new(RefCell::new(Vec::new()));
        let (a, b, c) = (log.clone(), log.clone(), log.clone());
        target.collection_changed().add(Rc::new(move |_: &CollectionChange| a.borrow_mut().push("untyped 1")));
        target.add_collection_changed(Rc::new(move |_: &NotifyCollectionChangedEventArgs<'_, i32>| b.borrow_mut().push("typed")));
        target.collection_changed().add(Rc::new(move |_: &CollectionChange| c.borrow_mut().push("untyped 2")));

        target.add(2);

        assert_eq!(*log.borrow(), ["untyped 1", "typed", "untyped 2"]);
    }

    #[test]
    fn can_modify_list_while_enumerating_snapshot() {
        let target = FerroList::from_items([1, 2, 3]);
        let mut seen = Vec::new();
        target.for_each(|i| {
            seen.push(*i);
            target.remove(i);
        });
        assert_eq!(seen, vec![1, 2, 3]);
        assert!(target.is_empty());
    }
}
