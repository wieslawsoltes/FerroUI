//! A value of a type few properties have is kept in memory of its own. The next value of the property takes its place there, while nobody else has it.

use crate::data::BindingPriority;
use crate::styling::test_support::Class1;
use crate::*;
use std::cell::RefCell;
use std::fmt::Debug;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

/// A value that starts where a vector register does, and one that is nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(align(32))]
struct Aligned(u8, u32);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Nothing;

crate::styled_value!(shared Aligned, Nothing);

/// The value of a property as the store has it: one more has it then.
fn stored<T: StyledValue>(item: &FerroObject, property: &'static StyledProperty<T>) -> StoredShared {
    fn of<S: StyledValue>(item: &FerroObject, id: u32) -> Option<S> {
        item.values().read_slot(id).or_else(|| item.values().read_effective(id))
    }
    let is_optional = std::any::TypeId::of::<T::Storage>() == std::any::TypeId::of::<Option<StoredShared>>();
    let stored = if is_optional { of::<Option<StoredShared>>(item, property.id()).flatten() } else { of(item, property.id()) };
    stored.expect("the property has a value of its own memory")
}

/// Moves the value of a property out of its slot into an effective value, as whoever has more to say of it than what it is does.
pub(super) fn moved_out(item: &FerroObject, property: &'static FerroProperty) {
    assert!(item.values().get_or_promote_effective_value(item, property).is_some());
}

/// An object whose property has a value in a slot, or in an effective value.
fn written<T: StyledValue>(property: &'static StyledProperty<T>, value: T, has_slot: bool) -> Ref<Class1> {
    let item = Class1::new();
    item.set_value(property, value);
    if !has_slot {
        moved_out(&item, property);
    }
    assert_eq!(item.values().has_inline_slot(property), has_slot);
    item
}

/// Where the value is, of the type `V`.
fn place<V: 'static, T: StyledValue>(item: &FerroObject, property: &'static StyledProperty<T>) -> *const V {
    stored(item, property).get::<V>()
}

#[test]
fn the_next_value_takes_the_place_of_the_one_before() {
    fn check<V: 'static, T: StyledValue + Debug>(name: &str, value: impl Fn(u32) -> T) {
        let property = FerroProperty::register::<Class1, _>(name, value(0));
        for has_slot in [true, false] {
            check_one::<V, T>(&format!("{name}, has a slot {has_slot}"), property, &written(property, value(1), has_slot), &value);
        }
    }
    fn check_one<V: 'static, T: StyledValue + Debug>(name: &str, property: &'static StyledProperty<T>, item: &FerroObject, value: &impl Fn(u32) -> T) {
        let first = place::<V, T>(item, property);
        // An equal one, another one, and an equal one of that.
        for number in [1, 2, 2, 3] {
            let new = value(number);
            item.set_value(property, new.clone());
            assert_eq!(place::<V, T>(item, property), first, "{name}, {number}");
            assert_eq!(item.get_value(property), new, "{name}, {number}");
        }
        // From a box, as markup and a binding write it.
        for number in [3, 4, 5, 5] {
            let new: BoxedValue = Rc::new(value(number));
            if number == 5 {
                property.as_property().styled_codec().set_local_boxed(item, new);
            } else {
                assert!(item.set_value_untyped(property.as_property(), (*new).as_any(), BindingPriority::LocalValue).is_none(), "{name}, {number}");
            }
            assert_eq!(place::<V, T>(item, property), first, "{name}, {number} from a box");
            assert_eq!(item.get_value(property), value(number), "{name}, {number} from a box");
        }
        item.clear_value(property);
        assert_eq!(item.get_value(property), value(0), "{name}, cleared");
    }
    check::<Vec<u32>, _>("PlaceOfAList", |number| vec![7_u32; number as usize]);
    check::<Vec<String>, _>("PlaceOfNames", |number| vec![number.to_string(), "name".into()]);
    check::<Box<Vec<Rc<u32>>>, _>("PlaceOfABox", |number| Box::new(vec![Rc::new(number)]));
    check::<(f64, String, bool), _>("PlaceOfThree", |number| (f64::from(number), number.to_string(), true));
    check::<Aligned, _>("PlaceOfAnAligned", |number| Aligned(9, number));
    check::<Nothing, _>("PlaceOfNothing", |_| Nothing);
    check::<Vec<u32>, _>("PlaceOfAnOptionalList", |number| Some(vec![7_u32; number as usize]));
}

/// The value that is equal to the one before is another one all the same: it is there after the write, and the one before is released.
#[test]
fn an_equal_value_is_there_after_the_write() {
    #[derive(Clone, Debug)]
    struct Named(u32, Rc<str>);
    impl PartialEq for Named {
        fn eq(&self, other: &Self) -> bool {
            self.0 == other.0
        }
    }
    let property = FerroProperty::register::<Class1, _>("EqualButNamed", Vec::<Named>::new());
    let names = ["first", "second", "third"].map(Rc::<str>::from);
    let item = Class1::new();
    for name in &names {
        item.set_value(property, vec![Named(1, name.clone())]);
        assert_eq!(&*item.get_value(property)[0].1, &**name);
    }
    assert_eq!(names.each_ref().map(Rc::strong_count), [1, 1, 2]);
    item.set_value(property, vec![Named(2, names[0].clone())]);
    assert_eq!(names.each_ref().map(Rc::strong_count), [2, 1, 1]);
    drop(item);
    assert_eq!(names.each_ref().map(Rc::strong_count), [1; 3], "each is released once");
}

#[test]
fn a_value_that_somebody_else_has_stays_as_it_is() {
    let property = FerroProperty::register::<Class1, _>("HadByAnother", vec![0]);
    for has_slot in [true, false] {
        let item = written(property, vec![1], has_slot);
        let held = stored(&item, property);
        for number in [1, 2] {
            item.set_value(property, vec![number]);
            assert_eq!(held.get::<Vec<i32>>(), &[1]);
            assert_ne!(place::<Vec<i32>, _>(&item, property), std::ptr::from_ref(held.get()));
            assert_eq!(item.get_value(property), [number]);
        }
    }
}

/// Who is told of a value writes the property again: both values it is told of stay what they are.
#[test]
fn a_value_that_is_told_stays_while_it_is_written_over() {
    fn check<T: StyledValue + Debug>(name: &str, inherits: bool, value: fn(u32) -> T) {
        let property = FerroProperty::register_with::<Class1, _>(name, StyledPropertyOptions::new(value(0)).inherits(inherits));
        for has_slot in [true, false] {
            check_one(property, value, &written(property, value(1), has_slot), &format!("{name}, has a slot {has_slot}"));
        }
    }
    fn check_one<T: StyledValue + Debug>(property: &'static StyledProperty<T>, value: fn(u32) -> T, item: &FerroObject, name: &str) {
        let told = Rc::new(RefCell::new(Vec::new()));
        let hears = told.clone();
        let _subscription = property.changed().subscribe(move |e| {
            let (old, new) = e.get_old_and_new_value::<T>();
            hears.borrow_mut().push((old.clone(), new.clone()));
            if new == value(2) {
                for number in [3, 3, 4] {
                    e.sender().set_value(property, value(number));
                }
            }
            assert_eq!(e.get_old_and_new_value::<T>(), (old, new), "{}", property.name());
        });
        item.set_value(property, value(2));
        assert_eq!(told.take(), [(1, 2), (2, 3), (3, 4)].map(|(old, new)| (value(old), value(new))), "{name}");
        assert_eq!(item.get_value(property), value(4), "{name}");
    }
    check("WrittenOverList", false, |number| vec![number; 3]);
    check("WrittenOverInheritedList", true, |number| vec![number; 3]);
    check("WrittenOverOptionalList", false, |number| (number != 4).then(|| vec![number.to_string()]));
}

#[test]
fn a_value_is_checked_once_and_a_refused_one_leaves_the_one_before() {
    let checked = Rc::new(RefCell::new(Vec::new()));
    let checks = checked.clone();
    let options = StyledPropertyOptions::new(Vec::new()).validate(move |list: &Vec<u32>| {
        checks.borrow_mut().push(list.clone());
        list.len() < 3
    });
    let property = FerroProperty::register_with::<Class1, _>("CheckedList", options);
    checked.take();
    for has_slot in [true, false] {
        let item = written(property, vec![1], has_slot);
        let first = place::<Vec<u32>, _>(&item, property);
        for (list, now) in [(vec![2, 2], vec![2, 2]), (vec![3; 3], vec![2, 2]), (vec![2, 2], vec![2, 2]), (vec![4], vec![4])] {
            checked.take();
            let written = catch_unwind(AssertUnwindSafe(|| item.set_value(property, list.clone())));
            assert_eq!(written.is_ok(), list.len() < 3, "{list:?}");
            assert_eq!(checked.take(), [list]);
            assert_eq!(item.get_value(property), now);
            assert_eq!(place::<Vec<u32>, _>(&item, property), first);
        }
    }
}

#[test]
fn an_optional_value_comes_and_goes() {
    let property = FerroProperty::register::<Class1, _>("ComesAndGoes", None::<Vec<String>>);
    let list = |name: &str| Some(vec![name.to_string()]);
    let item = Class1::new();
    let told = Rc::new(RefCell::new(Vec::new()));
    let hears = told.clone();
    let _subscription = property.changed().subscribe(move |e| hears.borrow_mut().push(e.get_old_and_new_value::<Option<Vec<String>>>()));
    let values = [list("one"), None, None, list("two"), list("three"), list("three")];
    for value in &values {
        item.set_value(property, value.clone());
        assert_eq!(&item.get_value(property), value);
    }
    let changes = [(None, list("one")), (list("one"), None), (None, list("two")), (list("two"), list("three"))];
    assert_eq!(told.take(), changes);
}

/// A stronger value, a coercion and a base value of its own have a way of their own, which a value of its own memory goes as any other.
#[test]
fn a_value_that_is_not_alone_is_written_the_other_way() {
    let options = StyledPropertyOptions::new(vec![0]).coerce(|_, list: Vec<i32>| list.into_iter().map(|number| number.min(5)).collect());
    let coerced = FerroProperty::register_with::<Class1, _>("CoercedList", options);
    let plain = FerroProperty::register::<Class1, _>("ListBelowAnAnimation", vec![0]);
    let item = Class1::new();
    for (number, now) in [(1, 1), (9, 5), (2, 2)] {
        item.set_value(coerced, vec![number]);
        assert_eq!(item.get_value(coerced), [now]);
    }
    item.set_value(plain, vec![1]);
    let animation = item.set_value_with_priority(plain, vec![7], BindingPriority::Animation).expect("a handle");
    for number in [2, 2, 3] {
        item.set_value(plain, vec![number]);
        assert_eq!(item.get_value(plain), [7]);
        assert_eq!(item.get_base_value(plain), Some(vec![number]));
    }
    animation.dispose();
    assert_eq!(item.get_value(plain), [3]);
}
