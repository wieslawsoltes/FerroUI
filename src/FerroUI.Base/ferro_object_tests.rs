//! Smoke tests for the object model and property system.

use crate::data::BindingPriority;
use crate::reactive::{IObservable, IObserver, LightweightSubject};
use crate::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[repr(C)]
pub struct Class1 {
    base: FerroObject,
    direct: RefCell<String>,
    changes: RefCell<Vec<String>>,
}

ferro_class! {
    Class1: FerroObject, virtuals Class1Impl: FerroObjectImpl {
        fn describe(this) -> String;
    }
}

#[crate::ferro_override]
impl FerroObjectImpl for Class1 {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        this.changes.borrow_mut().push(change.property().name().to_string());
        Self::parent_on_property_changed(this, change);
    }
}

#[crate::ferro_override]
impl Class1Impl for Class1 {
    fn describe(_this: &Self) -> String {
        "class1".into()
    }
}

impl Class1 {
    ferro_property!(pub fn foo_property() -> StyledProperty<String> {
        FerroProperty::register::<Class1, _>("Foo", "foodefault".to_string())
    });

    ferro_property!(pub fn baz_property() -> StyledProperty<String> {
        FerroProperty::register_with::<Class1, _>(
            "Baz",
            StyledPropertyOptions::new("bazdefault".to_string()).inherits(true),
        )
    });

    ferro_property!(pub fn qux_property() -> StyledProperty<i32> {
        FerroProperty::register_with::<Class1, _>(
            "Qux",
            StyledPropertyOptions::new(5).coerce(|_, v| v.min(100)).validate(|v| *v >= 0),
        )
    });

    ferro_property!(pub fn direct_property() -> DirectProperty<Class1, String> {
        FerroProperty::register_direct::<Class1, _>(
            "Direct",
            |o| o.direct.borrow().clone(),
            Some(|o, v| { o.set_and_raise(Class1::direct_property(), &o.direct, v); }),
            String::new(),
        )
    });

    pub fn construct() -> Self {
        Self { base: FerroObject::construct(), direct: RefCell::new("initial".into()), changes: RefCell::new(Vec::new()) }
    }

    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }
}

#[repr(C)]
pub struct Class2 {
    base: Class1,
}

ferro_class!(Class2: Class1);
ferro_impl_classes!(Class2: FerroObjectImpl);

#[crate::ferro_override]
impl Class1Impl for Class2 {
    fn describe(this: &Self) -> String {
        format!("class2:{}", Self::parent_describe(this))
    }
}

impl Class2 {
    pub fn new() -> Ref<Self> {
        instantiate(Self { base: Class1::construct() })
    }
}

#[test]
fn get_value_returns_default_value() {
    let target = Class1::new();
    assert_eq!(target.get_value(Class1::foo_property()), "foodefault");
}

#[test]
fn set_value_sets_value_and_raises_property_changed() {
    let target = Class1::new();
    let raised = Rc::new(Cell::new(0));
    let r = raised.clone();
    target.property_changed(move |e| {
        assert_eq!(e.property(), Class1::foo_property().as_property());
        assert_eq!(e.get_old_and_new_value::<String>(), ("foodefault".to_string(), "newvalue".to_string()));
        assert_eq!(e.priority(), BindingPriority::LocalValue);
        r.set(r.get() + 1);
    }).detach();
    target.set_value(Class1::foo_property(), "newvalue".to_string());
    assert_eq!(target.get_value(Class1::foo_property()), "newvalue");
    assert_eq!(raised.get(), 1);
    // Setting the same value does not raise.
    target.set_value(Class1::foo_property(), "newvalue".to_string());
    assert_eq!(raised.get(), 1);
    assert_eq!(*target.changes.borrow(), vec!["Foo".to_string()]);
}

#[test]
fn clear_value_reverts_to_default() {
    let target = Class1::new();
    target.set_value(Class1::foo_property(), "newvalue".to_string());
    assert!(target.is_set(Class1::foo_property()));
    target.clear_value(Class1::foo_property());
    assert!(!target.is_set(Class1::foo_property()));
    assert_eq!(target.get_value(Class1::foo_property()), "foodefault");
}

#[test]
fn untyped_unset_at_style_priority_clears_only_a_direct_property() {
    let target = Class1::new();
    let styled = Class1::foo_property();
    let direct = Class1::direct_property();
    target.set_value(styled, "local".to_owned());

    target.set_value_untyped(styled, &UnsetValueType, BindingPriority::Style);
    target.set_value_untyped(direct, &UnsetValueType, BindingPriority::Style);

    assert_eq!(target.get_value(styled), "local");
    assert_eq!(target.get_direct_value(direct), "");
}

#[test]
fn virtual_dispatch_and_inherited_overrides() {
    let c2 = Class2::new();
    assert_eq!(c2.describe(), "class2:class1");
    let c1: Ref<Class1> = c2.clone().upcast();
    assert_eq!(c1.describe(), "class2:class1");
    assert!(c1.cast::<Class2>().is_some());
    assert!(Class1::new().cast::<Class2>().is_none());
    assert_eq!(c1.get_type().name(), "Class2");
    // The intermediate override of on_property_changed in Class1 is inherited.
    c2.set_value(Class1::foo_property(), "x".to_string());
    assert_eq!(*c2.changes.borrow(), vec!["Foo".to_string()]);
}

#[test]
fn style_priority_value_is_overridden_by_local_value_and_restored() {
    let target = Class1::new();
    let style = target.set_value_with_priority(Class1::foo_property(), "style".to_string(), BindingPriority::Style);
    assert_eq!(target.get_value(Class1::foo_property()), "style");
    target.set_value(Class1::foo_property(), "local".to_string());
    assert_eq!(target.get_value(Class1::foo_property()), "local");
    target.clear_value(Class1::foo_property());
    assert_eq!(target.get_value(Class1::foo_property()), "style");
    style.unwrap().dispose();
    assert_eq!(target.get_value(Class1::foo_property()), "foodefault");
}

#[test]
fn animation_value_overrides_local_value_and_base_value_is_kept() {
    let target = Class1::new();
    target.set_value(Class1::foo_property(), "local".to_string());
    let anim = target.set_value_with_priority(Class1::foo_property(), "anim".to_string(), BindingPriority::Animation);
    assert_eq!(target.get_value(Class1::foo_property()), "anim");
    assert!(target.is_animating(Class1::foo_property()));
    assert_eq!(target.get_base_value(Class1::foo_property()), Some("local".to_string()));
    anim.unwrap().dispose();
    assert_eq!(target.get_value(Class1::foo_property()), "local");
    assert!(!target.is_animating(Class1::foo_property()));
}

#[test]
fn inherited_value_flows_to_children_and_raises() {
    let parent = Class1::new();
    let child = Class1::new();
    let grandchild = Class1::new();
    child.set_inheritance_parent(&parent);
    grandchild.set_inheritance_parent(&child);
    assert_eq!(grandchild.get_value(Class1::baz_property()), "bazdefault");

    parent.set_value(Class1::baz_property(), "changed".to_string());
    assert_eq!(child.get_value(Class1::baz_property()), "changed");
    assert_eq!(grandchild.get_value(Class1::baz_property()), "changed");
    assert_eq!(*grandchild.changes.borrow(), vec!["Baz".to_string()]);

    child.set_value(Class1::baz_property(), "child".to_string());
    assert_eq!(grandchild.get_value(Class1::baz_property()), "child");
    assert_eq!(parent.get_value(Class1::baz_property()), "changed");

    child.clear_value(Class1::baz_property());
    assert_eq!(grandchild.get_value(Class1::baz_property()), "changed");

    grandchild.set_inheritance_parent(None);
    assert_eq!(grandchild.get_value(Class1::baz_property()), "bazdefault");
}

#[test]
fn setting_inheritance_parent_raises_for_inherited_values() {
    let parent = Class1::new();
    parent.set_value(Class1::baz_property(), "changed".to_string());
    let child = Class1::new();
    child.set_inheritance_parent(&parent);
    assert_eq!(child.get_value(Class1::baz_property()), "changed");
    assert_eq!(*child.changes.borrow(), vec!["Baz".to_string()]);
}

#[test]
fn coercion_and_validation() {
    let target = Class1::new();
    target.set_value(Class1::qux_property(), 150);
    assert_eq!(target.get_value(Class1::qux_property()), 100);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        target.set_value(Class1::qux_property(), -1);
    }));
    assert!(result.is_err());
}

#[test]
fn direct_property_get_set_and_untyped_access() {
    let target = Class1::new();
    assert_eq!(target.get_direct_value(Class1::direct_property()), "initial");
    target.set_direct_value(Class1::direct_property(), "new".to_string());
    assert_eq!(target.get_direct_value(Class1::direct_property()), "new");
    assert_eq!(*target.changes.borrow(), vec!["Direct".to_string()]);

    let boxed = target.get_value_untyped(Class1::direct_property().as_property());
    assert_eq!(boxed.downcast_ref::<String>().unwrap(), "new");
    target.set_value_untyped(Class1::foo_property().as_property(), &"untyped".to_string(), BindingPriority::LocalValue);
    assert_eq!(target.get_value(Class1::foo_property()), "untyped");

    // Direct property declared on Class1 works on a derived class.
    let c2 = Class2::new();
    c2.set_direct_value(Class1::direct_property(), "derived".to_string());
    assert_eq!(c2.get_direct_value(Class1::direct_property()), "derived");
}

#[test]
fn local_value_binding_updates_and_completion_clears() {
    let target = Class1::new();
    let source: LightweightSubject<String> = LightweightSubject::new();
    let observable: Rc<dyn IObservable<String>> = Rc::new(source.clone());
    target.bind(Class1::foo_property(), observable, BindingPriority::LocalValue);
    assert_eq!(target.get_value(Class1::foo_property()), "foodefault");
    source.on_next("first".to_string());
    assert_eq!(target.get_value(Class1::foo_property()), "first");
    source.on_next("second".to_string());
    assert_eq!(target.get_value(Class1::foo_property()), "second");
    source.on_completed();
    assert_eq!(target.get_value(Class1::foo_property()), "foodefault");
}

#[test]
fn style_binding_is_overridden_by_local_value() {
    let target = Class1::new();
    let source: LightweightSubject<String> = LightweightSubject::new();
    let observable: Rc<dyn IObservable<String>> = Rc::new(source.clone());
    let binding = target.bind(Class1::foo_property(), observable, BindingPriority::Style);
    source.on_next("style".to_string());
    assert_eq!(target.get_value(Class1::foo_property()), "style");
    target.set_value(Class1::foo_property(), "local".to_string());
    source.on_next("style2".to_string());
    assert_eq!(target.get_value(Class1::foo_property()), "local");
    target.clear_value(Class1::foo_property());
    assert_eq!(target.get_value(Class1::foo_property()), "style2");
    binding.dispose();
    assert_eq!(target.get_value(Class1::foo_property()), "foodefault");
}

#[test]
fn set_current_value_keeps_priority() {
    let target = Class1::new();
    let style = target.set_value_with_priority(Class1::foo_property(), "style".to_string(), BindingPriority::Style);
    target.set_current_value(Class1::foo_property(), "current".to_string());
    assert_eq!(target.get_value(Class1::foo_property()), "current");
    target.clear_value(Class1::foo_property());
    assert_eq!(target.get_value(Class1::foo_property()), "style");
    drop(style);
}

#[test]
fn property_changed_observable_and_registry() {
    let seen = Rc::new(Cell::new(0));
    let s = seen.clone();
    let sub = Class1::foo_property().changed().add_class_handler::<Class2>(move |_, _| s.set(s.get() + 1));
    Class1::new().set_value(Class1::foo_property(), "a".to_string());
    assert_eq!(seen.get(), 0);
    Class2::new().set_value(Class1::foo_property(), "a".to_string());
    assert_eq!(seen.get(), 1);
    sub.dispose();

    let registry = FerroPropertyRegistry::instance();
    let _ = (Class1::baz_property(), Class1::qux_property(), Class1::direct_property());
    assert!(registry.find_registered(Class2::TYPE, "Foo").is_some());
    assert!(registry.find_registered(Class2::TYPE, "Direct").is_some());
    assert!(registry.find_registered(FerroObject::TYPE, "Foo").is_none());
}

#[test]
fn objects_report_the_dispatcher_of_their_thread() {
    use crate::threading::Dispatcher;
    use std::sync::Arc;

    let _scope = Dispatcher::unit_test_scope();
    let dispatcher = Dispatcher::current_dispatcher();
    let object = FerroObject::new();
    assert!(Arc::ptr_eq(object.dispatcher(), &dispatcher));
    assert!(object.check_access());
    object.verify_access();
    // Derived classes reach the accessors through the base object.
    assert!(Arc::ptr_eq(Class2::new().dispatcher(), &dispatcher));

    // The dispatcher is kept, like the field of the reference implementation.
    Dispatcher::reset_for_unit_tests();
    let replacement = Dispatcher::current_dispatcher();
    assert!(!Arc::ptr_eq(&replacement, &dispatcher));
    assert!(Arc::ptr_eq(object.dispatcher(), &dispatcher));
    assert!(Arc::ptr_eq(FerroObject::new().dispatcher(), &replacement));
}

// Native borrowed reads are deliberately separate from the cloning property getter.
mod borrowed_values {
    use super::*;

    #[derive(PartialEq)]
    struct Counted {
        clones: Rc<Cell<usize>>,
        text: String,
    }

    crate::styled_value!(Counted);
    impl Clone for Counted {
        fn clone(&self) -> Self {
            self.clones.set(self.clones.get() + 1);
            Self { clones: self.clones.clone(), text: self.text.clone() }
        }
    }
    ferro_property!(fn counted_property() -> StyledProperty<Counted> {
        FerroProperty::register::<Class1, _>("BorrowedCounted", Counted {
            clones: Rc::new(Cell::new(0)), text: String::new(),
        })
    });

    #[test]
    fn borrowed_reads_do_not_clone_payloads_and_allow_other_property_access() {
        let object = Class1::new();
        let clones = Rc::new(Cell::new(0));
        object.set_value(counted_property(), Counted { clones: clones.clone(), text: "😀".repeat(8192) });
        clones.set(0);
        for _ in 0..64 { std::hint::black_box(object.get_value(counted_property())); }
        assert_eq!(clones.get(), 64);
        clones.set(0);
        for _ in 0..64 {
            let bytes = object.with_value(counted_property(), |value| {
                object.set_value(Class1::foo_property(), "other property".into());
                value.text.len()
            });
            assert_eq!(bytes, 32768);
        }
        assert_eq!(clones.get(), 0);
    }

    #[test]
    fn borrowed_reads_follow_default_style_current_local_clear_and_inheritance() {
        let parent = Class1::new();
        let object = Class1::new();
        object.set_inheritance_parent(&parent);
        let property = Class1::baz_property();
        let read = || object.with_value(property, |value| value.clone());
        assert_eq!(read(), object.get_value(property));
        parent.set_value(property, "inherited".into());
        assert_eq!(read(), "inherited");
        let style = object.set_value_with_priority(property, "style".into(), BindingPriority::Style).unwrap();
        assert_eq!(read(), "style");
        object.set_current_value(property, "current".into());
        assert_eq!(read(), "current");
        object.set_value(property, "local".into());
        assert_eq!(read(), "local");
        object.clear_value(property);
        assert_eq!(read(), "style");
        style.dispose();
        assert_eq!(read(), "inherited");
        parent.clear_value(property);
        assert_eq!(read(), "bazdefault");
    }

    #[test]
    fn same_value_mutation_panics_and_releases_the_read_borrow() {
        let object = Class1::new();
        object.set_value(Class1::foo_property(), "initial".into());
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            object.with_value(Class1::foo_property(), |_| object.set_value(Class1::foo_property(), "nested".into()));
        }));
        assert!(result.is_err());
        object.set_value(Class1::foo_property(), "after".into());
        assert_eq!(object.with_value(Class1::foo_property(), String::len), 5);
    }
}

#[test]
fn instance_data_preserves_slots_identity_and_reentrant_old_value_drops() {
    use std::{cell::Cell, rc::Rc};
    struct Slot {
        owner: crate::WeakRef<FerroObject>,
        drops: Rc<Cell<usize>>,
    }
    impl Drop for Slot {
        fn drop(&mut self) {
            let owner = self.owner.upgrade().unwrap();
            assert_eq!(*owner.instance_data::<usize>().unwrap(), 27);
            owner.set_instance_data(Some(Rc::new(31_i32)));
            self.drops.set(self.drops.get() + 1);
        }
    }
    let owner = FerroObject::new();
    let drops = Rc::new(Cell::new(0));
    owner.set_instance_data(Some(Rc::new(27_usize)));
    owner.set_instance_data(Some(Rc::new(Slot {
        owner: owner.to_weak(),
        drops: drops.clone(),
    })));
    owner.set_instance_data::<Slot>(None);
    assert_eq!(drops.get(), 1);
    assert_eq!(*owner.instance_data::<i32>().unwrap(), 31);
    assert!(owner.instance_data::<Slot>().is_none());
    owner.set_instance_data::<usize>(None);
    owner.set_instance_data::<i32>(None);
    assert_eq!(drops.get(), 1);
}

/// The object-owned data slots live in the rare part of the value store, not in every object: an
/// object is as large as before the slots existed. The size is that of the build that ships: what
/// the debug build of hot reload adds (`DEVELOPMENT_OBJECT_BYTES`) is taken off. A build with
/// tagged weak references (the tracing of leak tests) adds a word to every weak handle and is not
/// measured.
#[test]
#[cfg(all(target_pointer_width = "64", not(feature = "tagged-weak-references")))]
fn instance_data_adds_nothing_to_an_object() {
    assert_eq!(
        std::mem::size_of::<FerroObject>() - crate::DEVELOPMENT_OBJECT_BYTES,
        FERRO_OBJECT_SIZE,
        "size_of::<FerroObject>() without the fields of a development build"
    );
    let owner = FerroObject::new();
    // Asking for, or removing, a slot of an object that never held one allocates nothing.
    assert!(owner.instance_data::<u8>().is_none());
    assert!(owner.set_instance_data::<u8>(None).is_none());
    assert!(!owner.values_have_rare_part());
    owner.set_instance_data(Some(Rc::new(3_u8)));
    assert_eq!(*owner.instance_data::<u8>().unwrap(), 3);
    assert!(owner.values_have_rare_part());
}

/// The bytes of a `FerroObject` on a 64-bit target: 248 before the slots, 216 since its
/// inheritance children are made with the first one (section 9.107), and 208 since
/// `CompactValueStore` stores 8 inline property slots with a lazy rare overflow box, whose
/// word is the state of the styles of an element that has no such box.
#[cfg(all(target_pointer_width = "64", not(feature = "tagged-weak-references")))]
const FERRO_OBJECT_SIZE: usize = 184;

#[test]
fn dropping_the_property_changed_guard_unsubscribes_and_detach_keeps_it() {
    // #1911: the guard ends the subscription when it is dropped.
    let target = Class1::new();
    let count = Rc::new(Cell::new(0));
    let counter = count.clone();
    let guard = target.property_changed(move |_| counter.set(counter.get() + 1));
    target.set_value(Class1::foo_property(), "one".to_string());
    assert_eq!(1, count.get());
    drop(guard);
    target.set_value(Class1::foo_property(), "two".to_string());
    assert_eq!(1, count.get());

    // A detached handle keeps the handler until it is disposed.
    let counter = count.clone();
    let handle = target.property_changed(move |_| counter.set(counter.get() + 1)).detach();
    target.set_value(Class1::foo_property(), "three".to_string());
    assert_eq!(2, count.get());
    handle.dispose();
    target.set_value(Class1::foo_property(), "four".to_string());
    assert_eq!(2, count.get());
}

#[test]
fn property_changed_for_filters_and_preserves_interleaved_order_and_hears_inherited() {
    let foo_id = Class1::foo_property().id();
    let baz_prop = Class1::baz_property();
    let baz_id = baz_prop.id();

    // Test `hears_inherited` on a plain FerroObject (ChangeHandlerLayer::Absent).
    let plain = FerroObject::new();
    let sub_plain_foo = plain.property_changed_for(foo_id, |_| {});
    assert!(!plain.hears_inherited(baz_prop));

    let sub_plain_baz = plain.property_changed_for(baz_id, |_| {});
    assert!(plain.hears_inherited(baz_prop));
    sub_plain_baz.dispose();
    assert!(!plain.hears_inherited(baz_prop));

    let sub_plain_wild = plain.property_changed(|_| {});
    assert!(plain.hears_inherited(baz_prop));
    sub_plain_wild.dispose();
    assert!(!plain.hears_inherited(baz_prop));
    sub_plain_foo.dispose();

    // Interleave wildcard + filtered listeners and verify exact registration order is preserved.
    let target = Class1::new();
    let log = Rc::new(RefCell::new(Vec::<(&'static str, u32)>::new()));
    let l1 = log.clone();
    let sub_foo = target.property_changed_for(foo_id, move |e| {
        l1.borrow_mut().push(("foo", e.property().id()));
    });
    let l2 = log.clone();
    let sub_wild = target.property_changed(move |e| {
        l2.borrow_mut().push(("wild", e.property().id()));
    });
    let l3 = log.clone();
    let sub_foo2 = target.property_changed_for(foo_id, move |e| {
        l3.borrow_mut().push(("foo2", e.property().id()));
    });
    let l4 = log.clone();
    let sub_baz = target.property_changed_for(baz_id, move |e| {
        l4.borrow_mut().push(("baz", e.property().id()));
    });

    target.set_value(Class1::foo_property(), "hello".to_string());
    assert_eq!(*log.borrow(), vec![("foo", foo_id), ("wild", foo_id), ("foo2", foo_id)]);

    log.borrow_mut().clear();
    target.set_value(Class1::baz_property(), "world".to_string());
    assert_eq!(*log.borrow(), vec![("wild", baz_id), ("baz", baz_id)]);

    sub_wild.dispose();

    log.borrow_mut().clear();
    target.set_value(Class1::foo_property(), "again".to_string());
    assert_eq!(*log.borrow(), vec![("foo", foo_id), ("foo2", foo_id)]);

    sub_foo.dispose();
    sub_foo2.dispose();
    sub_baz.dispose();
}

/// What an object has is released once each when it ends: values in its places and beyond them, handlers of a few and of many, an object kept for it, alone
/// and together, and also where the drop of one writes to the object, ends another object, or both. An object without any of it looks for nothing.
#[test]
fn what_an_object_has_is_released_once_when_it_ends() {
    use crate::property_store::LOOKED_FOR;
    use std::rc::Weak;

    /// Something that counts how often it was released, and does what a program does as it goes.
    struct Held {
        index: usize,
        released: Rc<RefCell<Vec<u32>>>,
        does: RefCell<Option<Box<dyn FnOnce()>>>,
    }
    impl PartialEq for Held {
        fn eq(&self, other: &Self) -> bool {
            std::ptr::eq(self, other)
        }
    }
    impl std::fmt::Debug for Held {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            self.index.fmt(f)
        }
    }
    impl Drop for Held {
        fn drop(&mut self) {
            if let Some(does) = self.does.take() {
                does();
            }
            self.released.borrow_mut()[self.index] += 1;
        }
    }
    type Value = Option<Rc<Held>>;

    #[repr(C)]
    struct Owner {
        base: StyledElement,
    }
    ferro_class!(Owner: StyledElement);
    ferro_impl_classes!(Owner: FerroObjectImpl, StyledElementImpl);
    impl Owner {
        fn new() -> Ref<Self> {
            instantiate(Self { base: StyledElement::construct() })
        }
    }
    // More than an object has places for; the first ones are inherited.
    const NAMES: [&str; 12] = ["P0", "P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8", "P9", "P10", "P11"];
    let properties: Vec<&'static StyledProperty<Value>> = NAMES
        .iter()
        .enumerate()
        .map(|(index, name)| FerroProperty::register_with::<Owner, Value>(name, StyledPropertyOptions::new(None).inherits(index < 3)))
        .collect();
    let holders = |properties: &[&'static StyledProperty<Value>]| properties.iter().map(|property| property.as_property().holders()).sum::<u32>();

    let released: Rc<RefCell<Vec<u32>>> = Rc::default();
    let held = |does: Option<Box<dyn FnOnce()>>| {
        let index = released.borrow().len();
        released.borrow_mut().push(0);
        Rc::new(Held { index, released: released.clone(), does: RefCell::new(does) })
    };

    drop(Owner::new());
    LOOKED_FOR.set(0);
    drop(Owner::new());
    assert_eq!(LOOKED_FOR.get(), 0, "it has no value, no state of styles and nothing from a template");

    let mut random = 0x2545_f491_4f6c_dd1d_u64;
    let mut below = move |end: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random >> 16) as usize % end
    };
    let (mut writes, mut ended_with_all) = (0, 0);
    for round in 0..3_000 {
        let owner = Owner::new();
        let mut set: Vec<Option<Weak<Held>>> = vec![None; properties.len()];
        let mut handlers: Vec<(u64, Weak<Held>)> = Vec::new();
        // None, values alone, handlers alone, both, and with an object that is kept for it.
        let (has_values, has_handlers, has_kept) = (round & 1 != 0, round & 2 != 0, round & 4 != 0);
        let many = below(8) == 0;
        for _ in 0..below(if many { 120 } else { 14 }) {
            // What one does as it goes: it writes another value to the object or takes one away, removes a handler, or ends an object with values.
            let does = (below(4) == 0).then(|| {
                let (weak, property, what) = (owner.downgrade(), properties[below(properties.len())], below(4));
                let (inner, token) = (held(None), handlers.first().map(|(token, _)| *token));
                Box::new(move || match (weak.upgrade(), what) {
                    (Some(owner), 0) => owner.set_value(property, Some(inner)),
                    (Some(owner), 1) => owner.clear_value(property),
                    (Some(owner), 2) => drop(token.map(|token| owner.remove_resources_changed_handler(token))),
                    _ => {
                        let other = Owner::new();
                        other.set_value(property, Some(inner.clone()));
                        other.add_resources_changed_handler(Rc::new(move |_| _ = &inner));
                    }
                }) as Box<dyn FnOnce()>
            });
            writes += usize::from(does.is_some());
            match below(5) {
                0 | 1 if has_values => {
                    let at = below(properties.len());
                    let value = held(does);
                    set[at] = Some(Rc::downgrade(&value));
                    owner.set_value(properties[at], Some(value));
                }
                2 if has_values => owner.clear_value(properties[below(properties.len())]),
                3 if has_handlers => {
                    let value = held(does);
                    handlers.push((0, Rc::downgrade(&value)));
                    let token = owner.add_resources_changed_handler(Rc::new(move |_| _ = &value));
                    handlers.last_mut().expect("just added").0 = token;
                }
                4 if has_handlers && !handlers.is_empty() => {
                    let (token, _) = handlers.swap_remove(below(handlers.len()));
                    owner.remove_resources_changed_handler(token);
                }
                _ => {}
            }
        }
        if has_kept {
            owner.set_instance_data(Some(held(None)));
        }
        assert!(released.borrow().iter().all(|count| *count < 2));
        let there = set.iter().flatten().chain(handlers.iter().map(|(_, value)| value)).filter(|value| value.strong_count() > 0).count();
        ended_with_all += usize::from(there > 1 && has_values && has_handlers && has_kept);
        drop(owner);
        assert!(released.borrow().iter().all(|count| *count == 1), "round {round}: {:?}", released.borrow());
        assert_eq!(holders(&properties), 0, "round {round}");
        released.borrow_mut().clear();
    }
    assert!(writes > 1_000 && ended_with_all > 100, "{writes}, {ended_with_all}");
}
