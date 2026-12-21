//! The value of a setter that looks up a resource, kept by the element itself.
//!
//! The original makes an expression for each element and such setter, which listens to the resources and the theme
//! variant of the element on its own. Here the element keeps the value it found ([`ResourceEntry`]), and listens once
//! for all of them ([`ResourceListening`]): when its resources or its theme variant change, each is looked up again, and
//! one that is another value is told as the expression would tell it.

use super::IValueEntry;
use crate::controls::ResourcesChangedEventArgs;
use crate::data::core::ValueTypes;
use crate::data::{BindingBase, BindingPriority};
use crate::{BoxedValue, FerroObject, FerroProperty, StyledElement, WeakRef};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The value a setter of a resource gives an element.
pub(crate) struct ResourceEntry {
    property: &'static FerroProperty,
    binding: Rc<dyn BindingBase>,
    priority: BindingPriority,
    /// What the expression would have published: the resource converted for the property, or the unset value.
    value: RefCell<Option<BoxedValue>>,
    /// The number of the last change of resources when the value was looked up.
    looked_up_at: Cell<i32>,
    owner: WeakRef<FerroObject>,
}

impl ResourceEntry {
    /// The entry of `binding` at `element`, `None` where the binding does not resolve its resource itself.
    pub(crate) fn new(
        element: &StyledElement,
        property: &'static FerroProperty,
        binding: &Rc<dyn BindingBase>,
        priority: BindingPriority,
    ) -> Option<Rc<Self>> {
        let looked_up_at = ResourcesChangedEventArgs::last_sequence_number();
        let value = binding.resolve_resource(element, property)?;
        Some(Rc::new(Self {
            property,
            binding: binding.clone(),
            priority,
            value: RefCell::new(value),
            looked_up_at: Cell::new(looked_up_at),
            owner: element.to_weak(),
        }))
    }

    /// Looks the resource up again; tells the element where the value is another one.
    fn look_up(self: &Rc<Self>, element: &StyledElement) {
        self.looked_up_at.set(ResourcesChangedEventArgs::last_sequence_number());
        let Some(value) = self.binding.resolve_resource(element, self.property) else { return };
        let is_same = ValueTypes::identity_equals(value.as_ref(), self.value.borrow().as_ref());
        if is_same {
            return;
        }
        *self.value.borrow_mut() = value;
        let Some(owner) = self.owner.upgrade() else { return };
        let entry: Rc<dyn IValueEntry> = self.clone();
        owner.values().on_entry_changed(&owner, self.property, &entry, self.priority, true, false);
    }
}

impl IValueEntry for ResourceEntry {
    fn property(&self) -> &'static FerroProperty {
        self.property
    }

    fn has_value(&self) -> bool {
        true
    }

    fn try_get_value(&self, _out: &mut dyn Any) -> bool {
        false
    }

    /// As the expression gives it: the default value of the property where the resource is not there.
    fn get_value_boxed(&self) -> Option<BoxedValue> {
        let value = self.value.borrow().clone();
        if value.as_ref().is_some_and(|v| v.is::<crate::UnsetValueType>()) {
            let owner = self.owner.upgrade()?;
            return Some(self.property.routes().route_get_default_value(owner.get_type()));
        }
        value
    }

    fn unsubscribe(&self) {}
}

/// The resources and the theme variant of an element, listened to once for all its resource entries.
pub(crate) struct ResourceListening {
    element: WeakRef<StyledElement>,
    entries: RefCell<Vec<Weak<ResourceEntry>>>,
    tokens: Cell<(u64, u64)>,
}

impl ResourceListening {
    pub(crate) fn new(element: &StyledElement) -> Rc<Self> {
        let listening = Rc::new(Self { element: element.to_ref().downgrade(), entries: RefCell::default(), tokens: Cell::new((0, 0)) });
        let weak = Rc::downgrade(&listening);
        let resources = element.add_resources_changed_handler(Rc::new(move |e: &ResourcesChangedEventArgs| {
            if let Some(listening) = weak.upgrade() {
                listening.changed(Some(e));
            }
        }));
        let weak = Rc::downgrade(&listening);
        let variant = element.add_actual_theme_variant_changed_handler(Rc::new(move || {
            if let Some(listening) = weak.upgrade() {
                listening.changed(None);
            }
        }));
        listening.tokens.set((resources, variant));
        listening
    }

    pub(crate) fn add(&self, entry: &Rc<ResourceEntry>) {
        let mut entries = self.entries.borrow_mut();
        entries.retain(|known| known.strong_count() > 0);
        entries.push(Rc::downgrade(entry));
    }

    /// The resources (`Some`) or the theme variant changed: each entry looks its resource up again, unless it did after
    /// the change was made (an element attached to a tree is told after the styles it gets there have looked up).
    fn changed(&self, resources: Option<&ResourcesChangedEventArgs>) {
        let Some(element) = self.element.upgrade() else { return };
        let entries: smallvec::SmallVec<[Rc<ResourceEntry>; 4]> = self.entries.borrow().iter().filter_map(Weak::upgrade).collect();
        for entry in entries {
            if resources.is_none_or(|e| e.is_newer_than(entry.looked_up_at.get())) {
                entry.look_up(&element);
            }
        }
    }
}

impl Drop for ResourceListening {
    fn drop(&mut self) {
        let (resources, variant) = self.tokens.get();
        if let Some(element) = self.element.upgrade() {
            element.remove_resources_changed_handler(resources);
            element.remove_actual_theme_variant_changed_handler(variant);
        }
    }
}
