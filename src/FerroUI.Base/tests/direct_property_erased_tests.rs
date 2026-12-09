//! A direct property registered with the class of its owner erased from its type
//! (`FerroProperty::register_direct_erased`, `DirectAccessors`), and one of a value type whose
//! crate compiles the code of its direct properties (`SharedDirectValue`,
//! `FerroProperty::register_direct_shared`).

use crate::data::BindingPriority;
use crate::*;
use std::cell::Cell;
use std::rc::Rc;

/// A value type whose direct properties are registered and set through `SharedDirectValue`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level(i32);

impl SharedDirectValue for Level {
    #[inline(never)]
    fn register_direct_property(
        name: &str,
        accessors: DirectAccessors<Self>,
        unset_value: Self,
    ) -> &'static DirectPropertyBase<Self> {
        FerroProperty::register_direct_erased(name, accessors, unset_value)
    }

    #[inline(never)]
    fn set_direct_cell(
        object: &FerroObject,
        property: &'static DirectPropertyBase<Self>,
        field: &Cell<Self>,
        value: Self,
    ) -> bool {
        object.set_and_raise_cell(property, field, value)
    }
}

#[repr(C)]
pub struct ErasedOwner {
    base: FerroObject,
    count: Cell<i32>,
    level: Cell<Level>,
}

ferro_class!(ErasedOwner: FerroObject);
ferro_impl_classes!(ErasedOwner: FerroObjectImpl);

impl ErasedOwner {
    ferro_property!(pub fn count_property() -> DirectPropertyBase<i32> {
        FerroProperty::register_direct_erased(
            "Count",
            DirectAccessors::new::<ErasedOwner>(|o| o.count(), Some(|o, v| o.set_count(v))),
            -1,
        )
    });

    ferro_property!(pub fn level_property() -> DirectPropertyBase<Level> {
        FerroProperty::register_direct_shared::<ErasedOwner, _>("Level", |o| o.level(), Some(|o, v| o.set_level(v)), Level(0))
    });

    pub fn new() -> Ref<Self> {
        instantiate(Self { base: FerroObject::construct(), count: Cell::new(7), level: Cell::new(Level(1)) })
    }

    pub fn count(&self) -> i32 {
        self.count.get()
    }

    pub fn set_count(&self, value: i32) {
        self.set_and_raise_cell(Self::count_property(), &self.count, value);
    }

    pub fn level(&self) -> Level {
        self.level.get()
    }

    pub fn set_level(&self, value: Level) {
        self.set_and_raise_cell_shared(Self::level_property(), &self.level, value);
    }
}

#[test]
fn an_erased_direct_property_is_a_direct_property_of_the_class_of_its_accessors() {
    let property = ErasedOwner::count_property();

    assert!(property.is_direct());
    assert!(!property.is_read_only());
    assert_eq!(ErasedOwner::TYPE, property.owner_type());
    let found = FerroPropertyRegistry::instance().find_registered(ErasedOwner::TYPE, "Count");
    assert!(found.is_some_and(|found| std::ptr::eq(found, property.as_property())));
}

#[test]
fn an_erased_direct_property_reads_and_writes_the_field_through_the_accessors() {
    let target = ErasedOwner::new();
    let property = ErasedOwner::count_property();

    assert_eq!(7, target.get_direct_value(property));
    target.set_direct_value(property, 3);
    assert_eq!(3, target.count());

    target.set_value_untyped(property.as_property(), &5_i32, BindingPriority::LocalValue);
    assert_eq!(5, target.count());
    assert_eq!(Some(&5), target.get_value_untyped(property.as_property()).downcast_ref::<i32>());

    target.clear_direct_value(property);
    assert_eq!(-1, target.count());
}

#[test]
fn a_shared_direct_property_is_registered_and_set_through_its_value_type() {
    let target = ErasedOwner::new();
    let property = ErasedOwner::level_property();
    let found = FerroPropertyRegistry::instance().find_registered(ErasedOwner::TYPE, "Level");
    assert!(found.is_some_and(|found| std::ptr::eq(found, property.as_property())));
    assert_eq!(ErasedOwner::TYPE, property.owner_type());

    let changes = Rc::new(Cell::new(0));
    let counted = changes.clone();
    let _subscription = property.changed().subscribe(move |_| counted.set(counted.get() + 1));

    assert_eq!(Level(1), target.get_direct_value(property));
    target.set_level(Level(2));
    target.set_level(Level(2));
    assert_eq!(Level(2), target.level());
    assert_eq!(1, changes.get());

    target.set_direct_value(property, Level(4));
    assert_eq!(Level(4), target.level());
    assert_eq!(2, changes.get());
}
