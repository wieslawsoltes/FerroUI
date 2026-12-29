//! A write of a local value over the one an object has, by the kind of the value: a number, a structure, a brush, a text,
//! a list, a family of fonts and a value of a type of the program. The value is the other of two, or an equal one again; or it comes and goes.
//! The value is compared with the one that is there and cloned for who is told, and both may be code of a program.

use crate::harness::Registry;
use ferroui_base::data::BindingPriority;
use ferroui_base::media::{Brushes, FontFamily, IBrush};
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, BoxedValue, FerroObject, FerroObjectImpl, FerroProperty, Ref,
    StyledProperty, StyledValue, Thickness,
};
use std::rc::Rc;

const WRITES: usize = 1_000;

/// A value of a type of the program, with something to release.
#[derive(Clone, PartialEq)]
pub struct Named(Rc<str>);

ferroui_base::styled_value!(Named);

pub struct LocalWrites<T: StyledValue> {
    target: Ref<Written>,
    property: &'static StyledProperty<T>,
    values: [T; 2],
    boxed: [BoxedValue; 2],
}

impl<T: StyledValue> LocalWrites<T> {
    fn new(property: &'static StyledProperty<T>, values: [T; 2]) -> Self {
        let target = Written::new();
        // Its slot is between others.
        target.set_value(Written::before_property(), 1);
        target.set_value(property, values[1].clone());
        target.set_value(Written::behind_property(), 1);
        let boxed = values.each_ref().map(|value| -> BoxedValue { Rc::new(value.clone()) });
        Self { target, property, values, boxed }
    }

    /// Takes the value away and writes it again.
    fn write_first(&mut self) {
        for number in 0..WRITES {
            self.target.clear_value(self.property);
            self.target.set_value(self.property, self.values[number & 1].clone());
        }
        if self.target.get_value(self.property) != self.values[1] {
            panic!("Invalid benchmark state: the last value is not there");
        }
    }

    /// Writes a value that is in a box, as markup and a binding give it.
    fn write_boxed(&mut self) {
        for number in 0..WRITES {
            let _ = self.target.set_value_untyped(self.property.as_property(), self.boxed[number & 1].as_any(), BindingPriority::LocalValue);
        }
        if self.target.get_value(self.property) != self.values[1] {
            panic!("Invalid benchmark state: the last value is not there");
        }
    }

    /// The value is lent to a reader before: one of a single word that has something to release is in an effective value from then on, not in a slot.
    fn lent(self) -> Self {
        self.target.with_value(self.property, |_| ());
        self
    }

    fn write(&mut self) {
        for number in 0..WRITES {
            self.target.set_value(self.property, self.values[number & 1].clone());
        }
        if self.target.get_value(self.property) != self.values[1] {
            panic!("Invalid benchmark state: the last value is not there");
        }
    }
}

#[repr(C)]
pub struct Written {
    base: FerroObject,
}

ferro_class!(Written: FerroObject);
ferro_impl_classes!(Written: FerroObjectImpl);

ferro_properties! {
    impl Written {
        pub fn before_property() -> StyledProperty<i32> {
            FerroProperty::register::<Written, _>("Before", 0)
        }

        pub fn behind_property() -> StyledProperty<i32> {
            FerroProperty::register::<Written, _>("Behind", 0)
        }

        pub fn number_property() -> StyledProperty<f64> {
            FerroProperty::register::<Written, _>("Number", 0.0)
        }

        pub fn structure_property() -> StyledProperty<Thickness> {
            FerroProperty::register::<Written, _>("Structure", Thickness::uniform(0.0))
        }

        pub fn brush_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<Written, _>("Brush", None)
        }

        pub fn text_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<Written, _>("Text", None)
        }

        pub fn list_property() -> StyledProperty<Vec<f64>> {
            FerroProperty::register::<Written, _>("List", Vec::new())
        }

        pub fn names_property() -> StyledProperty<Vec<String>> {
            FerroProperty::register::<Written, _>("Names", Vec::new())
        }

        pub fn boxed_list_property() -> StyledProperty<Box<Vec<Named>>> {
            FerroProperty::register::<Written, _>("BoxedList", Box::default())
        }

        pub fn optional_list_property() -> StyledProperty<Option<Vec<f64>>> {
            FerroProperty::register::<Written, _>("OptionalList", None)
        }

        pub fn family_property() -> StyledProperty<FontFamily> {
            FerroProperty::register::<Written, _>("Family", FontFamily::new("Zero"))
        }

        pub fn own_property() -> StyledProperty<Named> {
            FerroProperty::register::<Written, _>("Own", Named("zero".into()))
        }
    }
}

impl Written {
    pub fn new() -> Ref<Self> {
        instantiate(Self { base: FerroObject::construct() })
    }
}

fn add<T: StyledValue>(registry: &mut Registry, name: &str, property: fn() -> &'static StyledProperty<T>, values: fn() -> [T; 2]) {
    let mut class = registry.class("property_subsystem", "LocalWrites").min_iteration_time(200);
    for is_same in [false, true] {
        let new = move || {
            let [one, other] = values();
            LocalWrites::new(property(), if is_same { [other.clone(), other] } else { [one, other] })
        };
        class
            .benchmark("write", format!("Value={name}, Same={is_same}"), new, LocalWrites::write)
            .operations_per_invoke(WRITES as u32);
        class
            .benchmark("write_lent", format!("Value={name}, Same={is_same}"), move || new().lent(), LocalWrites::write)
            .operations_per_invoke(WRITES as u32);
        class
            .benchmark("write_boxed", format!("Value={name}, Same={is_same}"), new, LocalWrites::write_boxed)
            .operations_per_invoke(WRITES as u32);
    }
    class
        .benchmark("write_first", format!("Value={name}"), move || LocalWrites::new(property(), values()), LocalWrites::write_first)
        .operations_per_invoke(WRITES as u32);
}

pub fn register(registry: &mut Registry) {
    add(registry, "Number", Written::number_property, || [1.0, 2.0]);
    add(registry, "Structure", Written::structure_property, || [1.0, 2.0].map(Thickness::uniform));
    add(registry, "Brush", Written::brush_property, || [Brushes::red(), Brushes::blue()].map(|brush| Some(brush as Rc<dyn IBrush>)));
    add(registry, "Text", Written::text_property, || ["one", "two"].map(|text| Some(text.to_string())));
    add(registry, "List", Written::list_property, || [vec![1.0, 2.0], vec![1.0, 3.0]]);
    add(registry, "Names", Written::names_property, || [["one", "two"], ["one", "three"]].map(|names| names.map(String::from).to_vec()));
    add(registry, "BoxedList", Written::boxed_list_property, || {
        [["one", "two"], ["one", "three"]].map(|names| Box::new(names.map(|name| Named(name.into())).to_vec()))
    });
    add(registry, "OptionalList", Written::optional_list_property, || [vec![1.0, 2.0], vec![1.0, 3.0]].map(Some));
    add(registry, "Family", Written::family_property, || ["One", "Two"].map(FontFamily::new));
    add(registry, "Own", Written::own_property, || ["one", "two"].map(|name| Named(name.into())));
}

#[cfg(test)]
mod tests {
    #[test]
    fn smoke() {
        crate::harness::smoke_class(super::register, "LocalWrites");
    }
}
