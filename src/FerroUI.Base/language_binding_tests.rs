use super::*;
use crate::animation::{Animatable, Transitions};
use crate::property_store::StoreLayout;
use crate::Ref;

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
    crate::ferro_thread_local! { static TOLD: Cell<u64> = const { Cell::new(0) }; }
    set_hooks(Hooks { watch: |_, bits| TOLD.set(bits), look: || {} });
    let element = element();
    let id = Layoutable::width_property().as_property().id();
    let guard = element.property_changed_for(id, |_| {});
    assert_eq!(TOLD.get(), 0, "an object without a record tells nobody");
    element.set_record_number(5);
    drop(guard);
    let _one = element.property_changed_for(id, |_| {});
    assert_eq!(TOLD.get(), 1 << (id & 63));
    let _all = element.property_changed(|_| {});
    assert_eq!(TOLD.get(), ALL);
}

#[test]
fn an_object_with_transitions_hears_everything() {
    let element = element();
    assert_eq!(watched_by(&element), 0);
    element.enable_transitions();
    let animated: &Animatable = (*element).upcast();
    animated.set_transitions(Some(Transitions::new()));
    assert_eq!(watched_by(&element), ALL);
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
fn a_foreign_property_is_told_to_its_listeners_alone() {
    let property = FerroProperty::register::<Layoutable, f64>("Foreign", 0.0);
    property.as_property().mark_foreign();
    let element = element();
    let told = std::rc::Rc::new(Cell::new(0));
    let (by_object, by_class) = (told.clone(), told.clone());
    let _object = element.property_changed_for(property.as_property().id(), move |_| by_object.set(by_object.get() + 1));
    let _class = property.as_property().changed().add_class_handler::<Layoutable>(move |_, _| by_class.set(by_class.get() + 10));
    element.set_value(property, 2.0);
    assert_eq!((element.get_value(property), told.get()), (2.0, 11));
}
