//! What hot reload counts as a write of the application: the values of a binding expression are none, wherever the store keeps them.

use super::*;
use crate::data::{BindingPriority, LocalBindingReload, ReflectionBinding};
use crate::*;

test_class!(Written: FerroObject);

impl Written {
    // A slot in the object has it.
    ferro_property!(pub fn count_property() -> StyledProperty<i32> {
        FerroProperty::register::<Written, _>("Count", 0)
    });

    ferro_property!(pub fn text_property() -> StyledProperty<Option<String>> {
        FerroProperty::register::<Written, _>("Text", None)
    });

    // An effective value has it, with what was given before it is coerced.
    ferro_property!(pub fn capped_property() -> StyledProperty<i32> {
        FerroProperty::register_with::<Written, _>("Capped", StyledPropertyOptions::new(0).coerce(|_, value| value.min(100)))
    });
}

fn binding(source: &Ref<Written>, path: &str) -> Rc<ReflectionBinding> {
    ReflectionBinding::new(path).with_source(Some(Rc::new(source.clone())))
}

/// The versions of the writes and of the assignments of a property.
fn versions<T: StyledValue>(target: &FerroObject, property: &'static StyledProperty<T>) -> (u64, u64) {
    (target.local_write_version(property), target.local_assignment_version(property))
}

/// The writes and the assignments something counts.
fn counted<T: StyledValue>(target: &FerroObject, property: &'static StyledProperty<T>, does: impl FnOnce()) -> (u64, u64) {
    let before = versions(target, property);
    does();
    let after = versions(target, property);
    (after.0 - before.0, after.1 - before.1)
}

fn an_expression_counts_its_place_only<T: StyledValue + PartialEq + std::fmt::Debug>(property: &'static StyledProperty<T>, values: [T; 3]) {
    let (source, target) = (Written::new(), Written::new());
    let [first, second, own] = values;
    source.set_value(property, first.clone());
    let bound = binding(&source, property.name());

    // It comes into its place, which is one write, and gives its first value, which is none.
    assert_eq!(counted(&target, property, || drop(target.bind_binding(property, &*bound))), (1, 1), "{} is bound", property.name());
    assert_eq!(target.get_value(property), first);
    assert_eq!(counted(&target, property, || source.set_value(property, second.clone())), (0, 0), "the source of {} changes", property.name());
    assert_eq!(target.get_value(property), second);

    // What the application writes over it counts, the value it has included.
    assert_eq!(counted(&target, property, || target.set_value(property, second.clone())), (1, 1));
    assert_eq!(counted(&target, property, || target.set_value(property, own.clone())), (1, 1));
    assert_eq!(counted(&target, property, || target.set_current_value(property, second.clone())), (1, 0));
    assert_eq!(counted(&target, property, || drop(target.set_value_untyped(property, &first, BindingPriority::LocalValue))), (1, 1));
}

#[test]
fn the_values_of_a_binding_expression_are_no_writes() {
    an_expression_counts_its_place_only(Written::count_property(), [1, 2, 3]);
    an_expression_counts_its_place_only(Written::text_property(), [Some(s("a")), Some(s("b")), Some(s("c"))]);
    an_expression_counts_its_place_only(Written::capped_property(), [1, 200, 3].map(|value: i32| value.min(100)));
}

#[test]
fn the_values_of_an_observable_are_writes() {
    let target = Written::new();
    let property = Written::count_property();
    let source = Subject::behavior(BindingValue::from(1));
    // Its place, and its first value.
    assert_eq!(counted(&target, property, || drop(target.bind_value(property, source.observable(), BindingPriority::LocalValue))), (2, 2));
    assert_eq!(counted(&target, property, || source.on_next(BindingValue::from(2))), (1, 1));
    assert_eq!(target.get_value(property), 2);
}

#[test]
fn a_binding_is_replaced_after_its_source_changed() {
    let (source, next, target) = (Written::new(), Written::new(), Written::new());
    let property = Written::count_property();
    source.set_value(property, 1);
    next.set_value(property, 20);
    let original = target.bind_binding(property, &*binding(&source, "Count"));
    let root = target.clone().upcast();
    let replacement = binding(&next, "Count");
    let mut change = LocalBindingReload::prepare(&root, property, Some(&*replacement), None).unwrap();
    source.set_value(property, 3);
    change.commit().unwrap();
    assert_eq!(target.get_value(property), 20);
    change.rollback().unwrap();
    assert_eq!(target.get_value(property), 3);
    assert!(Rc::ptr_eq(&original, &target.get_expression(property).unwrap()));

    // A write of the application in between is one still.
    let mut change = LocalBindingReload::prepare(&root, property, Some(&*replacement), None).unwrap();
    target.set_current_value(property, 5);
    assert!(change.commit().is_err());
}
