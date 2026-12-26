//! Whether a brush, a pen or a transform is used: something is drawn with it, or listens to it. A change of one that is not concerns nobody, and a language
//! binding writes its values without FerroUI, until it hears that the use begins ([`use_begins`]). The change handlers of the classes state it
//! (`binding_reactions` in [`ferro_overrides!`](crate::ferro_overrides)); in a program that is all Rust there is nothing of it.

use crate::media::{Brush, Pen, Transform};
use crate::type_system::InheritedReaction;
use crate::{FerroObject, FerroProperty};

#[cfg(test)]
crate::ferro_thread_local! {
    /// How often an object was asked whether it is used.
    pub(crate) static ASKED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Whether the change handlers of an object of one of these classes do something with a change. The three are looked for in the bases of its class, one
/// after the other: who has an element does not ask.
pub(crate) fn is_used(object: &FerroObject) -> bool {
    #[cfg(test)]
    ASKED.set(ASKED.get() + 1);
    if let Some(brush) = object.downcast_ref::<Brush>() {
        return brush.is_used();
    }
    if let Some(pen) = object.downcast_ref::<Pen>() {
        return pen.is_used();
    }
    object.downcast_ref::<Transform>().is_some_and(Transform::is_used)
}

/// [`is_used`] as the question a class states. A binding has the answer in its marks (`language_binding::watched_by`), and need not ask.
pub(crate) fn reacts(object: &FerroObject, _property: &'static FerroProperty) -> bool {
    is_used(object)
}

/// The statement for a property whose handlers do nothing with an object that is not used.
pub(crate) fn while_used(_property: &'static FerroProperty) -> InheritedReaction {
    InheritedReaction::While(reacts)
}

/// Somebody draws with an object of these classes from now on, or listens to it.
#[inline(always)]
pub(crate) fn use_begins(_object: &FerroObject) {
    #[cfg(feature = "language-binding")]
    crate::language_binding::use_begins(_object);
}
