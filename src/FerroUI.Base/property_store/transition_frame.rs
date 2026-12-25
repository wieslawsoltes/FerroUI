//! The frame of the transitions of an element.
//!
//! An animation that a binding gives a property has an entry in the store while it lasts. The transitions of an element run again and again, each for its
//! property, so their entries stay: in a frame of their own, which counts as absent while none of them runs (`ValueFrameBase::is_idle`). A run that begins
//! or ends moves nothing in the store but the value of its property (`ValueStore::transition_begins`).

use super::{bloom_bit, entry_ptr_eq, FrameType, IValueEntry, ValueFrame, ValueFrameBase};
use crate::data::BindingPriority;
use crate::FerroProperty;
use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

pub(crate) struct TransitionFrame {
    base: ValueFrameBase,
    /// The bits of the properties it has an entry for ([`bloom_bit`]). A bit is given once: an entry for another property with the same one gets another frame.
    has: Cell<u64>,
    /// The bits of those whose transition runs.
    runs: Cell<u64>,
}

impl TransitionFrame {
    pub fn new() -> Rc<Self> {
        let base = ValueFrameBase::new(BindingPriority::Animation, FrameType::Style);
        base.set_idle(true);
        Rc::new(Self { base, has: Cell::new(0), runs: Cell::new(0) })
    }

    /// Takes the entry of a transition, where it has room for one of that property.
    pub fn takes(&self, entry: &Rc<dyn IValueEntry>) -> bool {
        let bit = bloom_bit(entry.property().id());
        let has_room = self.has.get() & bit == 0;
        if has_room {
            self.has.set(self.has.get() | bit);
            self.base.add(entry.clone());
        }
        has_room
    }

    /// Lets an entry go. Whether that was the last one.
    pub fn loses(&self, property: &FerroProperty) -> bool {
        self.set_runs(property, false);
        self.has.set(self.has.get() & !bloom_bit(property.id()));
        self.base.remove(property);
        self.has.get() == 0
    }

    pub fn has(&self, entry: &Rc<dyn IValueEntry>) -> bool {
        self.has.get() & bloom_bit(entry.property().id()) != 0 && self.base.find_entry(entry.property()).is_some_and(|own| entry_ptr_eq(&own, entry))
    }

    /// The transition of a property that it has an entry for runs from now on, or not any more. Whether it did not, or did, until now.
    pub fn set_runs(&self, property: &FerroProperty, runs: bool) -> bool {
        let (before, bit) = (self.runs.get(), bloom_bit(property.id()));
        self.runs.set(if runs { before | bit } else { before & !bit });
        self.base.set_idle(self.runs.get() == 0);
        self.runs.get() != before
    }
}

impl ValueFrame for TransitionFrame {
    fn base(&self) -> &ValueFrameBase {
        &self.base
    }

    fn get_is_active(&self) -> (bool, bool) {
        (!self.base.is_idle(), false)
    }

    /// Of a transition at rest nobody hears.
    fn has_say_in(&self, property: &FerroProperty) -> bool {
        self.runs.get() & bloom_bit(property.id()) != 0 && self.base.contains(property)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A transition of a test, which has a value while it runs.
#[cfg(test)]
pub(crate) struct Run<T: crate::StyledValue> {
    property: &'static crate::StyledProperty<T>,
    value: std::cell::RefCell<Option<T>>,
}

#[cfg(test)]
impl<T: crate::StyledValue> Run<T> {
    pub fn new(property: &'static crate::StyledProperty<T>) -> Rc<Self> {
        Rc::new(Self { property, value: std::cell::RefCell::new(None) })
    }

    pub fn begins(self: &Rc<Self>, owner: &crate::FerroObject, value: T) {
        self.value.replace(Some(value));
        owner.values().transition_begins(owner, &self.entry());
    }

    pub fn goes_on(self: &Rc<Self>, owner: &crate::FerroObject, value: T) {
        self.value.replace(Some(value));
        owner.values().on_binding_value_changed(owner, &self.entry(), BindingPriority::Animation);
    }

    pub fn ends(self: &Rc<Self>, owner: &crate::FerroObject) {
        self.value.replace(None);
        owner.values().transition_ends(owner, &self.entry());
    }

    pub fn entry(self: &Rc<Self>) -> Rc<dyn IValueEntry> {
        self.clone()
    }
}

#[cfg(test)]
impl<T: crate::StyledValue> IValueEntry for Run<T> {
    fn property(&self) -> &'static FerroProperty {
        self.property.as_property()
    }

    fn has_value(&self) -> bool {
        self.value.borrow().is_some()
    }

    fn try_get_value(&self, out: &mut dyn Any) -> bool {
        let out = out.downcast_mut::<Option<T>>().expect("a value of the type of the property is asked for");
        out.clone_from(&self.value.borrow());
        out.is_some()
    }

    fn get_value_boxed(&self) -> Option<crate::BoxedValue> {
        self.value.borrow().clone().map(|value| Rc::new(value) as crate::BoxedValue)
    }

    fn unsubscribe(&self) {}
}
