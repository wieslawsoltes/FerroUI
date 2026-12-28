use super::BatchStreamWriter;
use crate::ICompositionObject;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

/// The owner of a list: registers itself for serialization when the list
/// changes.
pub trait IRegisterForSerialization {
    fn register_for_serialization(&self);
}

/// A helper used from generated UI-thread-side collections of composition
/// objects.
///
/// The owner is passed to each mutating member instead of being held.
///
/// The server is told the part of the list that is another one, not the list (docs/porting/desktop-performance.md, section
/// 9.230).
pub struct ServerListProxyHelper<TClient: ICompositionObject + ?Sized> {
    /// How many items at the start of the list, and how many at its end, are those the server has there: [`SAME`] when all of it is the list of the
    /// server. Together they are never more than either list has.
    kept: Cell<(u32, u32)>,
    list: RefCell<Vec<Rc<TClient>>>,
}

/// Nothing of the list is another one than the server has.
const SAME: (u32, u32) = (u32::MAX, u32::MAX);

/// Items for a range of a list.
pub(crate) type ListEdit<T> = (Range<usize>, Vec<Rc<T>>);

impl<TClient: ICompositionObject + ?Sized> Default for ServerListProxyHelper<TClient> {
    fn default() -> Self {
        Self::new()
    }
}

impl<TClient: ICompositionObject + ?Sized> ServerListProxyHelper<TClient> {
    pub fn new() -> Self {
        Self { kept: Cell::new(SAME), list: RefCell::new(Vec::new()) }
    }

    /// The items `range` of the list of `count` are others from now on, or as many others.
    fn note(&self, parent: &dyn IRegisterForSerialization, range: Range<usize>, count: usize) {
        let (first, last) = self.kept.get();
        self.kept.set((first.min(range.start as u32), last.min((count - range.end) as u32)));
        parent.register_for_serialization();
    }

    /// A snapshot of the items, for enumeration.
    pub fn items(&self) -> Vec<Rc<TClient>> {
        self.list.borrow().clone()
    }

    pub fn add(&self, parent: &dyn IRegisterForSerialization, item: Rc<TClient>) {
        let count = self.list.borrow().len();
        self.insert(parent, count, item)
    }

    pub fn clear(&self, parent: &dyn IRegisterForSerialization) {
        let count = self.count();
        self.list.borrow_mut().clear();
        self.note(parent, 0..count, count);
    }

    pub fn contains(&self, item: &Rc<TClient>) -> bool {
        self.index_of(item).is_some()
    }

    /// Copies the items into `array`, starting at `array_index`. Panics if
    /// they do not fit.
    pub fn copy_to(&self, array: &mut [Option<Rc<TClient>>], array_index: usize) {
        for (offset, item) in self.list.borrow().iter().enumerate() {
            array[array_index + offset] = Some(item.clone());
        }
    }

    pub fn remove(&self, parent: &dyn IRegisterForSerialization, item: &Rc<TClient>) -> bool {
        let Some(idx) = self.index_of(item) else { return false };
        self.remove_at(parent, idx);
        true
    }

    pub fn count(&self) -> usize {
        self.list.borrow().len()
    }

    pub fn is_read_only(&self) -> bool {
        false
    }

    /// The index of an item, compared by reference.
    pub fn index_of(&self, item: &Rc<TClient>) -> Option<usize> {
        self.index_from(0, item)
    }

    /// The index of an item that is the one at `from` or after it.
    pub fn index_from(&self, from: usize, item: &Rc<TClient>) -> Option<usize> {
        let list = self.list.borrow();
        let is_it = |other: &Rc<TClient>| std::ptr::addr_eq(Rc::as_ptr(other), Rc::as_ptr(item));
        list.get(from..)?.iter().position(is_it).map(|index| from + index)
    }

    /// Panics if `index` is greater than the count.
    pub fn insert(&self, parent: &dyn IRegisterForSerialization, index: usize, item: Rc<TClient>) {
        let count = self.count();
        self.list.borrow_mut().insert(index, item);
        self.note(parent, index..index, count);
    }

    /// Panics if `index` is out of range.
    pub fn remove_at(&self, parent: &dyn IRegisterForSerialization, index: usize) {
        let count = self.count();
        drop(self.list.borrow_mut().remove(index));
        self.note(parent, index..index + 1, count);
    }

    /// Panics if `index` is out of range.
    pub fn get(&self, index: usize) -> Rc<TClient> {
        self.list.borrow()[index].clone()
    }

    /// Panics if `index` is out of range.
    pub fn set(&self, parent: &dyn IRegisterForSerialization, index: usize, value: Rc<TClient>) {
        drop(std::mem::replace(&mut self.list.borrow_mut()[index], value));
        self.note(parent, index..index + 1, self.count());
    }

    /// The part of the list that is another one where the list is to be `items`, with what comes there. `None` where they are the items there are, in this
    /// order: no list is made then.
    pub fn what_differs(&self, items: impl IntoIterator<Item = Rc<TClient>>) -> Option<ListEdit<TClient>> {
        let list = self.list.borrow();
        let is_same = |one: &Rc<TClient>, other: &Rc<TClient>| std::ptr::addr_eq(Rc::as_ptr(one), Rc::as_ptr(other));
        let mut items = items.into_iter();
        let mut first = 0;
        let next = loop {
            match (items.next(), list.get(first)) {
                (None, None) => return None,
                (Some(item), Some(there)) if is_same(&item, there) => first += 1,
                (next, _) => break next,
            }
        };
        let mut other: Vec<Rc<TClient>> = next.into_iter().chain(items).collect();
        let last = other.iter().rev().zip(list[first..].iter().rev()).take_while(|(item, there)| is_same(item, there)).count();
        other.truncate(other.len() - last);
        Some((first..list.len() - last, other))
    }

    /// Puts other items in place of ranges of the list, which are in its order and apart from one another. Returns the ones that were there.
    pub fn replace_ranges(&self, parent: &dyn IRegisterForSerialization, mut edits: Vec<ListEdit<TClient>>) -> Vec<Rc<TClient>> {
        let count = self.count();
        let (Some((first, _)), Some((last, _))) = (edits.first(), edits.last()) else { return Vec::new() };
        let changed = first.start..last.end;
        let mut list = self.list.borrow_mut();
        let left = if let [(range, items)] = &mut edits[..] {
            list.splice(range.clone(), items.drain(..)).collect()
        } else {
            let more = edits.iter().map(|(_, items)| items.len()).sum::<usize>();
            let mut left = Vec::with_capacity(edits.iter().map(|(range, _)| range.len()).sum());
            let mut before = std::mem::replace(&mut *list, Vec::with_capacity(count + more)).into_iter();
            let mut at = 0;
            for (range, mut items) in edits {
                list.extend(before.by_ref().take(range.start - at));
                left.extend(before.by_ref().take(range.len()));
                list.append(&mut items);
                at = range.end;
            }
            list.extend(before);
            left
        };
        drop(list);
        self.note(parent, changed, count);
        left
    }

    /// Writes how the list of the server becomes this one: how many items at its start and at its end stay, and the ones between.
    pub fn serialize(&self, writer: &mut BatchStreamWriter<'_>) {
        let kept = self.kept.replace(SAME);
        writer.write(u8::from(kept != SAME));
        if kept == SAME {
            return;
        }
        let list = self.list.borrow();
        let between = &list[kept.0 as usize..list.len() - kept.1 as usize];
        writer.write(kept.0);
        writer.write(kept.1);
        writer.write(between.len() as u32);
        #[cfg(any(test, feature = "test-probes"))]
        ITEMS_WRITTEN_FOR_TESTS.set(ITEMS_WRITTEN_FOR_TESTS.get() + between.len());
        for item in between {
            writer.write_server_object(Some(item.server()));
        }
    }
}

#[cfg(any(test, feature = "test-probes"))]
crate::ferro_thread_local! {
    /// How many items of lists were written into batches.
    #[doc(hidden)]
    pub static ITEMS_WRITTEN_FOR_TESTS: Cell<usize> = const { Cell::new(0) };
}
