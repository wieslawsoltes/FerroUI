//! Values a binding of another language gives a property at a priority ([`GivenValues`]).

use crate::data::BindingPriority;
use crate::language_binding::GivenValues;
use crate::layout::Layoutable;
use crate::{BoxedValue, FerroObject, FerroProperty, Ref, Upcast};
use std::rc::Rc;

fn width() -> &'static FerroProperty {
    Layoutable::width_property().as_property()
}

fn given(element: &Ref<Layoutable>, priority: BindingPriority) -> GivenValues {
    let object: &FerroObject = (**element).upcast();
    GivenValues::new(object, width(), priority).expect("a styled property has a source at this priority")
}

fn boxed(value: f64) -> Option<BoxedValue> {
    Some(Rc::new(value))
}

fn number(value: Option<BoxedValue>) -> Option<f64> {
    value.map(|value| *(*value).as_any().downcast_ref::<f64>().expect("a width is a number"))
}

#[test]
fn each_value_replaces_the_one_before_and_its_box_comes_back() {
    let element = Layoutable::new();
    let values = given(&element, BindingPriority::Style);
    assert!(element.width().is_nan(), "no value is there yet");
    let there = values.there().expect("the store has the entry");
    assert_eq!(number(there.give(boxed(10.0))), None);
    assert_eq!(element.width(), 10.0);
    assert_eq!(number(there.give(boxed(20.0))), Some(10.0));
    assert_eq!(element.width(), 20.0);
    // The same value again: the new box is the one nobody uses.
    assert_eq!(number(there.give(boxed(20.0))), Some(20.0));
    assert_eq!(element.width(), 20.0);
    there.end();
    assert!(element.width().is_nan(), "without the entry the property is as it was");
    drop(there);
    assert!(values.is_gone());
}

#[test]
fn a_value_below_another_one_is_kept_and_shown_when_that_goes() {
    let element = Layoutable::new();
    element.set_width(5.0);
    let values = given(&element, BindingPriority::Style);
    let there = values.there().expect("the store has the entry");
    there.give(boxed(10.0));
    there.give(boxed(20.0));
    assert_eq!(element.width(), 5.0, "a local value is stronger than a style");
    element.clear_value_untyped(width());
    assert_eq!(element.width(), 20.0);
    let animation = given(&element, BindingPriority::Animation);
    animation.there().expect("the store has the entry").give(boxed(30.0));
    assert_eq!(element.width(), 30.0);
    there.give(boxed(40.0));
    assert_eq!(element.width(), 30.0);
    animation.there().expect("the store has the entry").end();
    assert_eq!(element.width(), 40.0);
}

#[test]
fn a_value_nobody_asked_for_is_below_an_animation_at_once() {
    let element = Layoutable::new();
    let animation = given(&element, BindingPriority::Animation);
    animation.there().expect("the store has the entry").give(boxed(30.0));
    let values = given(&element, BindingPriority::Style);
    for value in [10.0, 20.0] {
        values.there().expect("the store has the entry").give(boxed(value));
        assert_eq!((element.width(), element.get_base_value(Layoutable::width_property())), (30.0, Some(value)));
    }
}

#[test]
fn nothing_and_an_invalid_value_are_the_default() {
    let element = Layoutable::new();
    let values = given(&element, BindingPriority::Style);
    let there = values.there().expect("the store has the entry");
    there.give(boxed(10.0));
    there.give(None);
    assert!(element.width().is_nan());
    there.give(boxed(10.0));
    there.give(boxed(-1.0));
    assert!(element.width().is_nan(), "a width is not negative");
    there.give(boxed(12.0));
    assert_eq!(element.width(), 12.0);
}

#[test]
fn an_entry_goes_with_its_object() {
    let element = Layoutable::new();
    let values = given(&element, BindingPriority::Style);
    values.there().expect("the store has the entry").give(boxed(10.0));
    assert!(!values.is_gone());
    drop(element);
    assert!(values.there().is_none() && values.is_gone());
}

#[test]
fn local_values_have_no_entry() {
    let element = Layoutable::new();
    let object: &FerroObject = (*element).upcast();
    // It is refused, which is a panic where no binding takes refusals.
    let given = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| GivenValues::new(object, width(), BindingPriority::LocalValue).is_none()));
    assert!(given.is_err(), "the caller hears of it");
    assert!(!element.is_set(width()));
}
