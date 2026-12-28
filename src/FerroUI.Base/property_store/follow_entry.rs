//! Properties of one object that have the values of another.
//!
//! What a control takes from the one around it (a scroll bar from its scroll viewer) are several properties of one source
//! at one priority. As bindings each has an observable, an observer, an entry, a subscription and a handler of its own.
//! Here each has an entry in the value store, which says what the entry of a binding says at the same moments, and all of
//! them have one place among those that hear the source.

use super::{IValueEntry, ImmediateValueFrame, ValueFrame, ValueStore};
use crate::data::BindingPriority;
use crate::reactive::IDisposable;
use crate::{BoxedValue, FerroObject, FerroProperty, WeakRef};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// A property that has the value of one of another object.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct FollowRow {
    pub property: &'static FerroProperty,
    /// The property of the source whose changes count.
    pub source: &'static FerroProperty,
    /// What the target takes from the source, of the value type of `property`: called with the target and the source. None
    /// for the value of `source` itself.
    pub read: Option<fn(&FerroObject, &FerroObject) -> BoxedValue>,
}

/// The entry of one row in the value store of the target.
pub(crate) struct FollowEntry {
    this: Weak<FollowEntry>,
    row: FollowRow,
    frame: Weak<dyn ValueFrame>,
    source: WeakRef<FerroObject>,
    value: RefCell<Option<BoxedValue>>,
    /// Whether it takes the changes of the source, as an entry whose binding has subscribed.
    is_on: Cell<bool>,
}

impl FollowEntry {
    /// Takes the value of the source now, and tells it where it `publishes`.
    fn take(self: &Rc<Self>, publishes: bool) {
        let Some(frame) = self.frame.upgrade() else { return };
        let (Some(owner), Some(source)) = (frame.base().owner(), self.source.upgrade()) else { return };
        let mut value = match self.row.read {
            Some(read) => read(&owner, &source),
            None => source.values().shared_value(&source, self.row.source),
        };
        if !self.row.property.is_valid_value((*value).as_any()) {
            value = super::shared_boxes::default_value(self.row.property, owner.get_type());
        }
        if self.value.borrow().as_ref().is_some_and(|known| known.value_eq(&*value)) {
            return;
        }
        let before = self.value.replace(Some(value));
        drop(before);
        if publishes {
            let entry: Rc<dyn IValueEntry> = self.clone();
            owner.values().on_binding_value_changed(&owner, &entry, frame.base().priority());
        }
    }

    fn start(self: &Rc<Self>) {
        if !self.is_on.replace(true) {
            self.take(true);
        }
    }

    /// The store asks before the entry has a say: it takes the value without telling it.
    fn start_quietly(&self) {
        if !self.is_on.get() {
            if let Some(this) = self.this.upgrade() {
                self.is_on.set(true);
                this.take(false);
            }
        }
    }

    fn dispose(&self) {
        self.is_on.set(false);
        if let Some(frame) = self.frame.upgrade() {
            frame.on_binding_completed(self.row.property);
        }
        let before = self.value.replace(None);
        drop(before);
    }
}

impl IValueEntry for FollowEntry {
    fn property(&self) -> &'static FerroProperty {
        self.row.property
    }

    fn has_value(&self) -> bool {
        self.start_quietly();
        self.value.borrow().is_some()
    }

    fn try_get_value(&self, out: &mut dyn Any) -> bool {
        self.start_quietly();
        let value = self.value.borrow().clone();
        value.is_some_and(|value| self.row.property.styled_codec().copy_value((*value).as_any(), out))
    }

    fn get_value_boxed(&self) -> Option<BoxedValue> {
        self.start_quietly();
        self.value.borrow().clone()
    }

    fn unsubscribe(&self) {
        self.is_on.set(false);
    }
}

/// The rows of one target that follow one source, until it is disposed or dropped.
pub(crate) struct Followed {
    source: WeakRef<FerroObject>,
    /// The subscription at the source for all rows, each of which has a token: they follow each other.
    first: Cell<u64>,
    /// The properties of the source, one for each row.
    sources: Box<[u32]>,
    /// The entries, each with the property of the source whose changes it takes. One that takes those of several properties is there for each of them.
    entries: RefCell<Vec<(u32, Rc<FollowEntry>)>>,
}

impl Followed {
    pub fn sources(&self) -> &[u32] {
        &self.sources
    }

    fn stop_listening(&self) {
        if let (Some(source), first @ 1..) = (self.source.upgrade(), self.first.take()) {
            source.remove_property_changed_handlers(first, self.sources.len() as u32);
        }
    }

    pub fn source_changed(&self, property: &FerroProperty) {
        let mut next = 0;
        loop {
            // Whoever hears of a value may end all of this.
            let entry = {
                let entries = self.entries.borrow();
                let found = entries.iter().enumerate().skip(next).find(|(_, (source, _))| *source == property.id());
                found.map(|(at, (_, entry))| (at, entry.clone()))
            };
            let Some((at, entry)) = entry else { return };
            next = at + 1;
            if entry.is_on.get() {
                entry.take(true);
            }
        }
    }
}

impl IDisposable for Followed {
    /// Ends one entry after the other, as bindings that are disposed in their order: what one tells may change the source, which the others follow
    /// until it is their turn.
    fn dispose(&self) {
        loop {
            let mut entries = self.entries.borrow_mut();
            let Some((_, entry)) = entries.first().cloned() else { break };
            entries.retain(|(_, other)| !Rc::ptr_eq(other, &entry));
            drop(entries);
            entry.dispose();
        }
        self.stop_listening();
    }
}

impl Drop for Followed {
    fn drop(&mut self) {
        self.stop_listening();
    }
}

impl ValueStore {
    /// Has properties of `owner` follow properties of `source` at a priority below that of a local value, each unless it is
    /// set already when its turn comes. The properties have no data validation.
    #[inline(never)]
    pub(crate) fn follow_unset(
        &self,
        owner: &FerroObject,
        source: &FerroObject,
        priority: BindingPriority,
        rows: &[FollowRow],
    ) -> Rc<dyn IDisposable> {
        debug_assert!(priority > BindingPriority::LocalValue);
        let followed = Rc::new(Followed {
            source: source.to_weak(),
            first: Cell::new(0),
            sources: rows.iter().map(|row| row.source.id()).collect(),
            entries: RefCell::new(Vec::with_capacity(rows.len())),
        });
        if rows.is_empty() {
            return followed;
        }
        followed.first.set(source.add_rows_that_follow(&followed));
        for row in rows {
            if self.is_set(row.property) {
                continue;
            }
            let known = self.get_direct_priority(row.property);
            let frame = self.get_or_create_immediate_value_frame(owner, row.property, priority);
            let entry = frame.add_follow_entry(*row, source.to_weak());
            followed.entries.borrow_mut().push((row.source.id(), entry.clone()));
            if known.is_none_or(|known| priority <= known) {
                entry.start();
            }
        }
        followed
    }

    /// Has a property of `owner` have what `read` makes of other properties of it, `sources`, at a priority below that of a local value.
    #[inline(never)]
    pub(crate) fn follow_own(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        sources: &[&'static FerroProperty],
        priority: BindingPriority,
        read: fn(&FerroObject, &FerroObject) -> BoxedValue,
    ) -> Rc<dyn IDisposable> {
        debug_assert!(priority > BindingPriority::LocalValue);
        let followed = Rc::new(Followed {
            source: owner.to_weak(),
            first: Cell::new(0),
            sources: sources.iter().map(|source| source.id()).collect(),
            entries: RefCell::new(Vec::with_capacity(sources.len())),
        });
        let known = self.get_direct_priority(property);
        let frame = self.get_or_create_immediate_value_frame(owner, property, priority);
        let entry = frame.add_follow_entry(FollowRow { property, source: sources[0], read: Some(read) }, owner.to_weak());
        followed.entries.borrow_mut().extend(sources.iter().map(|source| (source.id(), entry.clone())));
        followed.first.set(owner.add_rows_that_follow(&followed));
        if known.is_none_or(|known| priority <= known) {
            entry.start();
        }
        followed
    }
}

impl ImmediateValueFrame {
    fn add_follow_entry(self: Rc<Self>, row: FollowRow, source: WeakRef<FerroObject>) -> Rc<FollowEntry> {
        let frame: Rc<dyn ValueFrame> = self;
        let entry = Rc::new_cyclic(|this| FollowEntry {
            this: this.clone(),
            row,
            frame: Rc::downgrade(&frame),
            source,
            value: RefCell::new(None),
            is_on: Cell::new(false),
        });
        frame.base().add(entry.clone());
        entry
    }
}
