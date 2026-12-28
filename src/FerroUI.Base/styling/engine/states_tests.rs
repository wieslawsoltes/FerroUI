//! What the states of a set take. An element with a combination of classes that no element had before makes one, and where the elements of a list have a class
//! each, there are as many states as elements.

use crate::layout::Layoutable;
use crate::styling::bench::harness::live;
use crate::styling::test_support::*;
use crate::styling::{Selectors, Setter, Style};
use crate::*;

/// As many elements as there are classes that have a style.
const COUNT: usize = 32;

/// They come into the tree with a style for each class and with `all`.
fn elements_with_a_class_each(all: Option<&Ref<Style>>) -> (Ref<TestRoot>, Vec<Ref<Class1>>) {
    let root = TestRoot::new();
    for index in 0..COUNT {
        let style = Style::with_selector(Selectors::of_type_info(None, Class1::TYPE).class(&format!("states-{index}")));
        style.add_setter(Setter::new(Class1::double_property(), index as f64 + 1.0));
        root.styles().add(&style);
    }
    all.into_iter().for_each(|all| root.styles().add(all));
    let panel = TestPanel::new();
    let elements: Vec<_> = (0..COUNT).map(|_| Class1::new()).collect();
    for element in &elements {
        // The list of the classes and room in it are there before the first of them.
        element.classes().add("other");
        panel.add_child(element);
    }
    set_child(&root, &panel);
    (root, elements)
}

/// The bytes that stay for each element when it gets its class.
fn bytes_of_a_state(elements: &[Ref<Class1>]) -> i64 {
    let before = live();
    for (index, element) in elements.iter().enumerate() {
        element.classes().set(NAMES[index], true);
    }
    let taken = (live() - before) / COUNT as i64;
    for (index, element) in elements.iter().enumerate() {
        assert_eq!(element.double(), index as f64 + 1.0);
    }
    taken
}

/// The names as texts that are there, so that the count has none of them.
const NAMES: [&str; COUNT] = [
    "states-0", "states-1", "states-2", "states-3", "states-4", "states-5", "states-6", "states-7", "states-8", "states-9", "states-10", "states-11",
    "states-12", "states-13", "states-14", "states-15", "states-16", "states-17", "states-18", "states-19", "states-20", "states-21", "states-22",
    "states-23", "states-24", "states-25", "states-26", "states-27", "states-28", "states-29", "states-30", "states-31",
];

#[test]
fn a_state_of_a_class_of_its_own_takes_few_bytes() {
    let (_root, elements) = elements_with_a_class_each(None);
    let taken = bytes_of_a_state(&elements);
    assert!(taken <= MOST, "{taken} bytes");
    // Each goes back to the state without the class, and then to its own again: all states and the steps between them are there from then on.
    let again = |value| elements.iter().zip(NAMES).for_each(|(element, name)| element.classes().set(name, value));
    again(false);
    again(true);
    let before = live();
    again(false);
    again(true);
    assert!(live() - before <= 0, "{} bytes more", live() - before);
}

/// The bytes of the test above.
const MOST: i64 = if cfg!(feature = "language-binding") { 671 } else { 567 };

#[test]
fn states_point_to_what_their_rules_give() {
    // A value that every state of the elements has, beside that of the class of each.
    let all = Style::with_selector(Selectors::of_type_info(None, Class1::TYPE));
    all.add_setter(Setter::new(Layoutable::min_width_property(), 5.0));
    let (_root, elements) = elements_with_a_class_each(Some(&all));
    elements.iter().zip(NAMES).for_each(|(element, name)| element.classes().set(name, true));
    assert!(elements.iter().all(|element| element.min_width() == 5.0));
    let given: Vec<_> = elements.iter().map(|element| element.values().state_winner_place(Layoutable::min_width_property().as_property())).collect();
    assert!(given[0].is_some());
    assert!(given.iter().all(|place| *place == given[0]), "one place for all states");
}
