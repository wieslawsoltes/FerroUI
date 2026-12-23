//! What needs the changes of one property of an object listens to that one: a listener to all of them has every change of
//! the object told, and every inherited value that passes the object raised on it.

use super::binding_test_support::{TargetClass, ViewModel};
use super::*;
use crate::data::{BindingMode, CompiledBinding, CompiledBindingPathBuilder, IndexerBinding, ReflectionBinding};
use crate::styling::test_support::Class1;
use crate::*;
use std::rc::Rc;

/// Whether a change of `property` has a listener on `object`.
fn hears(object: &FerroObject, property: &'static FerroProperty) -> bool {
    object.is_listened_to(property)
}

fn typed(mode: BindingMode) -> Rc<CompiledBinding> {
    let builder = CompiledBindingPathBuilder::new();
    let path = builder.typed_property::<ViewModel, f64>("DoubleValue", |o| o.double_value(), Some(Rc::new(|o, v| o.set_double_value(v))));
    CompiledBinding::new(path.build()).with_mode(mode)
}

#[test]
fn a_typed_binding_hears_the_data_context_and_what_it_writes() {
    for (mode, writes) in [(BindingMode::OneWay, false), (BindingMode::TwoWay, true)] {
        let (source, target) = (ViewModel::with_double(1.0), TargetClass::new());
        let binding = target.bind_binding(TargetClass::double_property(), &*typed(mode));
        assert!(!hears(&target, TargetClass::int_property()));
        assert_eq!(hears(&target, TargetClass::double_property()), writes);

        target.set_data_context(Some(source.clone() as BoxedValue));
        assert_eq!(target.get_value(TargetClass::double_property()), 1.0);
        let other = ViewModel::with_double(2.0);
        target.set_data_context(Some(other.clone() as BoxedValue));
        assert_eq!(target.get_value(TargetClass::double_property()), 2.0);
        target.set_current_value(TargetClass::double_property(), 3.0);
        assert_eq!((source.double_value(), other.double_value()), (1.0, if writes { 3.0 } else { 2.0 }));

        binding.dispose();
        assert!(!hears(&target, TargetClass::double_property()));
        target.set_data_context(Some(source.clone() as BoxedValue));
        assert_eq!(target.get_value(TargetClass::double_property()), 0.0);
    }
}

#[test]
fn a_binding_of_the_data_context_itself_hears_it_once() {
    // The data context of the target is the source of the binding and what it gives a value.
    let target = TargetClass::new();
    let builder = CompiledBindingPathBuilder::new();
    let path = builder.typed_property::<ViewModel, Option<BoxedValue>>("ObjectValue", |o| o.object_value(), Some(Rc::new(|o, v| o.set_object_value(v))));
    target.bind_binding(StyledElement::data_context_property(), &*CompiledBinding::new(path.build()).with_mode(BindingMode::TwoWay));
    assert!(!hears(&target, TargetClass::int_property()));
}

#[test]
fn bindings_to_and_from_an_object_hear_their_property() {
    let (source, target) = (TargetClass::new(), TargetClass::new());
    let binding = ReflectionBinding::new("Double").with_mode(BindingMode::TwoWay);
    binding.set_source(Some(Rc::new(source.clone()) as BoxedValue));
    target.bind_binding(TargetClass::double_property(), &*binding);
    let follower = TargetClass::new();
    follower.bind_binding(
        TargetClass::double_property(),
        &*IndexerBinding::new(target.clone().upcast(), TargetClass::double_property(), BindingMode::TwoWay),
    );
    for object in [&source, &target, &follower] {
        assert!(hears(object, TargetClass::double_property()));
        assert!(!hears(object, TargetClass::int_property()));
    }

    source.set_value(TargetClass::double_property(), 1.0);
    assert_eq!(follower.get_value(TargetClass::double_property()), 1.0);
    follower.set_value(TargetClass::double_property(), 2.0);
    assert_eq!(source.get_value(TargetClass::double_property()), 2.0);
}

#[test]
fn an_observable_of_a_property_hears_that_property() {
    let item = Class1::new();
    let heard = item.get_property_changed_observable(Class1::double_property()).subscribe(|_| {});
    assert!(hears(&item, Class1::double_property()));
    assert!(!hears(&item, Class1::foo_property()));
    drop(heard);
    assert!(!hears(&item, Class1::double_property()));
}
