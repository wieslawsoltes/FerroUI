//! The clone and the comparison of a value may be code of a program, which writes and clears what it likes while the store is at work with the value. What is
//! written is in the slot of its property then and in no other, and nothing is released under the code that runs.

use crate::data::BindingPriority;
use crate::media::{IBrush, ITransform};
use crate::styling::test_support::Class1;
use crate::*;
use std::cell::RefCell;
use std::fmt::Debug;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

/// Which code of the program does something.
#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    Clone,
    Comparison,
}

crate::ferro_thread_local! {
    /// What the next clone or the next comparison does before it is made.
    static NEXT: RefCell<Option<(At, Box<dyn FnOnce()>)>> = const { RefCell::new(None) };
    /// What the values with something to release have in common, for each number.
    static SHARED: [Rc<u32>; 10] = std::array::from_fn(|number| Rc::new(number as u32));
}

fn at_next(at: At, action: impl FnOnce() + 'static) {
    NEXT.with(|next| *next.borrow_mut() = Some((at, Box::new(action))));
}

fn run(at: At) {
    let action = NEXT.with(|next| {
        let mut next = next.borrow_mut();
        if next.as_ref().is_some_and(|next| next.0 == at) { next.take() } else { None }
    });
    if let Some((_, action)) = action {
        action();
    }
}

fn shared(number: u32) -> Rc<u32> {
    SHARED.with(|shared| shared[number as usize].clone())
}

/// How many have the number, but for the test itself.
fn owners(number: u32) -> usize {
    Rc::strong_count(&shared(number)) - 2
}

/// Numbers alone: one is in the slot itself, six are beside it.
#[derive(Debug)]
struct Plain<const SIZE: usize>([u32; SIZE]);

/// A value with something to release: one that is in the slot itself, and one that is beside it.
#[derive(Debug)]
struct Owned<const SIZE: usize>([Rc<u32>; SIZE]);

/// A brush of a program that says itself what it is equal to.
struct OfAProgram(u32);

macro_rules! runs_code {
    ($($type_:ident),*) => {
        $(
            impl<const SIZE: usize> Clone for $type_<SIZE> {
                fn clone(&self) -> Self {
                    run(At::Clone);
                    Self(self.0.clone())
                }
            }

            impl<const SIZE: usize> PartialEq for $type_<SIZE> {
                fn eq(&self, other: &Self) -> bool {
                    run(At::Comparison);
                    self.0 == other.0
                }
            }
        )*
    };
}

runs_code!(Plain, Owned);
crate::styled_value!(Plain<1>, Plain<6>, Owned<1>, Owned<3>);

impl IBrush for OfAProgram {
    fn opacity(&self) -> f64 {
        1.0
    }

    fn transform(&self) -> Option<Rc<dyn ITransform>> {
        None
    }

    fn transform_origin(&self) -> RelativePoint {
        RelativePoint::default()
    }

    fn relative_transform(&self) -> Option<Rc<dyn ITransform>> {
        None
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn equals(&self, other: &dyn IBrush) -> bool {
        run(At::Comparison);
        other.as_any().downcast_ref::<Self>().is_some_and(|other| other.0 == self.0)
    }
}

fn plain<const SIZE: usize>(number: u32) -> Plain<SIZE> {
    Plain([number; SIZE])
}

fn owned<const SIZE: usize>(number: u32) -> Owned<SIZE> {
    Owned(std::array::from_fn(|_| shared(number)))
}

fn number(name: &str) -> &'static StyledProperty<f64> {
    FerroProperty::register::<Class1, _>(name, -1.0)
}

/// What the code of the program does with the object whose property is written.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Does {
    ClearsAnother,
    ClearsAnotherAndGivesAThird,
    ClearsItself,
    WritesItself,
    ClearsAndWritesItself,
    WritesItselfAndClears,
    WritesMoreThanThereAreSlots,
}

/// What comes of a write while the clone or the comparison of its value clears or writes the same property. What that does with another property counts
/// always, and leaves the value that is written alone. In each case the last change that is told is the one to the value that the property has.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Itself {
    /// What the code writes is written and told, and then the value of the write that runs the code.
    IsWrittenOver,
    /// The value stays where it is while the code runs. A write of it is refused, as by an effective value, and nothing is written.
    IsRefused,
    /// No code of a program runs for a value of this type.
    RunsNothing,
}

/// Writes a property whose value is that of a program, with its slot before, between and behind two others, and once without one, while a clone or a
/// comparison of the values does each of the things there are.
fn check<T: StyledValue + Debug>(name: &str, at: At, itself: Itself, value: impl Fn(u32) -> T + Copy + 'static) {
    use Does::*;
    let property = FerroProperty::register::<Class1, _>(name, value(0));
    let others: Vec<_> = (0..11).map(|other| number(&format!("{name}Beside{other}"))).collect();
    for has_slot in [true, false] {
        for place in 0..3 {
            for does in [
                ClearsAnother,
                ClearsAnotherAndGivesAThird,
                ClearsItself,
                WritesItself,
                ClearsAndWritesItself,
                WritesItselfAndClears,
                WritesMoreThanThereAreSlots,
            ] {
                let case = format!("{name}, {at:?} {does:?}, slot {place}, has one {has_slot}");
                let item = Class1::new();
                others[..place].iter().for_each(|other| item.set_value(other, 1.0));
                if has_slot {
                    item.set_value(property, value(1));
                }
                others[place..2].iter().for_each(|other| item.set_value(other, 1.0));
                let mut expected = [-1.0; 11];
                expected[..2].fill(1.0);

                let heard = Rc::new(RefCell::new(Vec::new()));
                let hears = heard.clone();
                let _subscription = property.changed().subscribe(move |e| hears.borrow_mut().push(e.get_old_and_new_value::<T>()));

                let (changed, more) = (item.clone(), others.clone());
                at_next(at, move || match does {
                    ClearsAnother => changed.clear_value(more[0]),
                    ClearsAnotherAndGivesAThird => {
                        changed.clear_value(more[0]);
                        changed.set_value(more[2], 5.0);
                    }
                    ClearsItself => changed.clear_value(property),
                    WritesItself => changed.set_value(property, value(9)),
                    ClearsAndWritesItself => {
                        changed.clear_value(property);
                        changed.set_value(property, value(9));
                    }
                    WritesItselfAndClears => {
                        changed.set_value(property, value(9));
                        changed.clear_value(property);
                    }
                    WritesMoreThanThereAreSlots => more[2..].iter().for_each(|other| changed.set_value(other, 5.0)),
                });
                let written = catch_unwind(AssertUnwindSafe(|| item.set_value(property, value(2))));
                let has_run = NEXT.with(|next| next.borrow_mut().take()).is_none();
                assert_eq!(has_run, itself != Itself::RunsNothing && (has_run || has_slot), "{case}: whether code of the program runs");
                let does = has_run.then_some(does);
                match does {
                    Some(ClearsAnother) => expected[0] = -1.0,
                    Some(ClearsAnotherAndGivesAThird) => (expected[0], expected[2]) = (-1.0, 5.0),
                    Some(WritesMoreThanThereAreSlots) => expected[2..].fill(5.0),
                    _ => (),
                }
                let writes_itself = matches!(does, Some(ClearsItself | WritesItself | ClearsAndWritesItself | WritesItselfAndClears));
                let is_refused = itself == Itself::IsRefused && has_slot && writes_itself;
                assert_eq!(written.is_err(), is_refused, "{case}");
                let now = if is_refused { 1 } else { 2 };
                // Each change is told from the value that was told before it, and the last one to the value the property has.
                let before = u32::from(has_slot);
                let between: &[u32] = match does {
                    _ if is_refused => &[],
                    Some(ClearsItself) if has_slot => &[0],
                    Some(WritesItself) => &[9],
                    Some(ClearsAndWritesItself) if has_slot => &[0, 9],
                    Some(ClearsAndWritesItself) => &[9],
                    Some(WritesItselfAndClears) => &[9, 0],
                    _ => &[],
                };
                let mut steps = vec![before];
                steps.extend(between);
                if !is_refused {
                    steps.push(now);
                }
                let steps: Vec<_> = steps.windows(2).map(|step| (value(step[0]), value(step[1]))).collect();
                assert_eq!(heard.take(), steps, "{case}: what is told");
                let now = value(now);
                let look = |now: T, when: &str| {
                    assert_eq!(item.get_value(property), now, "{case} {when}");
                    let boxed = item.get_value_untyped(property.as_property());
                    assert_eq!(boxed.as_any().downcast_ref::<T>(), Some(&now), "{case} {when}, in a box");
                    for (other, expected) in others.iter().zip(expected) {
                        assert_eq!(item.get_value(other), expected, "{case} {when}: {}", other.name());
                    }
                };
                look(now, "after the write");
                item.set_value(property, value(3));
                look(value(3), "after the next one");
                item.clear_value(property);
                look(value(0), "cleared");
            }
        }
    }
}

/// Each kind of value once: numbers and structures, what is counted, what a program releases itself, and text and handles.
#[test]
fn a_value_is_written_into_its_own_slot_whatever_its_comparison_does() {
    use Itself::*;
    check("ComparedNumber", At::Comparison, IsWrittenOver, plain::<1>);
    check("ComparedStructure", At::Comparison, IsWrittenOver, plain::<6>);
    check("ComparedMayBeNone", At::Comparison, IsWrittenOver, |number| Some(plain::<1>(number)));
    check("ComparedShared", At::Comparison, IsWrittenOver, |number| Rc::new(plain::<1>(number)));
    check("ComparedList", At::Comparison, IsWrittenOver, |number| vec![plain::<1>(number)]);
    check("ComparedListOfOwned", At::Comparison, IsWrittenOver, |number| vec![owned::<1>(number)]);
    check("ComparedMayBeNoList", At::Comparison, IsWrittenOver, |number| (number != 0).then(|| vec![plain::<1>(number)]));
    check("ComparedBrush", At::Comparison, IsWrittenOver, |number| (number != 0).then(|| Rc::new(OfAProgram(number)) as Rc<dyn IBrush>));
    check("ComparedOwned", At::Comparison, IsRefused, owned::<1>);
    check("ComparedManyOwned", At::Comparison, IsRefused, owned::<3>);
    assert_eq!([1, 2, 3, 9].map(owners), [0; 4], "what was written is released once");
    kinds_without_code(At::Comparison);
}

#[test]
fn a_value_is_written_into_its_own_slot_whatever_its_clone_does() {
    use Itself::*;
    check("ClonedNumber", At::Clone, IsWrittenOver, plain::<1>);
    check("ClonedStructure", At::Clone, IsWrittenOver, plain::<6>);
    check("ClonedMayBeNone", At::Clone, IsWrittenOver, |number| Some(plain::<6>(number)));
    check("ClonedOwned", At::Clone, IsRefused, owned::<1>);
    check("ClonedManyOwned", At::Clone, IsRefused, owned::<3>);
    assert_eq!([1, 2, 3, 9].map(owners), [0; 4], "what was written is released once");
    // A counted value is not cloned: one more has it.
    check("ClonedShared", At::Clone, RunsNothing, |number| Rc::new(plain::<1>(number)));
    kinds_without_code(At::Clone);
}

/// Of a number, a structure of ours, a text and a handle neither the clone nor the comparison is code of a program, whatever the object of the handle is.
fn kinds_without_code(at: At) {
    check(&format!("Number{at:?}"), at, Itself::RunsNothing, f64::from);
    check(&format!("Thickness{at:?}"), at, Itself::RunsNothing, |number| Thickness::uniform(f64::from(number)));
    let objects: &'static [Ref<Class1>; 10] = Box::leak(Box::new(std::array::from_fn(|_| Class1::new())));
    check(&format!("Text{at:?}"), at, Itself::RunsNothing, |number| format!("the number {number}"));
    check(&format!("Handle{at:?}"), at, Itself::RunsNothing, |number| (number != 0).then(|| objects[number as usize].clone()));
}

/// The values that a write compares where they are, and asks nothing after it: that their types say so is what the numbers, the structures of ours, the
/// texts and the handles have in common. What a brush, a list or a counted value refers to may be of a type of a program.
#[test]
fn the_types_whose_comparison_runs_no_code_of_a_program_say_so() {
    fn says_so<T: StyledValue>() -> bool {
        <T::Storage as StyledValue>::CLONE_RUNS_NO_PROGRAM_CODE.is_stated_with_comparison()
    }
    let numbers = [says_so::<bool>(), says_so::<f64>(), says_so::<i32>(), says_so::<Option<f64>>(), says_so::<crate::layout::HorizontalAlignment>()];
    let structures = [says_so::<Thickness>(), says_so::<CornerRadius>(), says_so::<Size>(), says_so::<Point>(), says_so::<Rect>(), says_so::<Vector>()];
    let more = [says_so::<Matrix>(), says_so::<RelativePoint>(), says_so::<crate::media::Color>(), says_so::<crate::media::BoxShadows>()];
    let handles = [says_so::<String>(), says_so::<Option<String>>(), says_so::<Option<Ref<Class1>>>(), says_so::<crate::media::FontFamily>()];
    assert_eq!((numbers, structures, more, handles), ([true; 5], [true; 6], [true; 4], [true; 4]));
    let of_a_program = [says_so::<Plain<1>>(), says_so::<Owned<1>>(), says_so::<Rc<Plain<1>>>(), says_so::<Vec<Plain<1>>>(), says_so::<Option<Rc<dyn IBrush>>>()];
    assert_eq!(of_a_program, [false; 5]);
}

/// A value that a binding puts over the default one looks for its slot after the default was cloned.
#[cfg(feature = "language-binding")]
#[test]
fn a_value_put_over_the_default_goes_into_no_slot_that_is_taken() {
    let property = FerroProperty::register::<Class1, _>("PutOverTheDefault", owned::<1>(0));
    let others: Vec<_> = (0..9).map(|other| number(&format!("PutOverTheDefaultBeside{other}"))).collect();
    for writes_itself in [false, true] {
        let item = Class1::new();
        let (changed, more) = (item.clone(), others.clone());
        // The first clone is that of the value that is put, the second one that of the default.
        at_next(At::Clone, move || {
            at_next(At::Clone, move || {
                if writes_itself {
                    changed.set_value(property, owned(9));
                } else {
                    more.iter().for_each(|other| changed.set_value(other, 5.0));
                }
            });
        });
        assert!(crate::language_binding::put_over(&item, property, owned(2)).is_none(), "writes itself {writes_itself}: it is written as any other");
        assert!(NEXT.with(|next| next.borrow().is_none()), "the code of the program ran");
        assert_eq!(item.get_value(property), owned(if writes_itself { 9 } else { 0 }), "writes itself {writes_itself}");
        item.set_value(property, owned(2));
        assert_eq!(item.get_value(property), owned(2), "writes itself {writes_itself}");
        let is_there = if writes_itself { -1.0 } else { 5.0 };
        assert!(others.iter().all(|other| item.get_value(other) == is_there), "writes itself {writes_itself}");
    }
    assert_eq!([2, 9].map(owners), [0; 2], "what was written is released once");
}

/// The slot of the property goes to another one while its value is compared: the number of that one is what it was.
#[test]
fn a_value_is_not_written_into_the_slot_of_another_property() {
    let property = FerroProperty::register::<Class1, _>("TakesNoOtherSlot", plain::<1>(0));
    let [before, behind, third] = ["BeforeIt", "BehindIt", "TheThird"].map(number);
    for clears_itself in [false, true] {
        let item = Class1::new();
        item.set_value(before, 1.0);
        item.set_value(property, plain(1));
        if clears_itself {
            // The last one moves into the slot that is free.
            item.set_value(behind, 1.0);
        }
        let changed = item.clone();
        at_next(At::Comparison, move || {
            if clears_itself {
                changed.clear_value(property);
            } else {
                changed.clear_value(before);
                changed.set_value(third, 1.0);
            }
        });
        item.set_value(property, plain(2));
        let is_there = if clears_itself { [1.0, 1.0, -1.0] } else { [-1.0, -1.0, 1.0] };
        assert_eq!([before, behind, third].map(|other| item.get_value(other)), is_there, "clears itself {clears_itself}");
        assert_eq!(item.get_value(property), plain(2), "clears itself {clears_itself}");
    }
}

/// Writes a local value, or one that is in a box, as markup and a binding give it.
fn write<T: StyledValue>(item: &FerroObject, property: &'static StyledProperty<T>, value: T, is_boxed: bool) {
    if is_boxed {
        assert!(item.set_value_untyped(property.as_property(), &value, BindingPriority::LocalValue).is_none());
    } else {
        item.set_value(property, value);
    }
}

/// A comparison that does the same each time it runs: it clears the property, writes it, or changes another one. The write is made once more over what the
/// first one did, and an equal value is told to nobody.
#[test]
fn a_write_stands_over_a_comparison_that_changes_the_object_each_time() {
    fn each_time(does: Rc<dyn Fn()>) {
        at_next(At::Comparison, move || {
            does();
            each_time(does);
        });
    }
    fn check<T: StyledValue + Debug>(name: &str, is_boxed: bool, value: impl Fn(u32) -> T + Copy + 'static) {
        let property = FerroProperty::register::<Class1, _>(name, value(0));
        let count = number(&format!("{name}SoOften"));
        for (clears_itself, written) in [(true, 2), (false, 2), (false, 1)] {
            let item = Class1::new();
            item.set_value(property, value(1));
            let heard = Rc::new(RefCell::new(Vec::new()));
            let (hears, changed) = (heard.clone(), item.clone());
            let _subscription = property.changed().subscribe(move |e| hears.borrow_mut().push(e.get_old_and_new_value::<T>()));
            each_time(Rc::new(move || {
                if clears_itself {
                    changed.clear_value(property);
                } else {
                    changed.set_value(count, changed.get_value(count) + 1.0);
                }
            }));
            write(&item, property, value(written), is_boxed);
            NEXT.with(|next| next.borrow_mut().take());
            assert_eq!(item.get_value(property), value(written), "{name}, clears itself {clears_itself}");
            let told = match (clears_itself, written) {
                (true, _) => vec![(value(1), value(0)), (value(0), value(2))],
                (false, 2) => vec![(value(1), value(2))],
                _ => vec![],
            };
            assert_eq!(heard.take(), told, "{name}, clears itself {clears_itself}, {written} is written");
            // It begins with -1.
            assert_eq!(item.get_value(count) >= 0.0, !clears_itself, "{name}: the comparison ran");
        }
    }
    check("ChangedByEachComparison", false, plain::<1>);
    check("ChangedByEachComparisonOfABox", true, plain::<1>);
    check("ChangedByEachComparisonOfAList", false, |number| vec![plain::<1>(number)]);
    check("ChangedByEachComparisonOfABoxedList", true, |number| vec![plain::<1>(number)]);
}

/// A value that is equal to the one before, whose comparison writes a third one: that one is told, and then the one that is written.
#[test]
fn an_equal_value_stands_over_what_its_comparison_writes() {
    fn check<T: StyledValue + Debug>(name: &str, is_boxed: bool, value: impl Fn(u32) -> T + Copy + 'static) {
        let property = FerroProperty::register::<Class1, _>(name, value(0));
        let item = Class1::new();
        item.set_value(property, value(1));
        let heard = Rc::new(RefCell::new(Vec::new()));
        let (hears, changed) = (heard.clone(), item.clone());
        let _subscription = property.changed().subscribe(move |e| hears.borrow_mut().push(e.get_old_and_new_value::<T>()));
        at_next(At::Comparison, move || changed.set_value(property, value(9)));
        write(&item, property, value(1), is_boxed);
        assert_eq!(item.get_value(property), value(1), "{name}");
        assert_eq!(heard.take(), [(value(1), value(9)), (value(9), value(1))], "{name}");
    }
    check("EqualButWritten", false, plain::<1>);
    check("EqualListButWritten", false, |number| vec![plain::<1>(number)]);
    check("EqualBoxedListButWritten", true, |number| vec![plain::<1>(number)]);
    check("EqualOptionalListButWritten", false, |number| Some(vec![owned::<3>(number)]));
}

/// A value that is in no slot is lent while it is compared: that code cannot write it, and what it does with another property counts.
#[test]
fn an_effective_value_is_not_written_by_its_comparison() {
    fn check<T: StyledValue + Debug>(name: &str, value: impl Fn(u32) -> T + Copy + 'static) {
        let property = FerroProperty::register::<Class1, _>(name, value(0));
        let other = number(&format!("{name}Beside"));
        let item = Class1::new();
        item.set_value(property, value(1));
        super::value_of_its_own_memory_tests::moved_out(&item, property);
        assert!(!item.values().has_inline_slot(property), "{name}");
        let changed = item.clone();
        at_next(At::Comparison, move || changed.set_value(property, value(9)));
        assert!(catch_unwind(AssertUnwindSafe(|| item.set_value(property, value(2)))).is_err(), "{name}");
        assert_eq!(item.get_value(property), value(1), "{name}");
        let changed = item.clone();
        at_next(At::Comparison, move || changed.set_value(other, 5.0));
        item.set_value(property, value(2));
        assert_eq!((item.get_value(property), item.get_value(other)), (value(2), 5.0), "{name}");
    }
    check("LentWhileCompared", owned::<1>);
    check("ListLentWhileCompared", |number| vec![plain::<1>(number)]);
    check("OwnedListLentWhileCompared", |number| vec![owned::<1>(number)]);
}

/// Who hears the change of a value that is set to an equal one hears nothing, and otherwise the value before and the new one, whatever the type is kept as.
#[test]
fn a_change_is_told_with_both_values() {
    fn told<T: StyledValue + Debug>(name: &str, value: impl Fn(u32) -> T) {
        let property = FerroProperty::register::<Class1, _>(name, value(0));
        let item = Class1::new();
        let heard = Rc::new(RefCell::new(Vec::new()));
        let hears = heard.clone();
        let _subscription = property.changed().subscribe(move |e| {
            hears.borrow_mut().push(e.get_old_and_new_value::<T>());
        });
        for number in [1, 1, 2, 0, 0] {
            item.set_value(property, value(number));
        }
        let pairs: Vec<_> = [(0, 1), (1, 2), (2, 0)].map(|(old, new)| (value(old), value(new))).into();
        assert_eq!(heard.take(), pairs, "{name}");
    }
    told("ToldPlain", plain::<1>);
    told("ToldLarge", plain::<6>);
    told("ToldOwned", owned::<1>);
    told("ToldManyOwned", owned::<3>);
    told("ToldWords", |number| number.to_string());
    told("ToldList", |number| vec![number; number as usize]);
    told("ToldMayBeNone", |number| (number != 0).then_some(number));
}
