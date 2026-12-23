//! A value that is inherited is looked for at the holders of inherited values, in their slots and effective values alone: neither a template nor a style keeps
//! the value of a property that inherits in another way, so neither is asked, at no holder.

use crate::data::BindingPriority;
use crate::property_store::ValueStore;
use crate::styling::test_support::{set_child, Class1, TestRoot};
use crate::styling::{Selectors, Setter, Style};
use crate::*;
use std::rc::Rc;

fn inheriting<T: StyledValue>(name: &str, default: T) -> &'static StyledProperty<T> {
    FerroProperty::register_with::<Class1, T>(name, StyledPropertyOptions::new(default).inherits(true))
}

/// A property that does not inherit, and has the same bit in the mask of a store as `property`.
fn with_the_bit_of(property: &FerroProperty) -> &'static StyledProperty<f64> {
    let mut others = (0..).map(|number| FerroProperty::register::<Class1, _>(&format!("Beside{}Is{number}", property.name()), 0.0));
    others.find(|other| other.id() % 64 == property.id() % 64).unwrap()
}

#[test]
fn an_inherited_value_is_looked_for_at_its_holders_alone() {
    let (number, text, near) = (inheriting("Number", 0.0), inheriting("Words", String::new()), inheriting("Near", 0.0));
    let beside = [with_the_bit_of(number), with_the_bit_of(text)];
    let all: Vec<_> = (0..7).map(|_| Class1::new()).collect();
    all.windows(2).for_each(|pair| set_child(&pair[0], &pair[1]));
    for holder in &all[1..] {
        holder.set_value(near, 1.0);
        beside.iter().for_each(|other| holder.set_value(other, 1.0));
    }
    let read = |expected: (f64, &str)| {
        let before = ValueStore::given_asked();
        for item in &all {
            assert_eq!((item.get_value(number), item.get_value(text).as_str()), expected);
            assert!(item.with_value(text, |text| text == expected.1));
            assert_eq!(*item.get_value_untyped(number.as_property()).as_any().downcast_ref::<f64>().unwrap(), expected.0);
        }
        assert_eq!(ValueStore::given_asked() - before, 0);
    };
    read((0.0, ""));
    all[0].set_value(number, 3.0);
    all[0].set_value(text, "above".to_string());
    read((3.0, "above"));
    all[0].clear_value(number);
    read((0.0, "above"));
}

#[test]
fn what_a_style_or_a_template_gives_below_itself_is_an_effective_value() {
    let number = inheriting("Number", 0.0);
    let root = TestRoot::new();
    root.styles().add(Style::with_setters(Selectors::of_type::<Class1>().class("given"), [Setter::new(number, 2.0)]));
    let (item, child) = (Class1::new(), Class1::new());
    set_child(&item, &child);
    set_child(&root, &item);
    assert_eq!(child.get_value(number), 0.0);

    item.classes().add("given");
    assert_eq!((item.get_value(number), child.get_value(number)), (2.0, 2.0));
    assert!(item.values().get_effective_value(number.as_property()).is_some());
    item.classes().remove("given");
    assert_eq!((item.get_value(number), child.get_value(number)), (0.0, 0.0));

    item.values().set_template_value(&item, number.as_property(), Rc::new(4.0));
    assert_eq!((item.get_value(number), child.get_value(number)), (4.0, 4.0));
    let given = item.values().get_effective_value(number.as_property()).unwrap();
    assert_eq!(given.priority(), BindingPriority::Template);
}

#[test]
fn a_value_that_is_lent_is_looked_for_where_the_object_has_values_of_the_mask() {
    let words = FerroProperty::register::<Class1, _>("Lent", "none".to_string());
    let beside = with_the_bit_of(words);
    let item = Class1::new();
    let read = |expected: &str| {
        let before = ValueStore::given_asked();
        assert!(item.with_value(words, |words| words == expected));
        ValueStore::given_asked() - before
    };
    assert_eq!(read("none"), 0);
    // The mask cannot tell the two apart, and the value is still that of the property.
    item.set_value(beside, 1.0);
    read("none");
    item.values().set_template_value(&item, words.as_property(), Rc::new("given".to_string()));
    read("given");
    item.set_value(words, "own".to_string());
    assert_eq!(read("own"), 0);
}
