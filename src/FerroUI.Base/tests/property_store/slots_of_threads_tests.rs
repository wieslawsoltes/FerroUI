//! The slots of an object tell the properties of its thread apart by a number of 16 bits, however many properties other threads have registered.

use crate::ferro_property::skip_ids;
use crate::styling::test_support::Class1;
use crate::*;

/// The number of a property registered on a new thread, and whether a value of it has a slot. The thread does `then` at its end.
fn on_a_new_thread(then: fn()) -> (u32, bool) {
    let register = move || {
        let property = FerroProperty::register::<Class1, _>("OfAThread", 0.0);
        let object = Class1::new();
        object.set_value(property, 1.0);
        let found = (property.id(), object.values().has_inline_slot(property));
        then();
        found
    };
    std::thread::spawn(register).join().unwrap()
}

#[test]
fn a_new_thread_has_slots_however_many_properties_the_others_have() {
    let before = on_a_new_thread(|| skip_ids(u32::from(u16::MAX)));
    assert!(before.1);
    assert_eq!(on_a_new_thread(|| ()), before);
}
