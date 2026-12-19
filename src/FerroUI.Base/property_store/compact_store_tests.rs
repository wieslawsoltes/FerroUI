use super::*;
use crate::interactivity::{Interactive, RoutedEvent, RoutingStrategies};
use crate::{
    ferro_class, ferro_impl_classes, ferro_properties, ferro_property, instantiate, FerroObjectImpl, Ref,
    StyledProperty, StyledPropertyOptions, Thickness,
};
use std::sync::atomic::{AtomicUsize, Ordering};

#[repr(C)]
struct CompactTestObject {
    base: FerroObject,
}

ferro_class!(CompactTestObject: FerroObject);
ferro_impl_classes!(CompactTestObject: FerroObjectImpl);

ferro_properties! { impl CompactTestObject {
    ferro_property!(pub fn p1_property() -> StyledProperty<f64> {
        FerroProperty::register::<CompactTestObject, _>("CompactP1", 1.0)
    });
    ferro_property!(pub fn p2_property() -> StyledProperty<bool> {
        FerroProperty::register::<CompactTestObject, _>("CompactP2", false)
    });
    ferro_property!(pub fn p3_property() -> StyledProperty<i32> {
        FerroProperty::register::<CompactTestObject, _>("CompactP3", 0)
    });
    ferro_property!(pub fn p4_property() -> StyledProperty<Thickness> {
        FerroProperty::register::<CompactTestObject, _>("CompactP4", Thickness::default())
    });
    ferro_property!(pub fn p5_property() -> StyledProperty<String> {
        FerroProperty::register::<CompactTestObject, _>("CompactP5", String::new())
    });
    ferro_property!(pub fn p6_property() -> StyledProperty<u32> {
        FerroProperty::register::<CompactTestObject, _>("CompactP6", 0)
    });
    ferro_property!(pub fn p7_property() -> StyledProperty<f64> {
        FerroProperty::register::<CompactTestObject, _>("CompactP7", 7.0)
    });
    ferro_property!(pub fn p8_property() -> StyledProperty<i32> {
        FerroProperty::register::<CompactTestObject, _>("CompactP8", 8)
    });
    ferro_property!(pub fn p9_property() -> StyledProperty<f64> {
        FerroProperty::register::<CompactTestObject, _>("CompactP9", 9.0)
    });
    ferro_property!(pub fn inherited_p_property() -> StyledProperty<i32> {
        FerroProperty::register_with::<CompactTestObject, _>(
            "CompactInheritedP",
            StyledPropertyOptions::new(10).inherits(true),
        )
    });
} }

impl CompactTestObject {
    fn new() -> Ref<Self> {
        instantiate(Self { base: FerroObject::construct() })
    }
}

#[test]
fn eight_properties_stay_inline_without_allocating_rare_ext() {
    let obj = CompactTestObject::new();
    assert!(!obj.values().has_rare_ext());

    // Bloom miss path on unset property returns default without rare allocation.
    assert_eq!(obj.get_value(CompactTestObject::p1_property()), 1.0);
    assert!(!obj.values().has_rare_ext());

    obj.set_value(CompactTestObject::p1_property(), 42.5);
    obj.set_value(CompactTestObject::p2_property(), true);
    obj.set_value(CompactTestObject::p3_property(), -9);
    obj.set_value(CompactTestObject::p4_property(), Thickness::new(1.0, 2.0, 3.0, 4.0));
    obj.set_value(CompactTestObject::p5_property(), "arena-payload".to_string());
    obj.set_value(CompactTestObject::p6_property(), 99);
    obj.set_value(CompactTestObject::p7_property(), 77.0);
    obj.set_value(CompactTestObject::p8_property(), 88);

    assert!(!obj.values().has_rare_ext(), "8 local properties must not allocate ValueStoreRareExt");
    assert!(obj.values().has_inline_slot(CompactTestObject::p1_property().as_property()));
    assert!(obj.values().has_inline_slot(CompactTestObject::p4_property().as_property()));
    assert!(obj.values().has_inline_slot(CompactTestObject::p5_property().as_property()));
    assert!(obj.values().has_inline_slot(CompactTestObject::p8_property().as_property()));

    assert_eq!(obj.get_value(CompactTestObject::p1_property()), 42.5);
    assert!(obj.get_value(CompactTestObject::p2_property()));
    assert_eq!(obj.get_value(CompactTestObject::p3_property()), -9);
    assert_eq!(obj.get_value(CompactTestObject::p4_property()), Thickness::new(1.0, 2.0, 3.0, 4.0));
    assert_eq!(obj.get_value(CompactTestObject::p5_property()), "arena-payload");
    assert_eq!(obj.get_value(CompactTestObject::p6_property()), 99);
    assert_eq!(obj.get_value(CompactTestObject::p7_property()), 77.0);
    assert_eq!(obj.get_value(CompactTestObject::p8_property()), 88);

    // Overwriting an existing arena-backed slot stays inline with no rare spill.
    obj.set_value(CompactTestObject::p5_property(), "updated-arena".to_string());
    assert!(!obj.values().has_rare_ext());
    assert_eq!(obj.get_value(CompactTestObject::p5_property()), "updated-arena");

    // 9th distinct property spills into ValueStoreRareExt while keeping all 9 values intact.
    obj.set_value(CompactTestObject::p9_property(), 99.5);
    assert!(obj.values().has_rare_ext());
    assert_eq!(obj.get_value(CompactTestObject::p9_property()), 99.5);
    assert_eq!(obj.get_value(CompactTestObject::p5_property()), "updated-arena");
}

#[test]
fn arena_payload_slots_drop_and_recycle_freed_slabs() {
    let prop = CompactTestObject::p5_property().as_property();

    let mut slot = InlinePropertySlot::empty();
    unsafe {
        write_slot_value(
            &mut slot,
            prop,
            "first-arena-string-value".to_string(),
            BindingPriority::LocalValue,
        );
    }
    assert!(slot.is_occupied() && slot.is_in_arena());
    let first_handle = slot.slab_handle();
    let taken = unsafe { take_slot_value::<String>(&mut slot) };
    assert_eq!(taken.as_deref(), Some("first-arena-string-value"));
    assert!(!slot.is_occupied());

    // Next allocation of the same size class reuses the freed slab slot.
    unsafe {
        write_slot_value(
            &mut slot,
            prop,
            "reused-arena-string-value".to_string(),
            BindingPriority::LocalValue,
        );
    }
    assert_eq!(slot.slab_handle(), first_handle);
    let taken2 = unsafe { take_slot_value::<String>(&mut slot) };
    assert_eq!(taken2.as_deref(), Some("reused-arena-string-value"));
}

#[test]
fn single_hop_inherited_lookup_skips_rare_ext_on_child() {
    let parent = CompactTestObject::new();
    let child = CompactTestObject::new();
    parent.set_value(CompactTestObject::inherited_p_property(), 123);
    assert!(!parent.values().has_rare_ext());
    child.set_inheritance_parent(parent.clone().upcast::<FerroObject>());

    assert_eq!(child.get_value(CompactTestObject::inherited_p_property()), 123);
    assert!(!child.values().has_rare_ext());
}

#[test]
fn zero_capture_routed_event_handler_dispatches_cleanly() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let event: &'static RoutedEvent<crate::interactivity::RoutedEventArgs> = Box::leak(Box::new(
        RoutedEvent::new(
            "CompactZeroCaptureTestEvent",
            RoutingStrategies::DIRECT,
            Interactive::TYPE,
        ),
    ));
    let target = Interactive::new();
    let _sub = target.add_handler(event, |_sender, _args| {
        CALLS.fetch_add(1, Ordering::Relaxed);
    });
    let args = crate::interactivity::RoutedEventArgs::with_event_and_source(
        event,
        target.clone().upcast::<FerroObject>(),
    );
    target.raise_event(&args);
    assert_eq!(CALLS.load(Ordering::Relaxed), 1);
}
