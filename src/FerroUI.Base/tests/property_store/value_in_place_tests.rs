//! A value that changes while it is the one that counts is written in its place: no other source of the property is looked at.

use super::super::Subject;
use crate::data::{BindingPriority, BindingValue};
use crate::property_store::{FixedValueEntry, FrameType, ValueFrame, ValueFrameBase};
use crate::styling::test_support::Class1;
use crate::*;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A frame that counts how often it is looked at.
struct Looked {
    base: ValueFrameBase,
    looks: Cell<u32>,
}

impl ValueFrame for Looked {
    fn base(&self) -> &ValueFrameBase {
        &self.base
    }

    fn get_is_active(&self) -> (bool, bool) {
        self.looks.set(self.looks.get() + 1);
        (true, false)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

type Source = Subject<BindingValue<f64>>;

#[test]
fn a_changed_value_is_written_in_its_place_only_where_it_is_the_one_that_counts() {
    let property = Class1::double_property();
    let element = Class1::new();
    let told: Rc<RefCell<Vec<(f64, f64, BindingPriority)>>> = Rc::default();
    let tells = told.clone();
    let subscription = element.property_changed_for(property.id(), move |change| {
        let (old, new) = change.get_old_and_new_value::<f64>();
        tells.borrow_mut().push((old, new, change.priority()));
    });
    element.set_value(property, 1.0);
    let (lower, upper): (Source, Source) = (Subject::new(), Subject::new());
    let first = element.bind_value(property, lower.observable(), BindingPriority::Animation);
    let second = element.bind_value(property, upper.observable(), BindingPriority::Animation);
    lower.on_next(BindingValue::new(10.0));
    lower.on_next(BindingValue::new(11.0));
    upper.on_next(BindingValue::new(20.0));
    upper.on_next(BindingValue::new(21.0));
    // Not the value that counts.
    lower.on_next(BindingValue::new(12.0));
    element.set_value(property, 2.0);
    upper.on_next(BindingValue::new(22.0));
    assert_eq!(element.get_base_value(property), Some(2.0));
    upper.on_next(BindingValue::unset());
    lower.on_next(BindingValue::new(13.0));
    upper.on_next(BindingValue::new(23.0));
    second.dispose();
    lower.on_next(BindingValue::new(14.0));
    first.dispose();
    let above = BindingPriority::Animation;
    assert_eq!(
        told.take().into_iter().filter(|(old, new, _)| old != new).collect::<Vec<_>>(),
        [
            (0.0, 1.0, BindingPriority::LocalValue),
            (1.0, 10.0, above),
            (10.0, 11.0, above),
            (11.0, 20.0, above),
            (20.0, 21.0, above),
            (21.0, 22.0, above),
            (22.0, 12.0, above),
            (12.0, 13.0, above),
            (13.0, 23.0, above),
            (23.0, 13.0, above),
            (13.0, 14.0, above),
            (14.0, 2.0, BindingPriority::LocalValue),
        ]
    );
    drop(subscription);
}

#[test]
fn a_value_that_counts_changes_without_a_look_at_the_others() {
    let property = Class1::double_property();
    let element = Class1::new();
    let below = Rc::new(Looked { base: ValueFrameBase::new(BindingPriority::Style, FrameType::Style), looks: Cell::new(0) });
    below.base().add(Rc::new(FixedValueEntry { property: property.as_property(), value: Rc::new(1.0) }));
    element.values().add_frame(&element, below.clone());
    let source: Source = Subject::new();
    let animation = element.bind_value(property, source.observable(), BindingPriority::Animation);
    source.on_next(BindingValue::new(10.0));
    below.looks.set(0);

    for value in 11..20 {
        source.on_next(BindingValue::new(f64::from(value)));
        assert_eq!(element.get_value(property), f64::from(value));
    }
    assert_eq!(below.looks.get(), 0);
    assert_eq!(element.get_base_value(property), Some(1.0));
    animation.dispose();
    assert_eq!(element.get_value(property), 1.0);
}
