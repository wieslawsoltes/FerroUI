//! A value that is inherited is looked for at the holders of inherited values, in their slots and effective values alone: neither a template nor a style keeps
//! the value of a property that inherits in another way, so neither is asked, at no holder.

use crate::data::BindingPriority;
use crate::property_store::ValueStore;
use crate::styling::test_support::{remove_child, set_child, Class1, TestRoot};
use crate::styling::{Selectors, Setter, Style};
use crate::*;
use std::cell::{Cell, RefCell};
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

/// Reads a property in a box and as its type at every place a value may be: the default one, one of a style, of a template, the own one, and
/// one of the parent.
fn is_the_same_in_a_box<T: StyledValue + PartialEq + std::fmt::Debug>(name: &str, inherits: bool, [default, styled, templated, own]: [T; 4]) {
    let options = StyledPropertyOptions::new(default.clone()).inherits(inherits);
    let property = FerroProperty::register_with::<Class1, T>(name, options);
    let beside = with_the_bit_of(property);
    let root = TestRoot::new();
    root.styles().add(Style::with_setters(Selectors::of_type::<Class1>().class("given"), [Setter::new(property, styled.clone())]));
    let (item, child) = (Class1::new(), Class1::new());
    set_child(&item, &child);
    set_child(&root, &item);
    let read = |expected: &T| {
        for (item, expected) in [(&item, expected), (&child, if inherits { expected } else { &default })] {
            let boxed = item.get_value_untyped(property.as_property());
            assert_eq!(boxed.as_any().downcast_ref::<T>(), Some(expected), "{name}");
            assert_eq!(item.get_value(property), *expected, "{name}");
        }
    };
    read(&default);
    // The mask cannot tell the two apart any more, and the value is still the default one.
    item.set_value(beside, 1.0);
    child.set_value(beside, 1.0);
    read(&default);
    item.classes().add("given");
    read(&styled);
    item.values().set_template_value(&item, property.as_property(), Rc::new(templated.clone()));
    item.classes().remove("given");
    read(&templated);
    item.set_value(property, own.clone());
    read(&own);
    item.clear_value(property);
    read(&templated);
}

#[test]
fn a_value_that_is_read_in_a_box_is_found_at_every_place() {
    use crate::layout::HorizontalAlignment::{Center, Left, Right, Stretch};
    use std::time::Duration;
    for inherits in [false, true] {
        let name = |kind: &str| format!("Boxed{kind}{inherits}");
        is_the_same_in_a_box(&name("Number"), inherits, [0.0, 1.0, 2.0, 3.0]);
        is_the_same_in_a_box(&name("Member"), inherits, [Stretch, Left, Center, Right]);
        is_the_same_in_a_box(&name("Words"), inherits, ["none", "styled", "templated", "own"].map(String::from));
        is_the_same_in_a_box(&name("Time"), inherits, [0, 1, 2, 3].map(Duration::from_secs));
        is_the_same_in_a_box(&name("MayBeNone"), inherits, [None, Some(1), None, Some(3)].map(|time| time.map(Duration::from_secs)));
    }
}

/// A value that a style or a template gives is in a box already, and a read into a box makes no other one: neither a new allocation for each read, nor a
/// clone of the value.
#[test]
fn a_value_of_a_style_or_a_template_is_read_in_the_box_it_is_in() {
    fn check<T: StyledValue + PartialEq>(name: &str, [default, styled, templated]: [T; 3]) {
        let property = FerroProperty::register::<Class1, _>(name, default).as_property();
        let root = TestRoot::new();
        let (styled, templated): (BoxedValue, BoxedValue) = (Rc::new(styled), Rc::new(templated));
        root.styles().add(Style::with_setters(Selectors::of_type::<Class1>().class("given"), [Setter::new_untyped(property, styled.clone())]));
        let is_in = |item: &Ref<Class1>, given: &BoxedValue| {
            let boxed = item.get_value_untyped(property);
            assert!(boxed.value_eq(&**given), "{name}");
            Rc::ptr_eq(&boxed, given) && Rc::ptr_eq(&boxed, &item.get_value_untyped(property))
        };
        // Where a rule of a style names the property, the value of a template is an effective value: another element has it alone.
        let (item, of_template) = (Class1::new(), Class1::new());
        set_child(&root, &item);
        item.classes().add("given");
        assert!(is_in(&item, &styled), "{name}: of a style");
        of_template.values().set_template_value(&of_template, property, templated.clone());
        assert!(is_in(&of_template, &templated), "{name}: of a template");
        // The own value is in no box, and one is made for each read.
        of_template.set_value_untyped(property, templated.as_any(), BindingPriority::LocalValue);
        assert!(!is_in(&of_template, &templated), "{name}: the own one");
    }
    use crate::layout::HorizontalAlignment::{Left, Right, Stretch};
    check("GivenNumber", [0.0, 1.0, 2.0]);
    check("GivenMember", [Stretch, Left, Right]);
    check("GivenWords", ["none", "styled", "templated"].map(String::from));
    check("GivenMayBeNone", [None, Some(1), Some(2)].map(|time| time.map(std::time::Duration::from_secs)));
}

/// Every effective value of a store is found, however many there are, and none for a property beside them: the list is looked through in turn up to a
/// size and searched above it.
#[test]
fn an_effective_value_is_found_among_any_number_of_them() {
    let all: Vec<_> = (0..40).map(|number| FerroProperty::register::<Class1, _>(&format!("Among{number}"), -1.0)).collect();
    for count in 0..20 {
        let item = Class1::new();
        // Every second one, so that one without a value is before, between and after them. A local value over one of a style is an effective value.
        for (number, property) in all.iter().skip(1).step_by(2).take(count).enumerate() {
            item.set_value(property, number as f64);
            item.set_value_with_priority(property, 100.0, BindingPriority::Style);
            assert!(item.values().get_effective_value(property.as_property()).is_some());
        }
        for (at, property) in all.iter().enumerate() {
            let expected = if at % 2 == 1 && at / 2 < count { (at / 2) as f64 } else { -1.0 };
            assert_eq!(item.get_value(property), expected, "{at} of {count}");
            assert_eq!(item.get_value_untyped(property.as_property()).as_any().downcast_ref::<f64>(), Some(&expected), "{at} of {count}");
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Large([u64; 12]);
crate::styled_value!(Large);

/// A value of the parent is read where it is, in a slot, beside it or in an effective value, and for a value of any size.
#[test]
fn a_value_of_the_parent_is_read_wherever_it_is() {
    fn check<T: StyledValue + PartialEq + std::fmt::Debug>(name: &str, [default, value, other]: [T; 3]) {
        let property = inheriting(name, default.clone());
        let (parent, item) = (Class1::new(), Class1::new());
        set_child(&parent, &item);
        assert_eq!(item.get_value(property), default, "{name}");
        parent.set_value(property, value.clone());
        assert_eq!(item.get_value(property), value, "{name}: the own value");
        parent.set_value_with_priority(property, other.clone(), BindingPriority::Animation);
        assert!(parent.values().get_effective_value(property.as_property()).is_some());
        assert_eq!(item.get_value(property), other, "{name}: the effective value");
        parent.clear_value(property);
        assert_eq!(item.get_value(property), other, "{name}: the effective value alone");
    }
    check("ParentByte", [0u8, 1, 2]);
    check("ParentNumber", [0.0f64, 1.0, 2.0]);
    check("ParentThickness", [0.0, 1.0, 2.0].map(Thickness::uniform));
    check("ParentLarge", [0, 1, 2].map(|number| Large([number; 12])));
    check("ParentWords", ["", "one", "two"].map(String::from));
    check("ParentMayBeNone", [None, Some(1), Some(2)].map(|time| time.map(std::time::Duration::from_secs)));
}

thread_local! {
    /// What the next clone of a [`Told`] does before it is made.
    static AT_CLONE: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
}

/// A value with nothing to release whose clone is code of the program. One number of them is in the slot itself, six are beside it.
#[derive(Debug, PartialEq)]
struct Told<const SIZE: usize>([u32; SIZE]);

impl<const SIZE: usize> Clone for Told<SIZE> {
    fn clone(&self) -> Self {
        let action = AT_CLONE.with(|action| action.borrow_mut().take());
        if let Some(action) = action {
            action();
        }
        Self(self.0)
    }
}

crate::styled_value!(Told<1>, Told<6>);

/// The clone of a value may take the value away from the object it is read from or give it another one, and give the object more effective values, so that
/// the list of them moves: what is read is still the value that was there, in a slot, in an effective value and at the parent, as its type and in a box.
#[test]
fn a_clone_that_changes_the_object_it_is_read_from_still_gives_the_value() {
    fn check<const SIZE: usize>()
    where
        Told<SIZE>: StyledValue,
    {
        let value = |number: u32| Told([number; SIZE]);
        let beside = |number: u32| FerroProperty::register::<Class1, _>(&format!("AtCloneOf{SIZE}Beside{number}"), -1.0);
        // Some are before it in the list and some behind it.
        let mut others: Vec<_> = (0..6).map(beside).collect();
        let property = inheriting(&format!("ToldAtCloneOf{SIZE}"), value(0));
        others.extend((6..12).map(beside));
        for case in 0..16 {
            let [is_inherited, is_effective, is_cleared, is_boxed] = [1, 2, 4, 8].map(|bit| case & bit != 0);
            let (parent, item) = (Class1::new(), Class1::new());
            set_child(&parent, &item);
            let holder = if is_inherited { &parent } else { &item };
            holder.set_value(property, value(7));
            if is_effective {
                // A local value over one of a style is an effective value.
                holder.set_value_with_priority(property, value(5), BindingPriority::Style);
            }
            assert_eq!(holder.values().get_effective_value(property.as_property()).is_some(), is_effective);
            let (changed, more) = (holder.clone(), others.clone());
            AT_CLONE.with(|action| {
                *action.borrow_mut() = Some(Box::new(move || {
                    for other in &more {
                        changed.set_value(other, 1.0);
                        changed.set_value_with_priority(other, 2.0, BindingPriority::Style);
                    }
                    if is_cleared {
                        changed.clear_value(property);
                    } else {
                        changed.set_value(property, value(9));
                    }
                }));
            });
            let read = || {
                if is_boxed {
                    item.get_value_untyped(property.as_property()).as_any().downcast_ref::<Told<SIZE>>().unwrap().0
                } else {
                    item.get_value(property).0
                }
            };
            let case = format!("{SIZE}: inherited {is_inherited}, effective {is_effective}, cleared {is_cleared}, in a box {is_boxed}");
            assert_eq!(read(), [7; SIZE], "{case}");
            assert!(AT_CLONE.with(|action| action.borrow().is_none()), "{case}: a clone was made");
            let after = match (is_cleared, is_effective) {
                (false, _) => 9,
                (true, true) => 5,
                (true, false) => 0,
            };
            assert_eq!(read(), [after; SIZE], "{case}");
            assert!(others.iter().all(|other| holder.get_value(other) == 1.0), "{case}");
        }
    }
    check::<1>();
    check::<6>();
}

/// A value with something to release whose clone is code of the program: one that has a place of its own in the heap, and one that is larger than a slot.
#[derive(Debug, PartialEq)]
struct Owned<const SIZE: usize>([Box<u32>; SIZE]);

impl<const SIZE: usize> Clone for Owned<SIZE> {
    fn clone(&self) -> Self {
        let action = AT_CLONE.with(|action| action.borrow_mut().take());
        if let Some(action) = action {
            IS_CLONED.with(|cloned| cloned.set((std::ptr::from_ref(self).addr(), false)));
            action();
            assert!(!IS_CLONED.with(|cloned| cloned.replace((0, false))).1, "a value is there as long as it is cloned");
        }
        Self(self.0.clone())
    }
}

thread_local! {
    /// Where the [`Owned`] is that is cloned while something else is done, and whether it was released meanwhile.
    static IS_CLONED: Cell<(usize, bool)> = const { Cell::new((0, false)) };
}

impl<const SIZE: usize> Drop for Owned<SIZE> {
    fn drop(&mut self) {
        let place = std::ptr::from_ref(self).addr();
        IS_CLONED.with(|cloned| cloned.set((cloned.get().0, cloned.get().1 || cloned.get().0 == place)));
    }
}

crate::styled_value!(Owned<1>, Owned<3>);

/// A clone that writes or clears the value it is made of is refused, wherever the value is, and nothing is released under it: what was there is there
/// still, and can be written once the clone is made. The other values of the object may change meanwhile, and the slots move.
#[test]
fn a_clone_cannot_write_the_value_it_is_made_of() {
    fn check<const SIZE: usize>()
    where
        Owned<SIZE>: StyledValue,
    {
        let value = |number: u32| Owned(std::array::from_fn(|_| Box::new(number)));
        let first = FerroProperty::register::<Class1, _>(&format!("BeforeOwned{SIZE}"), -1.0);
        let property = inheriting(&format!("Owned{SIZE}"), value(0));
        let last = FerroProperty::register::<Class1, _>(&format!("BehindOwned{SIZE}"), -1.0);
        for case in 0..16 {
            let [is_inherited, is_effective, is_cleared, is_boxed] = [1, 2, 4, 8].map(|bit| case & bit != 0);
            let (parent, item) = (Class1::new(), Class1::new());
            set_child(&parent, &item);
            let holder = if is_inherited { &parent } else { &item };
            holder.set_value(first, 1.0);
            holder.set_value(last, 1.0);
            holder.set_value(property, value(7));
            if is_effective {
                holder.set_value_with_priority(property, value(5), BindingPriority::Style);
            }
            let changed = holder.clone();
            AT_CLONE.with(|action| {
                *action.borrow_mut() = Some(Box::new(move || {
                    changed.clear_value(first);
                    if is_cleared {
                        changed.clear_value(property);
                    } else {
                        changed.set_value(property, value(9));
                    }
                }));
            });
            let read = || {
                if is_boxed {
                    item.get_value_untyped(property.as_property()).as_any().downcast_ref::<Owned<SIZE>>().unwrap().clone()
                } else {
                    item.get_value(property)
                }
            };
            let case = format!("{SIZE}: inherited {is_inherited}, effective {is_effective}, cleared {is_cleared}, in a box {is_boxed}");
            let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read));
            assert!(refused.is_err(), "{case}");
            assert_eq!(read(), value(7), "{case}");
            assert_eq!(holder.get_value(first), -1.0, "{case}");
            holder.set_value(property, value(8));
            assert_eq!(read(), value(8), "{case}");
        }
    }
    check::<1>();
    check::<3>();
}

/// So it is for who asks for the value below a frame and for a diagnostic, which are given it in a box.
#[test]
fn a_clone_for_a_box_cannot_write_the_value_it_is_made_of() {
    let property = FerroProperty::register::<Class1, _>("OwnedInABox", Owned([Box::new(0)]));
    let beside = FerroProperty::register::<Class1, _>("BesideOwnedInABox", -1.0);
    for asks in 0..3 {
        let item = Class1::new();
        item.set_value(beside, 1.0);
        item.set_value(property, Owned([Box::new(5)]));
        let read = || {
            let values = item.values();
            let boxed = match asks {
                0 => values.get_boxed_base_value(property.as_property()),
                1 => values.get_diagnostic_value(property.as_property()).map(|(value, priority, _)| {
                    assert_eq!(priority, BindingPriority::LocalValue);
                    value
                }),
                _ => {
                    let frames = values.get_store_diagnostic();
                    let mut entries = frames.applied_frames().iter().flat_map(|frame| frame.values());
                    entries.find(|entry| std::ptr::eq(entry.property, property.as_property())).and_then(|entry| entry.value)
                }
            };
            *boxed.expect("a value").as_any().downcast_ref::<Owned<1>>().expect("its type").0[0]
        };
        let changed = item.clone();
        AT_CLONE.with(|action| {
            *action.borrow_mut() = Some(Box::new(move || {
                changed.clear_value(beside);
                changed.set_value(property, Owned([Box::new(6)]));
            }));
        });
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(read)).is_err(), "asks {asks}: the write is refused");
        assert_eq!(read(), 5, "asks {asks}");
        assert_eq!((item.get_value(property), item.get_value(beside)), (Owned([Box::new(5)]), -1.0), "asks {asks}");
    }
}

/// The value of a style is there as long as a clone of it is made that takes the style away: for who reads it, and for a write, which is told last.
#[test]
fn a_clone_that_ends_the_style_it_is_from_still_gives_the_value() {
    fn check<const SIZE: usize>()
    where
        Owned<SIZE>: StyledValue,
    {
        let value = |number: u32| Owned::<SIZE>(std::array::from_fn(|_| Box::new(number)));
        let property = FerroProperty::register::<Class1, _>(&format!("OwnedOfAStyle{SIZE}"), value(0));
        for is_written in [false, true] {
            let root = TestRoot::new();
            let item = Class1::new();
            set_child(&root, &item);
            root.styles().add(Style::with_setters(Selectors::of_type::<Class1>(), [Setter::new(property, value(4))]));
            item.apply_styling();
            assert_eq!(item.get_value(property), value(4));
            let heard = Rc::new(RefCell::new(Vec::new()));
            let hears = heard.clone();
            let ends = root.clone();
            AT_CLONE.with(|action| {
                *action.borrow_mut() = Some(Box::new(move || ends.styles().clear()));
            });
            if is_written {
                let _subscription = property.changed().subscribe(move |e| hears.borrow_mut().push(e.get_old_and_new_value::<Owned<SIZE>>()));
                item.set_value(property, value(5));
                let heard = heard.take();
                assert_eq!((&heard[0], &heard.last().expect("a change").1), (&(value(4), value(0)), &value(5)));
            } else {
                assert_eq!(item.get_value(property), value(4));
            }
            assert!(AT_CLONE.with(|action| action.borrow().is_none()), "a clone was made");
            assert_eq!(item.get_value(property), value(if is_written { 5 } else { 0 }));
        }
    }
    check::<1>();
    check::<3>();
}

/// The clone of a value of the parent may let the parent go.
#[test]
fn a_clone_that_lets_the_parent_go_still_gives_its_value() {
    let property = inheriting("ToldAsTheParentGoes", Told([0; 6]));
    for is_effective in [false, true] {
        let (parent, item) = (Class1::new(), Class1::new());
        set_child(&parent, &item);
        parent.set_value(property, Told([7; 6]));
        if is_effective {
            parent.set_value_with_priority(property, Told([5; 6]), BindingPriority::Style);
        }
        let (gone, child) = (parent.downgrade(), item.clone());
        AT_CLONE.with(|action| {
            *action.borrow_mut() = Some(Box::new(move || {
                remove_child(&parent, &child);
                drop(parent);
            }));
        });
        assert_eq!(item.get_value(property), Told([7; 6]));
        assert!(gone.upgrade().is_none(), "nothing keeps the parent");
        assert_eq!(item.get_value(property), Told([0; 6]));
    }
}
