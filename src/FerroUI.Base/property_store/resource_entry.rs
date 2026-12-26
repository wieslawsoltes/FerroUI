//! The value of a setter that looks up a resource, kept by the element itself.
//!
//! The original makes an expression for each element and such setter, which listens to the resources and the theme
//! variant of the element on its own. Here the element keeps the value it found ([`ResourceEntry`]), and the element
//! tells its store when its resources or its theme variant change (`ValueStore::style_resources_changed`): each value is
//! looked up again, and one that is another value is told as the expression would tell it. With a language binding elements
//! share what they find (`styling::engine::found`), and only those with resources of their own in great numbers do this.

use super::IValueEntry;
use crate::controls::{ResourcesChangedEventArgs, WeakResourceHost};
use crate::data::core::ValueTypes;
use crate::data::{BindingBase, BindingPriority, ResourceFound};
use crate::styling::ThemeVariant;
use crate::utilities::OptionCell;
use crate::{BoxedValue, FerroProperty, StyledElement, UnsetValueType};
use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

/// The value a setter of a resource gives an element.
pub(crate) struct ResourceEntry {
    property: &'static FerroProperty,
    binding: Rc<dyn BindingBase>,
    /// The resource converted for the property, or the default value of the property where it is not there.
    value: OptionCell<BoxedValue>,
    /// Where the resource was found, asked first when the theme variant changes, and whether it is the same for each.
    host: OptionCell<WeakResourceHost>,
    /// The number of the last change of resources when the value was looked up.
    looked_up_at: Cell<i32>,
    /// When it began to give the element its value, as a number that grows; 0 while it gives none. The expression of the original begins to listen then. With
    /// a language binding the setters go by when their entries were made, as elements that share what they find do (`styling::engine::found::History`).
    #[cfg(not(feature = "language-binding"))]
    began: Cell<u32>,
    priority: BindingPriority,
    is_theme_invariant: Cell<bool>,
    /// The resource is not there: the expression of the original publishes the unset value.
    is_unset: Cell<Option<bool>>,
}

#[cfg(not(feature = "language-binding"))]
crate::ferro_thread_local! {
    /// The number of the last setter that began to give a value.
    static BEGAN: Cell<u32> = const { Cell::new(0) };
}

// An element without a language binding has one for each setter of its theme that names a resource (docs/porting/desktop-performance.md, section 9.119).
#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<ResourceEntry>() <= 80);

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
        let value = (**binding).resolve_resource(element, property, &mut found)?;
        let made = Self {
            property,
            binding: binding.clone(),
            value: OptionCell::new(),
            host: OptionCell::new(),
            looked_up_at: Cell::new(looked_up_at),
            #[cfg(not(feature = "language-binding"))]
            began: Cell::new(0),
            priority,
            is_theme_invariant: Cell::new(false),
            is_unset: Cell::new(None),
        };
        made.set_found(found);
        made.set_value(element, value);
        Some(Rc::new(made))
    }

    /// The entry of a setter that gave the element `value` before: it is looked up with the next change of the resources.
    #[cfg(feature = "language-binding")]
    pub(crate) fn with_value(property: &'static FerroProperty, binding: Rc<dyn BindingBase>, priority: BindingPriority, value: BoxedValue) -> Rc<Self> {
        Rc::new(Self {
            property,
            binding,
            value: { let cell = OptionCell::new(); cell.set(Some(value)); cell },
            host: OptionCell::new(),
            looked_up_at: Cell::new(ResourcesChangedEventArgs::last_sequence_number().wrapping_sub(1)),
            priority,
            is_theme_invariant: Cell::new(false),
            is_unset: Cell::new(None),
        })
    }

    fn set_found(&self, found: ResourceFound) {
        self.is_theme_invariant.set(found.theme_invariant);
        self.host.set(found.host);
    }

    fn set_value(&self, element: &StyledElement, value: Option<BoxedValue>) {
        let is_unset = value.as_ref().is_some_and(|value| value.is::<UnsetValueType>());
        self.is_unset.set(Some(is_unset));
        self.value.set(if is_unset { Some(self.property.routes().route_get_default_value(element.get_type())) } else { value });
    }

    /// Whether the resource stays what it is until resources change: it was found, and is the same for every theme variant there.
    pub(crate) fn stays_found(&self) -> bool {
        self.is_theme_invariant.get() && self.host.is_some()
    }

    /// Where it is among the setters of the element that give it values, by when they began to.
    #[cfg(not(feature = "language-binding"))]
    pub(crate) fn began(&self) -> u32 {
        self.began.get()
    }

    /// The number of the last change of resources when the value was looked up.
    pub(crate) fn looked_up_at(&self) -> i32 {
        self.looked_up_at.get()
    }

    /// Looks the resource up again after a change of the resources (`resources`) or of the theme variant; tells the
    /// element where the value is another one. As the expression of the original: a change of the resources forgets
    /// where the resource was found, and a resource that is the same for every theme variant there is not looked up for
    /// another one. The expression of a setter runs while it gives its property the value, and not from when another value
    /// took its place, one of a weaker setter too: then nothing is told, and the next look finds what is there now. `theme`: the theme variant of the
    /// element. Returns whether something was told, whose handlers may have changed anything.
    pub(crate) fn look_up(self: &Rc<Self>, element: &StyledElement, resources: bool, theme: Option<&ThemeVariant>) -> bool {
        let mut found = ResourceFound { theme, ..ResourceFound::default() };
        if !resources {
            if self.stays_found() {
                return false;
            }
            (found.host, found.theme_invariant) = (self.host.get(), self.is_theme_invariant.get());
        }
        self.looked_up_at.set(ResourcesChangedEventArgs::last_sequence_number());
        let value = (*self.binding).resolve_resource(element, self.property, &mut found);
        self.set_found(found);
        let Some(value) = value else { return false };
        let is_value = |value: Option<&BoxedValue>| self.value.with(|known| ValueTypes::identity_equals(value, known));
        let is_same = match (value.as_ref().is_some_and(|value| value.is::<UnsetValueType>()), self.is_unset.get()) {
            (true, None) => is_value(Some(&self.property.routes().route_get_default_value(element.get_type()))),
            (true, Some(was_unset)) => was_unset,
            (false, was_unset) => was_unset != Some(true) && is_value(value.as_ref()),
        };
        if is_same {
            return false;
        }
        self.set_value(element, value);
        let entry: Rc<dyn IValueEntry> = self.clone();
        let is_told = element.values().is_giving(&entry);
        if is_told {
            element.values().on_entry_changed(element, self.property, &entry, self.priority, true, false);
        }
        is_told
    }
}

impl IValueEntry for ResourceEntry {
    fn property(&self) -> &'static FerroProperty {
        self.property
    }

    /// It is asked where it is about to give the value.
    fn has_value(&self) -> bool {
        #[cfg(not(feature = "language-binding"))]
        if self.began.get() == 0 {
            self.began.set(BEGAN.with(|began| {
                began.set(began.get().wrapping_add(1).max(1));
                began.get()
            }));
        }
        true
    }

    fn try_get_value(&self, _out: &mut dyn Any) -> bool {
        false
    }

    /// As the expression gives it: the default value of the property where the resource is not there.
    fn get_value_boxed(&self) -> Option<BoxedValue> {
        self.value.get()
    }

    fn unsubscribe(&self) {
        #[cfg(not(feature = "language-binding"))]
        self.began.set(0);
    }
}
