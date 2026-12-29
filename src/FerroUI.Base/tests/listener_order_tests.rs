//! Who listens to an object, and in which order they are told: that in which they came, whatever they are and whoever left before.

use super::binding_test_support::ViewModel;
use crate::data::{BindingMode, CompiledBinding, CompiledBindingPathBuilder, IndexerBinding};
use crate::styling::test_support::{set_child, Class1, TestRoot};
use crate::styling::{Selectors, Setter, Style};
use crate::*;
use std::cell::RefCell;
use std::rc::Rc;

/// The properties of the test, more than the bits of a list: some have one in common.
fn properties() -> Vec<&'static StyledProperty<i32>> {
    const NAMES: [&str; 40] = [
        "L0", "L1", "L2", "L3", "L4", "L5", "L6", "L7", "L8", "L9", "L10", "L11", "L12", "L13", "L14", "L15", "L16", "L17", "L18", "L19", "L20", "L21", "L22",
        "L23", "L24", "L25", "L26", "L27", "L28", "L29", "L30", "L31", "L32", "L33", "L34", "L35", "L36", "L37", "L38", "L39",
    ];
    NAMES.iter().map(|name| FerroProperty::register::<Class1, i32>(name, 0)).collect()
}

fn chances(seed: u64) -> impl FnMut(usize) -> usize {
    let mut chance = seed;
    move |count| {
        chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        (chance >> 40) as usize % count
    }
}

#[test]
fn a_list_tells_those_that_are_in_it() {
    let properties = properties();
    // A list that stays short, one that grows and shrinks around the length from which on it keeps the places of those that left, and a long one.
    for (seed, length) in [(1, 6), (2, 40), (3, 300)] {
        let mut next = chances(seed);
        let object = Class1::new();
        let told: Rc<RefCell<Vec<usize>>> = Rc::default();
        // The number of each listener, its property, `None` for all of them, and its token.
        let mut listeners: Vec<(usize, Option<u32>, u64)> = Vec::new();
        let mut value = 0;
        for number in 0..3_000 {
            let grows = (number / 500) % 2 == 0;
            if listeners.is_empty() || (listeners.len() < length && next(4) < if grows { 3 } else { 1 }) {
                let tells = told.clone();
                let handler = move |_: &FerroPropertyChangedEventArgs<'_>| tells.borrow_mut().push(number);
                let of = (next(50) != 0).then(|| properties[next(properties.len())].id());
                let token = match of {
                    Some(id) => object.add_property_changed_handler_for(id, Rc::new(handler)),
                    None => object.add_property_changed_handler(Rc::new(handler)),
                };
                listeners.push((number, of, token));
            } else {
                let (_, _, token) = listeners.remove(next(listeners.len()));
                assert!(object.remove_property_changed_handler(token));
                assert!(!object.remove_property_changed_handler(token), "it left");
            }
            assert_eq!(object.property_changed_subscriber_count(), listeners.len());
            let property = properties[next(properties.len())];
            value += 1;
            object.set_value(property, value);
            let expected: Vec<usize> = listeners.iter().filter(|(_, of, _)| of.is_none_or(|of| of == property.id())).map(|(number, _, _)| *number).collect();
            assert_eq!(told.take(), expected);
        }
        listeners.iter().for_each(|(_, _, token)| assert!(object.remove_property_changed_handler(*token)));
        assert_eq!(object.property_changed_subscriber_count(), 0);
        object.set_value(properties[0], -1);
        assert!(told.take().is_empty());
    }
}

#[test]
fn listeners_that_leave_while_they_are_told() {
    // All of them leave with the first change, one after the other: that change is told to everybody who was there.
    let property = properties()[0];
    let object = Class1::new();
    let told = Rc::new(RefCell::new(Vec::new()));
    let tokens: Rc<RefCell<Vec<u64>>> = Rc::default();
    for number in 0..100 {
        let (tells, all, weak) = (told.clone(), tokens.clone(), object.downgrade());
        tokens.borrow_mut().push(object.add_property_changed_handler_for(
            property.id(),
            Rc::new(move |_| {
                tells.borrow_mut().push(number);
                weak.upgrade().expect("it tells").remove_property_changed_handler(all.borrow()[number]);
            }),
        ));
    }
    object.set_value(property, 1);
    assert_eq!(told.take(), (0..100).collect::<Vec<_>>());
    assert_eq!(object.property_changed_subscriber_count(), 0);
    object.set_value(property, 2);
    assert!(told.take().is_empty());
}

#[test]
fn a_binding_an_observable_and_a_selector_are_told_in_their_turn() {
    let told: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    let tells = |name: &'static str| {
        let told = told.clone();
        move || told.borrow_mut().push(name)
    };
    let (root, item, other, data) = (TestRoot::new(), Class1::new(), Class1::new(), ViewModel::with_double(1.0));
    let handler = |object: &Class1, name: &'static str, of: Option<u32>| {
        let tell = tells(name);
        let handler: Rc<dyn Fn(&FerroPropertyChangedEventArgs<'_>)> = Rc::new(move |_| tell());
        match of {
            Some(id) => object.add_property_changed_handler_for(id, handler),
            None => object.add_property_changed_handler(handler),
        }
    };
    let double = Class1::double_property();
    item.set_data_context(Some(data.clone() as BoxedValue));

    handler(&item, "first", Some(double.id()));
    let builder = CompiledBindingPathBuilder::new();
    let path = builder.typed_property::<ViewModel, f64>("DoubleValue", |o| o.double_value(), Some(Rc::new(|o, v| o.set_double_value(v))));
    item.bind_binding(double, &*CompiledBinding::new(path.build()).with_mode(BindingMode::TwoWay));
    handler(&item, "second", Some(double.id()));
    let tell = tells("observable");
    let _observes = item.get_property_changed_observable(double).subscribe(move |_| tell());
    // The style comes on with the value, and the handler for what it sets tells it.
    root.styles().add(Style::with_setters(
        Selectors::of_type::<Class1>().property_equals(double, 5.0),
        [Setter::new(Class1::foo_property(), "five".to_string())],
    ));
    handler(&item, "style", Some(Class1::foo_property().id()));
    set_child(&root, &item);
    item.apply_styling();
    handler(&item, "third", Some(double.id()));
    other.bind_binding(double, &IndexerBinding::new(item.clone().upcast(), double, BindingMode::OneWay));
    handler(&other, "follower", Some(double.id()));
    handler(&item, "fourth", Some(double.id()));
    let tell = tells("source");
    data.property_changed.add(Rc::new(move |_: &str| tell()));
    // The binding gave the property its first value while one handler was there.
    assert_eq!(told.take(), ["first"]);

    item.set_current_value(double, 5.0);
    assert_eq!((data.double_value(), other.double(), item.foo()), (5.0, 5.0, "five".to_string()));
    let told = told.take();
    assert_eq!(told, ["first", "source", "second", "observable", "style", "third", "follower", "fourth"]);
}

#[test]
fn a_change_within_a_change_is_told_first_and_one_who_comes_hears_the_next_one() {
    let object = Class1::new();
    let told: Rc<RefCell<Vec<(&'static str, f64)>>> = Rc::default();
    let property = Class1::double_property();
    let (tells, weak) = (told.clone(), object.downgrade());
    object.add_property_changed_handler_for(property.id(), Rc::new(move |e| {
        let (now, this) = (e.get_new_value::<f64>(), weak.upgrade().expect("it tells"));
        tells.borrow_mut().push(("first", now));
        if now == 1.0 {
            let tells = tells.clone();
            this.add_property_changed_handler_for(property.id(), Rc::new(move |e| tells.borrow_mut().push(("newcomer", e.get_new_value::<f64>()))));
            this.set_value(property, 2.0);
        }
    }));
    let tells = told.clone();
    object.add_property_changed_handler(Rc::new(move |e| tells.borrow_mut().push(("all", e.get_new_value::<f64>()))));
    object.set_value(property, 1.0);
    assert_eq!(told.take(), [("first", 1.0), ("first", 2.0), ("all", 2.0), ("newcomer", 2.0), ("all", 1.0)]);
}

#[test]
fn the_first_listener_that_comes_while_the_classes_are_told_hears_the_change() {
    // Whether anybody listens is asked when the handlers of the property were told, not when the change begins. The listener takes itself off while it is
    // told: nobody hears the next change.
    let styled = FerroProperty::register::<Class1, i32>("Heard late", 0);
    let ways: [(&'static FerroProperty, &dyn Fn(&Class1, i32)); 2] = [
        (styled, &|object, value| object.set_value(styled, value)),
        (Class1::direct_property(), &|object, value| object.set_direct_value(Class1::direct_property(), value.to_string())),
    ];
    for (property, set) in ways {
        let object = Class1::new();
        let told: Rc<RefCell<Vec<&'static str>>> = Rc::default();
        let (tells, token) = (told.clone(), Rc::new(std::cell::Cell::new(None)));
        let (listens, comes) = (told.clone(), token.clone());
        let _handler = property.changed().add_class_handler::<Class1>(move |object, _| {
            tells.borrow_mut().push("class");
            if comes.get().is_none() {
                let (listens, own, weak) = (listens.clone(), comes.clone(), object.to_ref().downgrade());
                comes.set(Some(object.add_property_changed_handler_for(
                    property.id(),
                    Rc::new(move |_| {
                        listens.borrow_mut().push("listener");
                        assert!(weak.upgrade().expect("it tells").remove_property_changed_handler(own.get().expect("it came")));
                    }),
                )));
            }
        });
        assert_eq!(object.property_changed_subscriber_count(), 0);
        set(&object, 1);
        assert_eq!(told.take(), ["class", "listener"], "{}", property.name());
        assert_eq!(object.property_changed_subscriber_count(), 0);
        set(&object, 2);
        assert_eq!(told.take(), ["class"], "{}", property.name());
    }
}

#[test]
fn a_change_that_nobody_hears_asks_no_listener() {
    use crate::ferro_object::listeners_asked;
    let properties = properties();
    let heard = properties[0];
    let beside = *properties.iter().find(|other| other.id() % 32 != heard.id() % 32).unwrap();
    let object = Class1::new();
    let told = Rc::new(std::cell::Cell::new(0));
    let listen = |property: &'static StyledProperty<i32>| {
        let told = told.clone();
        object.add_property_changed_handler_for(property.id(), Rc::new(move |_| told.set(told.get() + 1)))
    };
    let asked = |property: &'static StyledProperty<i32>, value: i32| {
        let before = listeners_asked();
        object.set_value(property, value);
        (listeners_asked() - before, told.take())
    };
    let tokens: Vec<_> = (0..20).map(|_| listen(heard)).collect();
    assert_eq!(asked(beside, 1), (0, 0));
    assert_eq!(asked(heard, 1).1, 20);

    // The one that stays hears another property, so nobody is asked for the one of those that left.
    listen(beside);
    tokens.iter().for_each(|token| assert!(object.remove_property_changed_handler(*token)));
    assert_eq!(asked(heard, 2), (0, 0));
    assert_eq!(asked(beside, 2).1, 1);
    object.add_property_changed_handler(Rc::new(|_| {}));
    assert_ne!(asked(heard, 3).0, 0);
}
