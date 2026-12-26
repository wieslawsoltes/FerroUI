//! Boxes of values that many objects have, one for all of them.
//!
//! What follows a property holds its value in a box, and so does what a template or a style gives. Three kinds of values are the same for every object that has
//! them: the default value of a property, a member of an enumeration, and a truth. Each of these has one box for the thread, made when it is asked for the first time.

use super::hot_value::metadata_generation;
use crate::{BoxedValue, FerroProperty, TypeInfo};
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

/// Boxes by two numbers, in their order.
type Boxes = Vec<((usize, usize), BoxedValue)>;

/// The boxes of default values, by property and class, and the generation of the metadata they are of: other metadata may have other default values.
struct Defaults {
    generation: u32,
    boxes: Boxes,
}

crate::ferro_thread_local! {
    static MEMBERS: RefCell<Boxes> = const { RefCell::new(Vec::new()) };
    static TRUTHS: [OnceCell<BoxedValue>; 2] = const { [const { OnceCell::new() }; 2] };
    static DEFAULTS: RefCell<Defaults> = const { RefCell::new(Defaults { generation: 0, boxes: Vec::new() }) };
}

fn find(boxes: &Boxes, key: (usize, usize)) -> Result<BoxedValue, usize> {
    boxes.binary_search_by_key(&key, |(key, _)| *key).map(|at| boxes[at].1.clone())
}

/// The box of the member at `index` of the enumeration with its table at `members`, which `make` makes where there is none.
pub(crate) fn enum_member(members: usize, index: u32, make: impl FnOnce() -> BoxedValue) -> BoxedValue {
    let key = (members, index as usize);
    let mut make = Some(make);
    let mut made = || make.take().expect("a box is made once")();
    let found = MEMBERS.try_with(|boxes| {
        let mut boxes = boxes.borrow_mut();
        find(&boxes, key).unwrap_or_else(|at| {
            let value = made();
            boxes.insert(at, (key, value.clone()));
            value
        })
    });
    // At the end of the thread there are none any more.
    found.unwrap_or_else(|_| made())
}

/// The box of `value`.
pub(crate) fn truth(value: bool) -> BoxedValue {
    let make = || Rc::new(value) as BoxedValue;
    TRUTHS.try_with(|truths| truths[usize::from(value)].get_or_init(make).clone()).unwrap_or_else(|_| make())
}

/// The default value of a styled property for a class.
pub(crate) fn default_value(property: &'static FerroProperty, class: &'static TypeInfo) -> BoxedValue {
    let key = (property.id() as usize, std::ptr::from_ref(class).addr());
    let generation = metadata_generation();
    let known = DEFAULTS.try_with(|defaults| {
        let defaults = defaults.borrow();
        if defaults.generation == generation { find(&defaults.boxes, key).ok() } else { None }
    });
    if let Ok(Some(value)) = known {
        return value;
    }
    // Outside of the list: the metadata of a class may be made now, and another thread may change some. Then nobody knows which generation the value is
    // of, and it is not kept.
    let value = property.styled_codec().default_value_boxed(class);
    if metadata_generation() != generation {
        return value;
    }
    let before = DEFAULTS.try_with(|defaults| {
        let mut defaults = defaults.borrow_mut();
        let before = if defaults.generation == generation { Vec::new() } else { std::mem::take(&mut defaults.boxes) };
        defaults.generation = generation;
        if let Err(at) = find(&defaults.boxes, key) {
            defaults.boxes.insert(at, (key, value.clone()));
        }
        before
    });
    drop(before);
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{HorizontalAlignment, Layoutable};

    #[test]
    fn a_default_value_has_one_box_until_the_metadata_changes() {
        let property = Layoutable::width_property().as_property();
        // Another test may change metadata at the same time.
        let first = loop {
            let before = metadata_generation();
            let (first, second) = (default_value(property, Layoutable::TYPE), default_value(property, Layoutable::TYPE));
            if metadata_generation() == before {
                assert!(Rc::ptr_eq(&first, &second));
                break first;
            }
        };
        assert!(first.downcast_ref::<f64>().is_some_and(|value| value.is_nan()));
        crate::property_store::advance_metadata_generation();
        assert!(!Rc::ptr_eq(&first, &default_value(property, Layoutable::TYPE)));
    }

    #[test]
    fn a_member_of_an_enumeration_has_one_box() {
        let codec = Layoutable::horizontal_alignment_property().as_property().styled_codec();
        let boxed = |value: HorizontalAlignment| codec.box_value(&value).expect("a value of the property");
        assert!(Rc::ptr_eq(&boxed(HorizontalAlignment::Center), &boxed(HorizontalAlignment::Center)));
        assert!(!Rc::ptr_eq(&boxed(HorizontalAlignment::Center), &boxed(HorizontalAlignment::Left)));
        assert!(boxed(HorizontalAlignment::Center).downcast_ref::<HorizontalAlignment>() == Some(&HorizontalAlignment::Center));
    }
}
