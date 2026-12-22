//! The value of a setter that looks up a resource, kept by the element itself.
//!
//! The original makes an expression for each element and such setter, which listens to the resources and the theme
//! variant of the element on its own. Here the element keeps the value it found ([`ResourceEntry`]), and the element
//! tells its store when its resources or its theme variant change (`ValueStore::style_resources_changed`): each value is
//! looked up again, and one that is another value is told as the expression would tell it.

use super::IValueEntry;
use crate::controls::ResourcesChangedEventArgs;
use crate::data::core::ValueTypes;
use crate::data::{BindingBase, BindingPriority, ResourceFound};
use crate::{BoxedValue, FerroObject, FerroProperty, StyledElement, WeakRef};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[cfg(feature = "language-binding")]
use crate::controls::shared_lookups::resolve_beside as resolve;

#[cfg(not(feature = "language-binding"))]
fn resolve(binding: &Rc<dyn BindingBase>, element: &StyledElement, property: &'static FerroProperty, found: &mut ResourceFound) -> Option<Option<BoxedValue>> {
    (**binding).resolve_resource(element, property, found)
}

/// The value a setter of a resource gives an element.
pub(crate) struct ResourceEntry {
    property: &'static FerroProperty,
    binding: Rc<dyn BindingBase>,
    priority: BindingPriority,
    /// What the expression would have published: the resource converted for the property, or the unset value.
    value: RefCell<Option<BoxedValue>>,
    /// The number of the last change of resources when the value was looked up.
    looked_up_at: Cell<i32>,
    /// Where the resource was found, asked first when the theme variant changes.
    found: RefCell<ResourceFound>,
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
        let mut found = ResourceFound::default();
        let value = resolve(binding, element, property, &mut found)?;
        Some(Rc::new(Self {
            property,
            binding: binding.clone(),
            priority,
            value: RefCell::new(value),
            looked_up_at: Cell::new(looked_up_at),
            found: RefCell::new(found),
            owner: element.to_weak(),
        }))
    }

    /// The number of the last change of resources when the value was looked up.
    pub(crate) fn looked_up_at(&self) -> i32 {
        self.looked_up_at.get()
    }

    /// Looks the resource up again after a change of the resources (`resources`) or of the theme variant; tells the
    /// element where the value is another one. As the expression of the original: a change of the resources forgets
    /// where the resource was found, and a resource that is the same for every theme variant there is not looked up for
    /// another one.
    pub(crate) fn look_up(self: &Rc<Self>, element: &StyledElement, resources: bool) {
        let mut found = self.found.borrow().clone();
        if resources {
            found = ResourceFound::default();
        } else if found.host.is_some() && found.theme_invariant {
            return;
        }
        self.looked_up_at.set(ResourcesChangedEventArgs::last_sequence_number());
        let value = resolve(&self.binding, element, self.property, &mut found);
        *self.found.borrow_mut() = found;
        let Some(value) = value else { return };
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
