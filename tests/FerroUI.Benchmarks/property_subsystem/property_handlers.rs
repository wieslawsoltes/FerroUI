//! A change of a property by how many handlers the property has: none, as most have, one, and five, each for the class of
//! the object that changes. Every change gives the object the other of two numbers.

use crate::harness::Registry;
use ferroui_base::reactive::Subscription;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, FerroObject, FerroObjectImpl, FerroProperty, Ref,
    StyledProperty,
};
use std::cell::Cell;
use std::rc::Rc;

const CHANGES: usize = 1_000;

pub struct PropertyHandlers {
    target: Ref<Heard>,
    property: &'static StyledProperty<i32>,
    /// The handlers, which are taken back with the case.
    _handlers: Vec<Subscription>,
    told: Rc<Cell<usize>>,
    count: usize,
}

impl PropertyHandlers {
    fn new(count: usize) -> Self {
        let property = match count {
            0 => Heard::by_none_property(),
            1 => Heard::by_one_property(),
            _ => Heard::by_five_property(),
        };
        let told = Rc::new(Cell::new(0));
        let handler = |told: &Rc<Cell<usize>>| {
            let told = told.clone();
            property.changed().add_class_handler::<Heard>(move |_, _| told.set(told.get() + 1))
        };
        let handlers = (0..count).map(|_| handler(&told)).collect();
        let mut this = Self { target: Heard::new(), property, _handlers: handlers, told, count };
        this.change();
        this
    }

    fn change(&mut self) {
        self.told.set(0);
        for number in 0..CHANGES {
            self.target.set_value(self.property, (number & 1) as i32 + 1);
        }
        if self.told.get() != CHANGES * self.count {
            panic!("Invalid benchmark state: {} handlers were told {} times", self.count, self.told.get());
        }
    }
}

/// The object whose properties have handlers.
#[repr(C)]
pub struct Heard {
    base: FerroObject,
}

ferro_class!(Heard: FerroObject);
ferro_impl_classes!(Heard: FerroObjectImpl);

ferro_properties! {
    impl Heard {
        pub fn by_none_property() -> StyledProperty<i32> {
            FerroProperty::register::<Heard, _>("ByNone", 0)
        }

        pub fn by_one_property() -> StyledProperty<i32> {
            FerroProperty::register::<Heard, _>("ByOne", 0)
        }

        pub fn by_five_property() -> StyledProperty<i32> {
            FerroProperty::register::<Heard, _>("ByFive", 0)
        }
    }
}

impl Heard {
    pub fn new() -> Ref<Self> {
        instantiate(Self { base: FerroObject::construct() })
    }
}

pub fn register(registry: &mut Registry) {
    let mut class = registry.class("property_subsystem", "PropertyHandlers").min_iteration_time(200);
    for count in [0, 1, 5] {
        class
            .benchmark("change", format!("Handlers={count}"), move || PropertyHandlers::new(count), PropertyHandlers::change)
            .operations_per_invoke(CHANGES as u32);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn smoke() {
        crate::harness::smoke_class(super::register, "PropertyHandlers");
    }
}
