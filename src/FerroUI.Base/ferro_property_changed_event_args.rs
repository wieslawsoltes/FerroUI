use crate::data::core::ValueTypes;
use crate::data::BindingPriority;
use crate::{BoxedValue, FerroObject, FerroProperty, PropertyChangeHandler, Ref};
use std::any::Any;

/// Provides information for a property change.
///
/// The values are borrowed for the duration of the notification; use the typed
/// accessors to copy them out.
pub struct FerroPropertyChangedEventArgs<'a> {
    sender: &'a FerroObject,
    property: &'static FerroProperty,
    old_value: Option<&'a dyn Any>,
    new_value: &'a dyn Any,
    priority: BindingPriority,
    is_effective_value_change: bool,
    is_inherited_value_change: bool,
    /// The handlers of the classes of the sender that do something with the change, and how many of them were called, where only those are
    /// (`language_binding::settle`).
    #[cfg(feature = "language-binding")]
    layers: std::cell::Cell<Option<LayersLeft>>,
}

/// The handlers that were not called yet, the next one first. They live as long as the change is told.
#[cfg(feature = "language-binding")]
#[derive(Clone, Copy)]
struct LayersLeft {
    next: *const crate::language_binding::Handler,
    count: usize,
}

impl<'a> FerroPropertyChangedEventArgs<'a> {
    pub(crate) fn new(
        sender: &'a FerroObject,
        property: &'static FerroProperty,
        old_value: Option<&'a dyn Any>,
        new_value: &'a dyn Any,
        priority: BindingPriority,
        is_effective_value_change: bool,
    ) -> Self {
        Self {
            sender,
            property,
            old_value,
            new_value,
            priority,
            is_effective_value_change,
            is_inherited_value_change: false,
            #[cfg(feature = "language-binding")]
            layers: std::cell::Cell::new(None),
        }
    }

    /// Calls the change handlers of the classes of `object`, the sender, that are in `layers`: the first one, and each next one where the one before
    /// calls that of its base class ([`next_layer`](Self::next_layer)).
    #[cfg(feature = "language-binding")]
    pub(crate) fn tell_layers(&self, object: &FerroObject, layers: &[crate::language_binding::Handler]) {
        /// Nothing is left of the layers when they were called, also where a handler panics.
        struct Called<'c>(&'c std::cell::Cell<Option<LayersLeft>>);
        impl Drop for Called<'_> {
            fn drop(&mut self) {
                self.0.set(None);
            }
        }
        self.layers.set(Some(LayersLeft { next: layers.as_ptr(), count: layers.len() }));
        let _called = Called(&self.layers);
        self.next_layer(object);
    }

    /// Calls the next handler of [`tell_layers`](Self::tell_layers), if one is left. `false` where all handlers are called, each of which calls that
    /// of its base class, and for an object that is not the sender, to which a handler gave the change.
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn next_layer(&self, object: &FerroObject) -> bool {
        let Some(left) = self.layers.get().filter(|_| std::ptr::eq(object, self.sender)) else { return false };
        if left.count != 0 {
            // SAFETY: `count` handlers are there from `next` on, for as long as `tell_layers` runs, and the cell is empty after that.
            let handler = unsafe { *left.next };
            // SAFETY: the end of the handlers at most.
            self.layers.set(Some(LayersLeft { next: unsafe { left.next.add(1) }, count: left.count - 1 }));
            handler(object, self);
        }
        true
    }

    /// The object that the property changed on.
    #[inline]
    pub fn sender(&self) -> &'a FerroObject {
        self.sender
    }

    /// The property that changed.
    #[inline]
    pub fn property(&self) -> &'static FerroProperty {
        self.property
    }

    /// Whether the change is of a property the handler of a class reacts to
    /// ([`PropertyChangeHandler::reacts_to`]): `false` lets the handler return before it
    /// compares the property with any of its own.
    ///
    /// Always `true` in a debug build, so that the comparisons of the handler run and
    /// [`is_for`](Self::is_for) can check each of them against what the class named.
    #[inline]
    pub fn reaches(&self, handler: PropertyChangeHandler) -> bool {
        cfg!(debug_assertions) || self.property.has_change_handler(handler)
    }

    /// Whether the change is of a property the handler of a class or that of one of its base classes reacts to: what [`reaches`](Self::reaches) says of
    /// all of them, asked once. Where it does not, the handler of the class need not call that of its base class either.
    ///
    /// Always `true` in a debug build, as [`reaches`](Self::reaches).
    #[inline]
    pub fn reaches_up_to(&self, handler: PropertyChangeHandler) -> bool {
        cfg!(debug_assertions) || self.property.change_handlers() & handler.bits_up_to() != 0
    }

    /// Whether the change is of `property`: the comparison of a handler that asked
    /// [`reaches`](Self::reaches) first.
    ///
    /// In a debug build a match with a property the class did not name is a failed
    /// assertion: a release build would not have come as far as the comparison.
    #[inline]
    pub fn is_for(&self, handler: PropertyChangeHandler, property: &'static FerroProperty) -> bool {
        let matches = self.property == property;
        debug_assert!(
            !matches || self.property.has_change_handler(handler),
            "the handler {handler:?} reacts to {}.{}, which its class did not name with \
             PropertyChangeHandler::reacts_to",
            self.property.owner_type().name(),
            self.property.name(),
        );
        matches
    }

    /// The old value of the property, untyped. `None` when only the base
    /// value changed.
    #[inline]
    pub fn old_value(&self) -> Option<&'a dyn Any> {
        self.old_value
    }

    /// The new value of the property, untyped.
    #[inline]
    pub fn new_value(&self) -> &'a dyn Any {
        self.new_value
    }

    /// The priority of the binding that produced the value.
    #[inline]
    pub fn priority(&self) -> BindingPriority {
        self.priority
    }

    /// Whether the change represents a change to the effective value of the
    /// property (as opposed to a change of a lower-priority base value).
    #[inline]
    pub fn is_effective_value_change(&self) -> bool {
        self.is_effective_value_change
    }

    /// Whether an ancestor or inheritance-parent change produced this notification.
    /// This differs from the resulting value's priority: clearing a local value
    /// can expose an inherited value while still being an edit on this object.
    pub fn is_inherited_value_change(&self) -> bool {
        self.is_inherited_value_change
    }

    pub(crate) fn from_inheritance(mut self) -> Self {
        self.is_inherited_value_change = true;
        self
    }

    /// Gets the old value of the property. Panics if `T` is not the type of
    /// the property.
    pub fn get_old_value<T: Clone + 'static>(&self) -> Option<T> {
        self.old_value.map(|v| Self::cast::<T>(self.property, v).clone())
    }

    /// Gets the new value of the property. Panics if `T` is not the type of
    /// the property.
    pub fn get_new_value<T: Clone + 'static>(&self) -> T {
        Self::cast::<T>(self.property, self.new_value).clone()
    }

    /// Gets the old and new values of the property. Panics if `T` is not the
    /// type of the property or if there is no old value.
    pub fn get_old_and_new_value<T: Clone + 'static>(&self) -> (T, T) {
        (ferroui_system::expected!(self.get_old_value::<T>(), "change has no old value"), self.get_new_value::<T>())
    }

    /// The change held by value: the form a handler receives that cannot
    /// borrow the values (a handler attached from markup).
    pub fn to_owned_args(&self) -> OwnedFerroPropertyChangedEventArgs {
        let routes = self.property.routes();
        OwnedFerroPropertyChangedEventArgs {
            sender: self.sender.to_ref(),
            property: self.property,
            old_value: self.old_value.and_then(|value| routes.route_box_value(value)).and_then(untyped),
            new_value: routes.route_box_value(self.new_value).and_then(untyped),
            priority: self.priority,
            is_effective_value_change: self.is_effective_value_change,
            is_inherited_value_change: self.is_inherited_value_change,
        }
    }

    fn cast<'v, T: 'static>(property: &FerroProperty, value: &'v dyn Any) -> &'v T {
        match value.downcast_ref::<T>() {
            Some(value) => value,
            None => not_of_type(property, crate::type_names::type_name::<T>()),
        }
    }
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn not_of_type(property: &FerroProperty, asked: &str) -> ! {
    panic!("property '{}' is of type {}, not {asked}", property.name(), property.property_type_name())
}

/// The untyped form of a boxed property value: null or the contents of a
/// nullable, the value itself otherwise.
fn untyped(value: BoxedValue) -> Option<BoxedValue> {
    ValueTypes::unwrapped(value)
}

/// A property change held by value
/// ([`FerroPropertyChangedEventArgs::to_owned_args`]): the object, the
/// property and copies of the values in their untyped form.
///
/// This is what the handler of the `PropertyChanged` event of an object
/// receives when it is attached from markup.
#[derive(Clone)]
pub struct OwnedFerroPropertyChangedEventArgs {
    sender: Ref<FerroObject>,
    property: &'static FerroProperty,
    old_value: Option<BoxedValue>,
    new_value: Option<BoxedValue>,
    priority: BindingPriority,
    is_effective_value_change: bool,
    is_inherited_value_change: bool,
}

impl OwnedFerroPropertyChangedEventArgs {
    /// The object that the property changed on.
    pub fn sender(&self) -> Ref<FerroObject> {
        self.sender.clone()
    }

    /// The property that changed.
    pub fn property(&self) -> &'static FerroProperty {
        self.property
    }

    /// The old value of the property. Null when only the base value changed.
    pub fn old_value(&self) -> Option<BoxedValue> {
        self.old_value.clone()
    }

    /// The new value of the property.
    pub fn new_value(&self) -> Option<BoxedValue> {
        self.new_value.clone()
    }

    /// The priority of the binding that produced the value.
    pub fn priority(&self) -> BindingPriority {
        self.priority
    }

    /// Whether the change represents a change to the effective value of the
    /// property (as opposed to a change of a lower-priority base value).
    pub fn is_effective_value_change(&self) -> bool {
        self.is_effective_value_change
    }

    /// Whether an ancestor or inheritance-parent change produced this notification.
    pub fn is_inherited_value_change(&self) -> bool {
        self.is_inherited_value_change
    }
}

impl PartialEq for OwnedFerroPropertyChangedEventArgs {
    fn eq(&self, other: &Self) -> bool {
        self.sender == other.sender
            && self.property == other.property
            && ValueTypes::identity_equals(self.old_value.as_ref(), other.old_value.as_ref())
            && ValueTypes::identity_equals(self.new_value.as_ref(), other.new_value.as_ref())
            && self.priority == other.priority
            && self.is_effective_value_change == other.is_effective_value_change
            && self.is_inherited_value_change == other.is_inherited_value_change
    }
}
