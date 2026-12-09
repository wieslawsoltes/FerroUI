//! A direct property registered with the class of its owner erased from its type
//! (`FerroProperty::register_direct_erased`, `DirectAccessors`).

use crate::data::BindingPriority;
use crate::*;
use std::cell::Cell;

#[repr(C)]
pub struct ErasedOwner {
    base: FerroObject,
    count: Cell<i32>,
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

    pub fn new() -> Ref<Self> {
        instantiate(Self { base: FerroObject::construct(), count: Cell::new(7) })
    }

    pub fn count(&self) -> i32 {
        self.count.get()
    }

    pub fn set_count(&self, value: i32) {
        self.set_and_raise_cell(Self::count_property(), &self.count, value);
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
