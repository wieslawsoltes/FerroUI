//! What a binding of another language has to know to write property values into the memory of an object itself
//! (docs/c-abi.md): the feature `language-binding`.
//!
//! A value store tells each change to whoever hears it. Most changes are heard by nobody but the layout or the drawing, which only
//! look at the objects later. [`effects_on`] says for which properties of an object that is so, and what they have an effect on.
//! A binding writes the values of those into the slots ([`StoreLayout`](crate::property_store::StoreLayout)) and gives the effects
//! in bulk ([`apply_effects`]), before anything looks ([`set_hooks`]).

use crate::layout::Layoutable;
use crate::type_system::ChangeHandlerLayer;
use crate::{FerroObject, FerroProperty, StyledProperty, StyledValue, TypeInfo, Upcast, Visual};
use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};

/// A change of the property makes the measure of the element invalid.
pub const MEASURE: u8 = 1;
/// It makes the arrangement invalid.
pub const ARRANGE: u8 = 2;
/// It makes the drawing invalid.
pub const RENDER: u8 = 4;
/// Every property of an object is heard: the watch of an object with a listener for all of them.
pub const ALL: u64 = u64::MAX;

static HEARING: AtomicU32 = AtomicU32::new(1);

/// The address of a number that changes whenever an answer of [`effects_on`] may: a handler of a property was added, or the
/// metadata of one changed.
pub fn hearing_version() -> &'static AtomicU32 {
    &HEARING
}

pub(crate) fn advance_hearing() {
    HEARING.fetch_add(1, Ordering::Relaxed);
}

/// The functions of a binding FerroUI calls.
#[derive(Clone, Copy)]
pub struct Hooks {
    /// An object with a record has another listener: the properties it hears now, as [`watched_by`] has them.
    pub watch: fn(&FerroObject, u64),
    /// Something is about to look at what changes have an effect on.
    pub look: fn(),
}

crate::ferro_thread_local! {
    static HOOKS: Cell<Option<Hooks>> = const { Cell::new(None) };
}

/// Sets the functions of the binding of this thread.
pub fn set_hooks(hooks: Hooks) {
    HOOKS.with(|slot| slot.set(Some(hooks)));
}

/// Tells the binding that an object hears more than before.
#[cold]
#[inline(never)]
pub(crate) fn listener_added(object: &FerroObject) {
    if object.record_number() != 0 {
        if let Some(hooks) = HOOKS.with(Cell::get) {
            (hooks.watch)(object, watched_by(object));
        }
    }
}

/// Has the binding give the effects of what it wrote.
#[inline]
pub(crate) fn look() {
    if let Some(hooks) = HOOKS.with(Cell::get) {
        (hooks.look)();
    }
}

/// The properties whose changes the object itself hears at once, by their IDs modulo 64: those its listeners were added for, and all
/// of them with a listener for every property or with transitions.
pub fn watched_by(object: &FerroObject) -> u64 {
    if starts_transitions(object) {
        return ALL;
    }
    object.listened_properties()
}

/// Whether a class of FerroUI may do something with a change of `property` on an object: with one the binding registered
/// ([`FerroProperty::mark_foreign`]) only the transitions do. A binding that hears the changes of a class itself asks this before it has
/// the class hear them.
pub fn concerns_classes(object: &FerroObject, property: &FerroProperty) -> bool {
    !property.is_foreign() || starts_transitions(object)
}

/// Whether a change of the object may start a transition.
fn starts_transitions(object: &FerroObject) -> bool {
    object.downcast_ref::<crate::animation::Animatable>().is_some_and(crate::animation::Animatable::starts_transitions)
}

/// What a change of `property` on an object of the class of `object` has an effect on ([`MEASURE`], [`ARRANGE`], [`RENDER`], none of
/// them), when that is all that happens: no coercion or inheritance, and no handler of the class or of the property that
/// does anything else. The classes `is_own` is true for are those of the binding, which answers for them itself. `None` where somebody has to
/// hear the change, or may. What the object itself hears is not part of the answer
/// ([`watched_by`]), and neither is whether FerroUI refuses some values ([`is_validated`]).
pub fn effects_on<T: StyledValue>(object: &FerroObject, property: &'static StyledProperty<T>, is_own: fn(&TypeInfo) -> bool) -> Option<u8> {
    let plain: &'static FerroProperty = property.as_property();
    if plain.is_direct() || plain.inherits() || plain.notifying().is_some() || property.has_any_coercion() {
        return None;
    }
    let class = object.get_type();
    let effects = plain.changed().effects_on(class)?;
    let mut layer = Some(class);
    while let Some(current) = layer {
        match current.change_handler_layer() {
            ChangeHandlerLayer::Absent => {}
            _ if is_own(current) => {}
            ChangeHandlerLayer::Stated(reactions) if reactions.never_reacts_to(plain) => {}
            _ => return None,
        }
        layer = current.base_type();
    }
    Some(effects)
}

/// The member of the enumeration of a property with a number, as an untyped value.
pub fn boxed_member(property: &'static FerroProperty, number: i64) -> Option<crate::BoxedValue> {
    let members = property.members()?;
    crate::ferro_property::box_enum_member(members, members.index_of(number)?)
}

/// Begins or ends the update of the data context of an object, which a binding has in a property of its own.
pub fn notify_data_context(object: &FerroObject, property: &'static FerroProperty, update_started: bool) {
    if let Some(element) = object.downcast_ref::<crate::StyledElement>() {
        element.data_context_notifying_core(property, update_started);
    }
}

/// Whether the update of the data context of an element that is running is the one of `property`.
pub fn is_updating_data_context(element: &crate::StyledElement, property: &'static FerroProperty) -> bool {
    element.is_updating_data_context(property)
}

/// Whether a property refuses some values: a binding writes only what it has checked in the same way.
pub fn is_validated<T: StyledValue>(property: &'static StyledProperty<T>) -> bool {
    property.is_validated()
}

/// The meta word of a slot that holds a value of `property`, whose values fit into a word.
pub fn slot_meta<T: StyledValue>(property: &'static StyledProperty<T>) -> Option<u16> {
    crate::property_store::word_meta::<T::Storage>(property.as_property())
}

/// Does what changes with `effects` have an effect on.
pub fn apply_effects(object: &FerroObject, effects: u8) {
    if let Some(element) = object.downcast_ref::<Layoutable>() {
        if effects & MEASURE != 0 {
            element.invalidate_measure();
        }
        if effects & ARRANGE != 0 {
            element.invalidate_arrange();
        }
    }
    if effects & RENDER != 0 {
        if let Some(visual) = object.downcast_ref::<Visual>() {
            visual.invalidate_visual();
        }
    }
}

/// Keeps the casts above honest: what is laid out is drawn.
const _: fn(&Layoutable) -> &Visual = |element| element.upcast();

#[cfg(test)]
#[path = "language_binding_tests.rs"]
mod tests;

/// The default a property has for a class, as an untyped value.
pub fn default_value(property: &FerroProperty, class: &'static crate::TypeInfo) -> crate::BoxedValue {
    property.routes().route_get_default_value(class)
}
