use super::*;
use crate::animation::{Animatable, Transitions};
use crate::property_store::StoreLayout;
use crate::Ref;
use std::rc::Rc;

fn element() -> Ref<Layoutable> {
    Layoutable::new()
}

#[test]
fn sizes_have_an_effect_on_the_layout_alone() {
    let element = element();
    assert_eq!(effects_on(&element, Layoutable::width_property(), |_| false), Some(MEASURE));
    assert_eq!(effects_on(&element, Layoutable::min_height_property(), |_| false), Some(MEASURE));
    assert!(is_validated(Layoutable::width_property()) && !is_validated(Visual::is_visible_property()));
    // What a class reacts to itself, and what descendants inherit, is heard.
    assert_eq!(effects_on(&element, Visual::is_visible_property(), |_| false), None);
    assert_eq!(effects_on(&element, Layoutable::use_layout_rounding_property(), |_| false), None);
}

#[test]
fn a_handler_of_the_property_is_heard_until_it_is_gone() {
    let element = element();
    let before = hearing_version().load(Ordering::Relaxed);
    let guard = Layoutable::max_height_property().as_property().changed().add_class_handler::<Layoutable>(|_, _| {});
    assert_ne!(hearing_version().load(Ordering::Relaxed), before);
    assert_eq!(effects_on(&element, Layoutable::max_height_property(), |_| false), None);
    drop(guard);
    assert_eq!(effects_on(&element, Layoutable::max_height_property(), |_| false), Some(MEASURE));
}

#[test]
fn a_listener_of_the_object_is_told() {
    crate::ferro_thread_local! { static TOLD: Cell<Marks> = const { Cell::new(Marks { low: 0, high: 0 }) }; }
    set_hooks(&Hooks { watch: |_, bits| TOLD.set(bits), look: || {}, is_own: |_| false, hears: |_, _| true, assets: |_, _| None });
    let element = element();
    let id = Layoutable::width_property().as_property().id();
    let guard = element.property_changed_for(id, |_| {});
    assert_eq!(TOLD.get(), Marks::default(), "an object without a record tells nobody");
    element.set_record_number(5);
    drop(guard);
    let _one = element.property_changed_for(id, |_| {});
    assert_eq!(TOLD.get(), Marks::of(id));
    let _all = element.property_changed(|_| {});
    assert_eq!(TOLD.get(), Marks::ALL);
}

#[test]
fn a_change_nobody_hears_has_its_effects_without_being_raised() {
    crate::ferro_thread_local! { static ASKED: Cell<u32> = const { Cell::new(0) }; }
    let element = element();
    let raised = Rc::new(Cell::new(0));
    let set = |value: f64| {
        element.measure(crate::Size::new(100.0, 100.0));
        element.set_value(Layoutable::min_width_property(), value);
        assert!(!element.is_measure_valid(), "the effect is there either way");
    };
    // Without a binding every change is raised.
    set(1.0);
    set_hooks(&Hooks { watch: |_, _| {}, look: || {}, is_own: |_| false, hears: |_, _| { ASKED.set(ASKED.get() + 1); false } });
    set(2.0);
    assert_eq!(ASKED.get(), 1);
    // Whoever listens is told, and the binding is not asked for what is raised anyway.
    let told = raised.clone();
    let one = element.property_changed_for(Layoutable::min_width_property().as_property().id(), move |_| told.set(told.get() + 1));
    set(3.0);
    assert_eq!((raised.get(), ASKED.get()), (1, 1));
    drop(one);
    let told = raised.clone();
    let all = Layoutable::min_width_property().as_property().changed().add_class_handler::<Layoutable>(move |_, _| told.set(told.get() + 1));
    set(4.0);
    assert_eq!((raised.get(), ASKED.get()), (2, 1));
    drop(all);
    set(5.0);
    assert_eq!((raised.get(), ASKED.get()), (2, 2), "what the class knew is asked again when a handler goes");
}

#[test]
fn the_listener_of_one_property_does_not_make_another_one_heard() {
    let one = Marks::of(29);
    assert!(one.have(29) && !one.have(29 + 64) && !one.have(28) && !one.have(29 + 64 * 31));
    let two = one.and(Marks::of(64 * 3 + 7));
    assert!(two.have(29) && two.have(64 * 3 + 7));
    assert!((0..4096).all(|id| Marks::ALL.have(id)));
    // Of the numbers below 2048 none has the marks of another one.
    assert_eq!((0..2048).filter(|id| one.have(*id)).count(), 1);
}

#[test]
fn an_object_with_transitions_hears_everything() {
    let element = element();
    assert_eq!(watched_by(&element), Marks::default());
    element.enable_transitions();
    let animated: &Animatable = (*element).upcast();
    animated.set_transitions(Some(Transitions::new()));
    assert_eq!(watched_by(&element), Marks::ALL);
}

#[test]
fn the_meta_word_of_a_slot_is_the_one_the_store_writes() {
    let element = element();
    element.set_width(12.0);
    let layout: StoreLayout = FerroObject::store_layout();
    let object: &FerroObject = (*element).upcast();
    // SAFETY: the offsets are those of the store of the object.
    let (ids, meta, state) = unsafe {
        let at = std::ptr::from_ref(object).cast::<u8>();
        (at.add(layout.ids as usize).cast::<[u16; 8]>().read(), at.add(layout.meta as usize).cast::<[u16; 8]>().read(), at.add(layout.state as usize).cast::<u64>().read())
    };
    let slot = ids.iter().position(|id| u32::from(*id) == Layoutable::width_property().as_property().id()).unwrap();
    assert_eq!(Some(meta[slot]), slot_meta(Layoutable::width_property()));
    assert_eq!(state & 15, 1);
    assert_eq!(slot_meta(Layoutable::margin_property()), None);
}

#[test]
fn a_foreign_property_concerns_the_transitions_alone() {
    let property = FerroProperty::register::<Layoutable, f64>("Foreign", 0.0);
    property.as_property().mark_foreign();
    let element = element();
    assert!(!concerns_classes(&element, property.as_property()) && concerns_classes(&element, Layoutable::width_property().as_property()));
    element.enable_transitions();
    let animated: &Animatable = (*element).upcast();
    animated.set_transitions(Some(Transitions::new()));
    assert!(concerns_classes(&element, property.as_property()));
}
