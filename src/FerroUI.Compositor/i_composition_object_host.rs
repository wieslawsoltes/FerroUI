//! The seam between the generated property blocks of composition objects
//! and the hand-written classes that embed them.

use super::animations::{AnimationInstanceFactory, ICompositionAnimation, ICompositionAnimationBase};
use super::expressions::ExpressionVariant;
use super::server::{CompositionProperty, ServerObjectId};
use super::transport::{BatchStreamWriter, IRegisterForSerialization};
use std::any::Any;
use ferroui_system::cell::RefCell;
use std::rc::Rc;

/// A UI-thread composition object as other composition objects refer to
/// it: something with a server-side counterpart.
pub trait ICompositionObject: 'static {
    /// The id of the server-side counterpart of the object.
    fn server(&self) -> ServerObjectId;

    fn as_any(&self) -> &dyn Any;

    fn into_any_rc(self: Rc<Self>) -> Rc<dyn Any>;
}

/// The animation instances created on the UI thread (as their factories)
/// that have not been sent to the server yet, by the property they animate.
#[derive(Default)]
pub struct PendingAnimations {
    items: RefCell<Vec<(i32, AnimationInstanceFactory)>>,
}

impl PendingAnimations {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn count(&self) -> usize {
        self.items.borrow().len()
    }

    /// Drops the pending animation of a property. Returns whether there
    /// was one.
    #[inline(never)]
    pub fn remove(&self, property: &CompositionProperty) -> bool {
        !self.items.borrow().is_empty() && self.get_and_remove(property).is_some()
    }

    /// Moves the pending animation of a property into a batch.
    #[inline(never)]
    pub(crate) fn write(&self, property: &CompositionProperty, writer: &mut BatchStreamWriter<'_>) {
        writer.write_value(self.get_and_remove(property));
    }

    /// Sets the pending animation of a property, replacing the previous
    /// one.
    pub fn set(&self, property: &CompositionProperty, animation: AnimationInstanceFactory) {
        let mut items = self.items.borrow_mut();
        match items.iter_mut().find(|(id, _)| *id == property.id()) {
            Some(entry) => entry.1 = animation,
            None => items.push((property.id(), animation)),
        }
    }

    /// Takes the pending animation of a property.
    pub fn get_and_remove(&self, property: &CompositionProperty) -> Option<AnimationInstanceFactory> {
        let mut items = self.items.borrow_mut();
        let index = items.iter().position(|(id, _)| *id == property.id())?;
        Some(items.remove(index).1)
    }
}

/// What a generated client property block needs from the composition
/// object that embeds it (the members of upstream `CompositionObject` the
/// generated code uses).
pub trait ICompositionObjectHost: IRegisterForSerialization {
    /// The id of the server-side counterpart of the object.
    fn server(&self) -> ServerObjectId;

    /// The animations waiting to be sent with the next batch.
    fn pending_animations(&self) -> &PendingAnimations;

    /// The implicit animation attached to a property of the object, if
    /// there is one (`ImplicitAnimations?.TryGetValue(name)`).
    fn implicit_animation(&self, property_name: &str) -> Option<Rc<dyn ICompositionAnimationBase>>;

    /// Starts an animation or an animation group triggered by the change
    /// of property `target` to `final_value`. Returns whether one of the
    /// animations targets that property.
    fn start_animation_group(
        &self,
        grp: &Rc<dyn ICompositionAnimationBase>,
        target: &str,
        final_value: ExpressionVariant,
    ) -> bool;
}

/// Prepares the animation of the property `name`, when it is one of `properties`: those a class animates, each with its flag.
/// Returns the flag of the property, which the class sets.
///
/// One function for all classes, as are the next and [`PendingAnimations::write`] (docs/binary-size.md, section 4.40).
#[inline(never)]
pub(crate) fn start_property_animation(
    host: &dyn ICompositionObjectHost,
    properties: &[(&'static CompositionProperty, u64)],
    name: &str,
    animation: &dyn ICompositionAnimation,
    final_value: Option<ExpressionVariant>,
) -> Option<u64> {
    let &(property, flag) = properties.iter().find(|(property, _)| property.name() == name)?;
    let server = animation.create_instance(host.server(), final_value);
    host.pending_animations().set(property, server);
    Some(flag)
}

/// Starts the implicit animation of a property that was just set to `value`.
#[cold]
#[optimize(size)]
#[inline(never)]
pub(crate) fn start_implicit_animation(
    host: &dyn ICompositionObjectHost,
    implicit: &Rc<dyn ICompositionAnimationBase>,
    property: &'static CompositionProperty,
    value: ExpressionVariant,
) {
    if let Some(animation) = implicit.as_composition_animation() {
        host.pending_animations().set(property, animation.create_instance(host.server(), Some(value)));
    }
    // Animation is triggered by the current field, but does not necessary affects it
    host.start_animation_group(implicit, property.name(), value);
}
