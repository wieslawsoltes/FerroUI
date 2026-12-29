//! What [`instantiate!`] makes is what `construct` gives: the same values, asked for in the same order. With the feature
//! `language-binding` they are written to where the object stays (`construct_in` of [`constructor`]).

use crate::{constructor, ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref, StyledElement, StyledElementImpl};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

crate::ferro_thread_local! {
    static ASKED: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

/// A value of a field, whose place in the order is noted.
fn noted<T>(name: &'static str, value: T) -> T {
    ASKED.with(|asked| asked.borrow_mut().push(name));
    value
}

/// Every form a field and its value may have.
#[repr(C)]
struct Forms {
    base: StyledElement,
    name: String,
    counts: HashMap<u8, Vec<u16>>,
    sum: fn(u32, u32) -> u32,
    pair: (Cell<u8>, bool),
    #[cfg(test)]
    of_tests: Cell<f64>,
    #[cfg(not(test))]
    not_of_tests: Cell<f64>,
    owner: Rc<str>,
}

ferro_class!(Forms: StyledElement);
ferro_impl_classes!(Forms: FerroObjectImpl, StyledElementImpl);

impl Forms {
    #[constructor]
    fn construct(owner: &str, count: u8) -> Self {
        let owner = noted("owner", Rc::from(owner));
        if count > 100 {
            noted("many", ());
        }
        Self {
            base: StyledElement::construct(),
            name: noted("name", format!("{owner} {count}")),
            counts: noted("counts", <HashMap<u8, Vec<u16>> as FromIterator<(u8, Vec<u16>)>>::from_iter([(count, vec![7])])),
            sum: |a, b| 2 * a + 3 * b,
            pair: noted("pair", (Cell::new(count), count > 1)),
            #[cfg(test)]
            of_tests: noted("of tests", Cell::new(0.5)),
            #[cfg(not(test))]
            not_of_tests: Cell::new(1.5),
            owner,
        }
    }

    /// The data of another constructor.
    #[constructor]
    #[inline(never)]
    pub(crate) fn construct_with(count: u8) -> Self {
        Self::construct("with", count)
    }

    fn seen(&self) -> (String, Vec<(u8, Vec<u16>)>, u32, u8, bool, f64, String) {
        let counts = self.counts.iter().map(|(count, values)| (*count, values.clone())).collect();
        (self.name.clone(), counts, (self.sum)(10, 100), self.pair.0.get(), self.pair.1, self.of_tests.get(), self.owner.to_string())
    }
}

/// A class that calls the constructor of its base class with arguments of its own.
#[repr(C)]
struct Derived {
    base: Forms,
    greater: Cell<u8>,
}

ferro_class!(Derived: Forms);
ferro_impl_classes!(Derived: FerroObjectImpl, StyledElementImpl);

impl Derived {
    #[constructor]
    fn construct(count: u8) -> Self {
        Self { base: Forms::construct_with(count), greater: noted("greater", Cell::new(count + 1)) }
    }
}

/// A class without a constructor of its own.
#[repr(C)]
struct Owner {
    base: StyledElement,
    owned: Rc<()>,
}

ferro_class!(Owner: StyledElement);
ferro_impl_classes!(Owner: FerroObjectImpl, StyledElementImpl);

fn asked() -> Vec<&'static str> {
    ASKED.with(|asked| asked.take())
}

#[test]
fn the_values_are_those_of_construct_in_its_order() {
    let compare = |there: fn() -> Ref<Forms>, copied: fn() -> Forms| {
        let there = there();
        let order = asked();
        let copied = instantiate(copied());
        assert_eq!(order, asked());
        assert_eq!(there.seen(), copied.seen());
        order
    };
    let order = compare(|| instantiate!(Forms::construct("a", 3)), || Forms::construct("a", 3));
    assert_eq!(order, ["owner", "name", "counts", "pair", "of tests"]);
    let order = compare(|| instantiate!(Forms::construct_with(101)), || Forms::construct_with(101));
    assert_eq!(order, ["owner", "many", "name", "counts", "pair", "of tests"]);
}

#[test]
fn a_derived_class_writes_its_values_after_those_of_its_base_class() {
    let there = instantiate!(Derived::construct(5));
    let order = asked();
    let copied = instantiate(Derived::construct(5));
    assert_eq!(order, asked());
    assert_eq!(order.last(), Some(&"greater"));
    assert_eq!((there.seen(), there.greater.get()), (copied.seen(), copied.greater.get()));
    assert_eq!(there.greater.get(), 6);
}

/// The value may be written where the object is made. What it names is moved, and dropped with the object.
#[test]
fn an_object_owns_what_it_is_made_of() {
    let name = Rc::new(());
    let owned = name.clone();
    let object = instantiate!(Owner { base: StyledElement::construct(), owned });
    assert!(Rc::ptr_eq(&object.owned, &name) && Rc::strong_count(&name) == 2);
    drop(object);
    assert_eq!(Rc::strong_count(&name), 1);
}
