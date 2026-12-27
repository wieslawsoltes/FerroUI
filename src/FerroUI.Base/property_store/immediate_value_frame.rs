use super::{
    AnimValue, AnimationBindingEntry, BindingEntry, BindingSource, BoxedBindingEntry, BoxedSource, FrameType, IValueEntry,
    ValueFrame, ValueFrameBase,
};
use crate::data::BindingPriority;
use crate::reactive::{IDisposable, IObservable};
use super::effective_value::box_stored;
use crate::{BoxedValue, FerroProperty, StyledProperty, StyledValue};
use std::any::Any;
use std::cell::Cell;
use std::rc::{Rc, Weak};

crate::ferro_thread_local! {
    /// One empty `ImmediateValueFrame` kept after disposal so repeated `SetValue`/`Dispose` cycles avoid reallocating.
    static RECYCLED_FRAME: Cell<Option<Rc<ImmediateValueFrame>>> = const { Cell::new(None) };
    /// One `FixedValueEntry` kept after `GivenValue::end` so repeated `SetValue`/`Dispose` cycles do zero heap allocations.
    #[cfg(feature = "language-binding")]
    static RECYCLED_ENTRY: Cell<Option<Rc<FixedValueEntry>>> = const { Cell::new(None) };
    /// Placeholder value stored in a parked `FixedValueEntry` while idle in `RECYCLED_ENTRY`.
    #[cfg(feature = "language-binding")]
    static EMPTY_BOXED: BoxedValue = Rc::new(());
}

/// Holds values with a non-local-value priority that are set directly on an
/// object, as opposed to coming from a style.
pub struct ImmediateValueFrame {
    base: ValueFrameBase,
    this: Weak<ImmediateValueFrame>,
}

impl ImmediateValueFrame {
    pub(crate) fn new(priority: BindingPriority) -> Rc<Self> {
        if let Some(frame) = RECYCLED_FRAME.with(|slot| {
            let cached = slot.take()?;
            if cached.base.priority() == priority {
                Some(cached)
            } else {
                slot.set(Some(cached));
                None
            }
        }) {
            return frame;
        }
        Rc::new_cyclic(|this| Self { base: ValueFrameBase::new(priority, FrameType::Style), this: this.clone() })
    }

    #[cfg(feature = "language-binding")]
    pub(crate) fn recycle(frame: Rc<Self>) {
        if Rc::strong_count(&frame) == 1 && Rc::weak_count(&frame) == 1 && frame.base.entry_count() == 0 && !frame.base.is_shared() {
            frame.base.reset_for_reuse();
            let _ = RECYCLED_FRAME.try_with(|slot| slot.set(Some(frame)));
        }
    }

    pub(crate) fn add_binding<T: StyledValue>(
        &self,
        property: &'static StyledProperty<T>,
        source: BindingSource<T>,
    ) -> Rc<BindingEntry<T>> {
        let owner = self.base.owner().expect("frame has no owner");
        let frame: Rc<dyn ValueFrame> = self.this.upgrade().expect("frame is alive");
        let entry = BindingEntry::new(&owner, Rc::downgrade(&frame), property, source);
        self.base.add(entry.clone());
        entry
    }

    pub(crate) fn add_boxed_binding(
        &self,
        property: &'static FerroProperty,
        source: BoxedSource,
    ) -> Rc<BoxedBindingEntry> {
        let owner = self.base.owner().expect("frame has no owner");
        let frame: Rc<dyn ValueFrame> = self.this.upgrade().expect("frame is alive");
        let entry = BoxedBindingEntry::new(&owner, Rc::downgrade(&frame), property, source);
        self.base.add(entry.clone());
        entry
    }

    pub(crate) fn add_animation_binding(
        &self,
        property: &'static FerroProperty,
        source: Rc<dyn IObservable<AnimValue>>,
    ) -> Rc<AnimationBindingEntry> {
        let owner = self.base.owner().expect("frame has no owner");
        let frame: Rc<dyn ValueFrame> = self.this.upgrade().expect("frame is alive");
        let entry = AnimationBindingEntry::new(&owner, Rc::downgrade(&frame), property, source);
        self.base.add(entry.clone());
        entry
    }

    /// An entry of the frame for a value of `property`, as the store keeps it (`S` is the storage type of the value
    /// type of the property), which [`add_entry`](Self::add_entry) puts in.
    pub(crate) fn new_value<S: StyledValue>(
        &self,
        property: &'static FerroProperty,
        value: S,
    ) -> Rc<ImmediateValueEntry<S>> {
        Rc::new(ImmediateValueEntry { owner: self.this.clone(), property, value })
    }

    /// Puts in an entry made by [`new_value`](Self::new_value).
    pub(crate) fn add_entry(&self, entry: Rc<dyn IValueEntry>) {
        self.base.add(entry);
    }

    /// Adds a value of `property`, as the store keeps it.
    #[cfg(test)]
    pub(crate) fn add_value<S: StyledValue>(
        &self,
        property: &'static FerroProperty,
        value: S,
    ) -> Rc<ImmediateValueEntry<S>> {
        let entry = self.new_value(property, value);
        self.add_entry(entry.clone());
        entry
    }

    /// Adds a binding expression as an entry of the frame.
    pub(crate) fn add_binding_expression(&self, source: Rc<dyn crate::data::BindingExpressionBase>) {
        let entry: Rc<dyn IValueEntry> = source;
        self.base.add(entry);
    }

    pub(crate) fn on_entry_disposed(&self, property: &'static FerroProperty) {
        self.base.remove(property);
        if let Some(owner) = self.base.owner() {
            let frame: Rc<dyn ValueFrame> = self.this.upgrade().expect("frame is alive");
            owner.values().on_value_entry_removed(&owner, &frame, property);
        }
    }
}

impl ValueFrame for ImmediateValueFrame {
    fn base(&self) -> &ValueFrameBase {
        &self.base
    }

    fn get_is_active(&self) -> (bool, bool) {
        (true, false)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A constant value in an [`ImmediateValueFrame`], kept as the store keeps the
/// values of the property (`T` is the storage type of its value type).
/// Disposing it removes the value.
pub(crate) struct ImmediateValueEntry<T: StyledValue> {
    owner: Weak<ImmediateValueFrame>,
    property: &'static FerroProperty,
    value: T,
}

impl<T: StyledValue> IValueEntry for ImmediateValueEntry<T> {
    fn property(&self) -> &'static FerroProperty {
        self.property
    }

    fn has_value(&self) -> bool {
        true
    }

    fn try_get_value(&self, out: &mut dyn Any) -> bool {
        match out.downcast_mut::<Option<T>>() {
            Some(out) => {
                *out = Some(self.value.clone());
                true
            }
            None => false,
        }
    }

    fn get_value_boxed(&self) -> Option<BoxedValue> {
        Some(box_stored(self.property, &self.value))
    }

    fn unsubscribe(&self) {}
}

impl<T: StyledValue> IDisposable for ImmediateValueEntry<T> {
    fn dispose(&self) {
        if let Some(owner) = self.owner.upgrade() {
            owner.on_entry_disposed(self.property);
        }
    }
}

/// A value as an entry that nobody has a handle to: one that a template gives a part of a control, made when something asks
/// for the entries of the part (`value_store::template_part`).
pub(crate) struct FixedValueEntry {
    pub property: &'static FerroProperty,
    /// Of the value type of the property.
    pub value: BoxedValue,
}

#[cfg(feature = "language-binding")]
impl FixedValueEntry {
    pub(crate) fn new_recycled(property: &'static FerroProperty, value: BoxedValue) -> Rc<Self> {
        if let Some(mut entry) = RECYCLED_ENTRY.with(Cell::take) {
            if let Some(inner) = Rc::get_mut(&mut entry) {
                inner.property = property;
                inner.value = value;
                return entry;
            }
        }
        Rc::new(Self { property, value })
    }

    pub(crate) fn recycle(mut entry: Rc<Self>, property: &'static FerroProperty) -> Option<BoxedValue> {
        if Rc::strong_count(&entry) == 1 && Rc::weak_count(&entry) == 0 {
            if let Some(inner) = Rc::get_mut(&mut entry) {
                let value = std::mem::replace(&mut inner.value, EMPTY_BOXED.with(Rc::clone));
                inner.property = property;
                let _ = RECYCLED_ENTRY.try_with(|slot| slot.set(Some(entry)));
                return Some(value);
            }
        }
        Rc::try_unwrap(entry).ok().map(|entry| entry.value)
    }
}

impl IValueEntry for FixedValueEntry {
    fn property(&self) -> &'static FerroProperty {
        self.property
    }

    fn has_value(&self) -> bool {
        true
    }

    fn try_get_value(&self, out: &mut dyn Any) -> bool {
        self.property.styled_codec().copy_value((*self.value).as_any(), out)
    }

    fn get_value_boxed(&self) -> Option<BoxedValue> {
        Some(self.value.clone())
    }

    fn unsubscribe(&self) {}
}
