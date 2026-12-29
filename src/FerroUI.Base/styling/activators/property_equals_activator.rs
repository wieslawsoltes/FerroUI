use super::{StyleActivator, StyleActivatorBase};
use crate::ferro_object::PropertyListener;
use crate::styling::ExpectedValue;
use crate::{FerroProperty, FerroPropertyChangedEventArgs, StyledElement, WeakRef};
use std::cell::Cell;
use std::num::NonZeroU64;
use std::rc::{Rc, Weak};

/// An activator which is active when a property of a control has a specific
/// value.
pub(crate) struct PropertyEqualsActivator {
    base: StyleActivatorBase,
    this: Weak<PropertyEqualsActivator>,
    control: WeakRef<StyledElement>,
    property: &'static FerroProperty,
    value: ExpectedValue,
    /// Every change of the value is told when it is there: that of a direct property is told when its class says so, an inherited one is there before the
    /// element is told, and a test of its own may look at more than the value.
    is_told: bool,
    /// The token the activator listens to the property of the control with, which is never zero.
    listener: Cell<Option<NonZeroU64>>,
}

impl PropertyEqualsActivator {
    pub fn new(control: &StyledElement, property: &'static FerroProperty, value: ExpectedValue) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            base: StyleActivatorBase::new(),
            this: this.clone(),
            control: control.to_ref().downgrade(),
            property,
            is_told: property.is_tested()
                && !property.is_direct()
                && !property.inherits()
                && property.notifying().is_none()
                && matches!(value, ExpectedValue::Value(_)),
            value,
            listener: Cell::new(None),
        })
    }
}

impl PropertyListener for PropertyEqualsActivator {
    fn told(&self, _: &FerroPropertyChangedEventArgs<'_>) {
        self.reevaluate_is_active();
    }
}

impl StyleActivator for PropertyEqualsActivator {
    fn base(&self) -> &StyleActivatorBase {
        &self.base
    }

    fn evaluate_is_active(&self) -> bool {
        self.control.upgrade().is_some_and(|control| self.value.is_match(&control, self.property))
    }

    #[inline]
    fn hears_every_change(&self) -> bool {
        self.is_told && self.listener.get().is_some() && self.control.is_alive()
    }

    fn initialize(&self) {
        // It listens to its property alone, so that a control with such a style still says of every other one that nobody hears it.
        if let Some(control) = self.control.upgrade() {
            let this: Weak<dyn PropertyListener> = self.this.clone();
            self.listener.set(NonZeroU64::new(control.add_property_listener(self.property, this)));
        }
    }

    fn deinitialize(&self) {
        if let (Some(token), Some(control)) = (self.listener.take(), self.control.upgrade()) {
            control.remove_property_changed_handler(token.get());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{IStyleActivator, IStyleActivatorSink};
    use super::*;
    use crate::layout::Layoutable;
    use crate::styling::test_support::Class1;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Sink(RefCell<Vec<bool>>);

    impl IStyleActivatorSink for Sink {
        fn on_next(&self, value: bool) {
            self.0.borrow_mut().push(value);
        }
    }

    /// The control still says of its other properties that nobody hears them, and the activator is what listens: no handler, and none when it has stopped.
    #[test]
    fn a_test_of_a_property_listens_to_that_property_alone() {
        let control = Class1::new();
        let width = Layoutable::min_width_property();
        let activator = PropertyEqualsActivator::new(&control, width, ExpectedValue::Value(Rc::new(5.0)));
        let sink = Rc::new(Sink::default());
        let weak: Weak<dyn IStyleActivatorSink> = Rc::downgrade(&sink) as Weak<dyn IStyleActivatorSink>;
        let hears = |property: &FerroProperty| control.is_listened_to(property);
        activator.subscribe(weak.clone());
        assert!(!activator.look());
        assert_eq!((hears(width), hears(Class1::double_property())), (true, false));
        assert_eq!(Rc::strong_count(&activator), 1);
        control.set_value(Class1::double_property(), 5.0);
        control.set_min_width(5.0);
        control.set_min_width(6.0);
        assert_eq!(*sink.0.borrow(), [true, false]);
        activator.unsubscribe(&weak);
        assert!(!hears(width));
        control.set_min_width(5.0);
        assert_eq!(*sink.0.borrow(), [true, false]);
    }
}
