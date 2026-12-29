//! An element that gets the rules of another one like it in one step ([`super::known`]) has what a styling pass of its own gives it, and one that goes
//! where another one went, or loses its rules in one step, tells the same.

use super::set::SETS_MADE;
use super::{ONE_BY_ONE, PARTS_TOLD, STATES_ASKED};
use crate::layout::{Layoutable, LayoutableImpl};
use crate::property_store::{metadata_generation, take_activators_asked, take_beginnings, take_endings, take_turns, undisturbed};
use crate::styling::test_support::*;
use crate::styling::{ControlTheme, Selector, Selectors, Setter, Style};
use crate::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Properties styles give values here: three each element may have from the state, and one that inherits and has an effective value.
fn properties() -> [&'static FerroProperty; 4] {
    [
        Layoutable::min_width_property().as_property(),
        Visual::opacity_property().as_property(),
        Class1::double_property().as_property(),
        Layoutable::use_layout_rounding_property().as_property(),
    ]
}

fn style(selector: Selector, setters: &[usize], value: f64) -> Ref<Style> {
    let style = Style::with_selector(selector);
    for setter in setters {
        style.add_setter(match setter {
            0 => Setter::new(Layoutable::min_width_property(), value),
            1 => Setter::new(Visual::opacity_property(), value / 100.0),
            2 => Setter::new(Class1::double_property(), value),
            _ => Setter::new(Layoutable::use_layout_rounding_property(), value > 20.0),
        });
    }
    style
}

fn theme(value: f64) -> Ref<ControlTheme> {
    let theme = ControlTheme::for_type::<Class1>();
    theme.add_setter(Setter::new(Layoutable::min_width_property(), value));
    let nested = style(Selectors::class(Some(Selectors::nesting(None)), "a"), &[1, 2], value);
    theme.children().add(nested);
    theme
}

#[test]
fn an_element_begins_as_it_would_with_a_pass_of_its_own() {
    type Seen = Vec<(Vec<(usize, u32, String)>, Vec<(f64, f64, f64, bool, usize)>)>;
    let of = || Selectors::of_type_info(None, Class1::TYPE);
    let run = |seed: u64, one_by_one: bool| -> Seen {
        ONE_BY_ONE.set(one_by_one);
        let mut chance = seed;
        let mut next = move |count: usize| {
            chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (chance >> 40) as usize % count
        };
        let root = TestRoot::new();
        let panels = [TestPanel::new(), TestPanel::new()];
        let outer = TestPanel::new();
        set_child(&root, &outer);
        panels.iter().for_each(|panel| outer.add_child(panel));
        // Rules that hold for all, for a class, for a name, and one that is matched at each element.
        let styles = [
            style(of(), &[0, 3], 30.0),
            style(Selectors::class(Some(of()), "a"), &[1], 40.0),
            style(Selectors::class(Some(of()), "b"), &[0, 2], 10.0),
            style(Selectors::name(Some(of()), "known"), &[2, 0], 60.0),
            style(Selectors::class(Some(Selectors::child(Some(Selectors::class(Some(Selectors::of_type_info(None, TestPanel::TYPE)), "wide")))), "a"), &[2], 70.0),
        ];
        let themes = [theme(5.0), theme(25.0)];
        let told: Rc<RefCell<Vec<(usize, u32, String)>>> = Rc::default();
        let mut listeners = Vec::new();
        let mut all: Vec<Ref<Class1>> = Vec::new();
        let mut parents: Vec<Option<usize>> = Vec::new();
        let mut seen = Seen::new();
        for step in 0..70 {
            let at = if all.is_empty() { 0 } else { next(all.len()) };
            match next(14) {
                // Elements come with what they were given before, and leave and come back.
                0..5 => {
                    let element = Class1::new();
                    for (class, chance) in [("a", 2), ("b", 3), ("c", 4)] {
                        if next(chance) == 0 {
                            element.classes().add(class);
                        }
                    }
                    match next(8) {
                        0 => element.set_name(Some("known".to_string())),
                        1 => element.set_min_width(1.0),
                        2 => element.set_theme(&themes[next(2)]),
                        3 => element.set_current_value(Class1::double_property(), 2.0),
                        _ => {}
                    }
                    if next(3) == 0 {
                        for property in properties() {
                            let (told, id, at) = (told.clone(), property.id(), all.len());
                            listeners.push(element.property_changed_for(id, move |change| {
                                let change = change.to_owned_args();
                                told.borrow_mut().push((at, id, format!("{:?} -> {:?}", change.old_value(), change.new_value())));
                            }));
                        }
                    }
                    let to = next(2);
                    panels[to].add_child(&element);
                    all.push(element);
                    parents.push(Some(to));
                }
                5..8 if !all.is_empty() => match parents[at].take() {
                    Some(from) => panels[from].remove_child(&all[at]),
                    None => {
                        let to = next(2);
                        panels[to].add_child(&all[at]);
                        parents[at] = Some(to);
                    }
                },
                8 | 9 if !all.is_empty() => {
                    let class = ["a", "b", "c"][next(3)];
                    if !all[at].classes().remove(class) {
                        all[at].classes().add(class);
                    }
                }
                10 => {
                    let (host, style) = (if next(3) == 0 { panels[0].styles() } else { root.styles() }, &styles[next(5)]);
                    if !host.remove(style) && style.owner().is_none() {
                        host.add(style);
                    }
                }
                11 => {
                    if !panels[1].classes().remove("wide") {
                        panels[1].classes().add("wide");
                    }
                }
                12 if !all.is_empty() => all[at].set_min_width(step as f64),
                _ if !all.is_empty() => all[at].clear_value(Layoutable::min_width_property()),
                _ => {}
            }
            all.iter().for_each(|element| {
                element.apply_styling();
            });
            let values = |element: &Ref<Class1>| {
                (element.min_width(), element.opacity(), element.double(), element.use_layout_rounding(), element.values().applied_styles())
            };
            seen.push((std::mem::take(&mut *told.borrow_mut()), all.iter().map(values).collect()));
        }
        drop(listeners);
        ONE_BY_ONE.set(false);
        seen
    };
    let mut in_one_step = 0;
    for seed in 1..=300 {
        let one_by_one = run(seed, true);
        assert_eq!(take_beginnings(), 0);
        let known = run(seed, false);
        in_one_step += take_beginnings();
        for (step, (one_by_one, known)) in one_by_one.iter().zip(&known).enumerate() {
            assert_eq!(one_by_one, known, "seed {seed}, step {step}");
        }
    }
    assert!(in_one_step > 300, "{in_one_step} elements began so");
}

/// A list with nothing for an element is none of those it is known by: the parts of a template find each other's rules though each instance has a list of
/// its own for one of them.
#[test]
fn a_list_with_nothing_for_an_element_does_not_set_it_apart() {
    undisturbed(0, || {
        let of = |type_| Selectors::of_type_info(None, type_);
        let root = TestRoot::new();
        root.styles().add(&style(of(Class1::TYPE), &[0], 30.0));
        let panels: Vec<Ref<TestPanel>> = (0..4)
            .map(|_| {
                let panel = TestPanel::new();
                panel.styles().add(&style(of(TestPanel::TYPE), &[0], 5.0));
                set_child(&root, &panel);
                panel.apply_styling();
                panel
            })
            .collect();
        take_beginnings();
        let all: Vec<Ref<Class1>> = panels
            .iter()
            .map(|panel| {
                let element = Class1::new();
                panel.add_child(&element);
                element.apply_styling();
                element
            })
            .collect();
        let widths = || all.iter().map(|element| element.min_width()).collect::<Vec<_>>();
        assert_eq!((take_beginnings(), widths()), (3, vec![30.0; 4]));
        // With its first style for such an element the list counts for it.
        panels[3].styles().add(&style(of(Class1::TYPE), &[0], 50.0));
        all.iter().for_each(|element| {
            element.apply_styling();
        });
        assert_eq!(widths(), [30.0, 30.0, 30.0, 50.0]);
    });
}

/// Gives so many classes a number that those named from now on have no bit.
fn use_up_the_bits() {
    let names: Vec<String> = (0..super::Mask::BITS).map(|index| format!("used{index}")).collect();
    super::mask_of(&names);
}

/// How many of `count` elements that go the way of another one are counted: with a language binding only those whose changes nobody hears go it.
fn turns(count: u32) -> u32 {
    if cfg!(feature = "language-binding") { 0 } else { count }
}

fn of_class(name: &str) -> Selector {
    Selectors::class(Some(Selectors::of_type_info(None, Class1::TYPE)), name)
}

/// `^.class /template/ Class1#part`.
fn of_part(class: &str, part: &str) -> Selector {
    let control = Selectors::class(Some(Selectors::nesting(None)), class);
    Selectors::name(Some(Selectors::of_type_info(Some(Selectors::template(Some(control))), Class1::TYPE)), part)
}

/// A control with two parts, the first of which asks for the class `a` of the control and the second for `b`.
fn control_with_parts(theme: &Ref<ControlTheme>) -> (Ref<Class1>, [Ref<Class1>; 2]) {
    let control = Class1::new();
    control.set_theme(theme);
    let parts = ["first", "second"].map(|name| {
        let part = Class1::new();
        part.set_name(Some(name.to_string()));
        part.set_templated_parent(control.clone().upcast::<FerroObject>());
        set_child(&control, &part);
        part
    });
    (control, parts)
}

#[test]
fn a_class_without_a_bit_is_nothing_to_an_element_whose_rules_do_not_ask_for_it() {
    undisturbed(0, || {
        use_up_the_bits();
        let root = TestRoot::new();
        root.styles().add(&style(of_class("late"), &[0, 1], 30.0));
        root.styles().add(&style(of_class("later"), &[2], 40.0));
        // A class that a selector names, of another kind of element.
        root.styles().add(&style(Selectors::class(Some(Selectors::of_type_info(None, TestPanel::TYPE)), "other"), &[0], 50.0));
        let panel = TestPanel::new();
        set_child(&root, &panel);
        let all: Vec<Ref<Class1>> = (0..2).map(|_| Class1::new()).collect();
        all.iter().for_each(|element| panel.add_child(element));
        assert!(super::class_number("other").is_some_and(|class| super::bit(class) == 0), "the class has a number and no bit");
        let before = STATES_ASKED.get();
        all[0].classes().add("other");
        all[0].classes().add("no selector names this one");
        all[0].classes().remove("other");
        assert_eq!(STATES_ASKED.get(), before, "nobody asked what it changes");

        // The classes that are asked for are told, and the second element goes the way of the first.
        let values = |at: usize| (all[at].min_width(), all[at].double());
        let none = all[0].double();
        for class in ["late", "later"] {
            all[0].classes().add(class);
        }
        take_turns();
        all[1].classes().add("late");
        assert_eq!((values(1), take_turns()), ((30.0, none), turns(1)));
        all[1].classes().add("later");
        assert_eq!((values(1), take_turns()), ((30.0, 40.0), turns(1)));
        all[1].classes().remove("late");
        assert_eq!(values(1), (0.0, 40.0));
    });
}

/// A class whose default value of a property changes in a test.
#[repr(C)]
struct Tested {
    base: Class1,
}

ferro_class!(Tested: Class1);
ferro_impl_classes!(Tested: FerroObjectImpl, StyledElementImpl, VisualImpl, LayoutableImpl);

/// Where only classes change, no selector asks again what a property is: the activator hears of that one. Where another default value may be in the property,
/// which nobody is told, it is asked, and one that asks for the place among the children is asked each time.
#[test]
fn a_class_does_not_have_a_property_asked_again() {
    let (of, double) = (|| Selectors::of_type_info(None, Tested::TYPE), Class1::double_property());
    let root = TestRoot::new();
    root.styles().add(&style(of().property_equals(double, 5.0).class("a"), &[0], 30.0));
    root.styles().add(&style(of().property_equals(double, 5.0).not(Selectors::class(None, "b")), &[1], 30.0));
    let panel = TestPanel::new();
    let element = instantiate(Tested { base: Class1::construct() });
    set_child(&panel, &element);
    set_child(&root, &panel);
    let known = Cell::new(0);
    // Other tests change the metadata meanwhile, of which there is one generation: all is asked again then, and is counted once more.
    let changes = |when: &str, is_there: bool, asks: u32| loop {
        let before = metadata_generation();
        take_activators_asked();
        for (has_a, has_b) in [(true, false), (true, true), (false, true), (false, false)] {
            element.classes().set("a", has_a);
            element.classes().set("b", has_b);
            let (width, opacity) = (if has_a && is_there { 30.0 } else { 0.0 }, if !has_b && is_there { 0.3 } else { 1.0 });
            assert_eq!((element.min_width(), element.opacity()), (width, opacity), "{when}: {has_a}, {has_b}, {}", element.double());
        }
        if known.replace(before) == before && metadata_generation() == before {
            break assert_eq!(take_activators_asked(), asks, "{when}");
        }
    };
    changes("another value", false, 0);
    element.set_value(double, 5.0);
    changes("the value", true, 0);
    element.clear_value(double);
    changes("another value again", false, 0);
    double.override_default_value::<Tested>(5.0);
    changes("the value by default", true, 0);
    // One that asks for the place among the children is asked by each of the four changes.
    root.styles().add(&style(of().nth_child(2, 1).class("a"), &[3], 30.0));
    element.apply_styling();
    changes("a place among the children", true, 4);
}

/// A selector that looks at a property too asks for its classes as any other one: no activator listens to them, and none is asked for a class that no
/// rule names.
#[test]
fn the_classes_of_an_open_selector_are_in_the_condition_of_its_rule() {
    let property = || Class1::double_property();
    let of = || Selectors::of_type_info(None, Class1::TYPE).class("a").property_equals(property(), 5.0).not(Selectors::class(None, "b"));
    let run = |changes: [usize; 4]| {
        let root = TestRoot::new();
        root.styles().add(&style(of(), &[0], 30.0));
        // `Class1[Double=5].a:nth-child(2n+1)`: two nodes that are asked at the element.
        root.styles().add(&style(Selectors::of_type_info(None, Class1::TYPE).property_equals(property(), 5.0).class("a").nth_child(2, 1), &[1], 30.0));
        let panel = TestPanel::new();
        let element = Class1::new();
        panel.add_child(&element);
        set_child(&root, &panel);
        assert_eq!(element.classes().listener_count(), 0, "nobody but the styles asks for the classes");
        let toggle = |name: &str| {
            let is_there = element.classes().contains(name);
            if is_there { element.classes().remove(name); } else { element.classes().add(name) }
            !is_there
        };
        let mut has = [false; 3];
        for change in changes {
            match change {
                0 => has[0] = toggle("a"),
                1 => has[1] = toggle("b"),
                2 => {
                    has[2] = !has[2];
                    element.set_value(property(), if has[2] { 5.0 } else { 1.0 });
                }
                _ => {
                    let before = STATES_ASKED.get();
                    toggle("no selector names this one");
                    assert_eq!(STATES_ASKED.get(), before);
                }
            }
            let (width, opacity) = (if has == [true, false, true] { 30.0 } else { 0.0 }, if has[0] && has[2] { 0.3 } else { 1.0 });
            assert_eq!((element.min_width(), element.opacity()), (width, opacity), "{changes:?}, {has:?}");
        }
    };
    [[0, 2, 1, 1], [2, 0, 1, 0], [1, 0, 2, 1], [0, 1, 2, 1], [2, 3, 0, 2], [0, 2, 0, 0]].into_iter().for_each(run);
}

#[test]
fn only_the_parts_that_ask_for_a_class_of_their_control_are_told_of_it() {
    undisturbed(0, || {
        let theme = ControlTheme::for_type::<Class1>();
        for (class, part) in [("a", "first"), ("b", "second")] {
            theme.children().add(style(of_part(class, part), &[0, 1], 30.0));
        }
        theme.children().add(style(Selectors::class(Some(Selectors::nesting(None)), "c"), &[2], 40.0));
        let root = TestRoot::new();
        let panel = TestPanel::new();
        set_child(&root, &panel);
        let controls = [control_with_parts(&theme), control_with_parts(&theme)];
        controls.iter().for_each(|(control, _)| panel.add_child(control));
        let told = |change: &dyn Fn()| {
            let before = PARTS_TOLD.get();
            change();
            PARTS_TOLD.get() - before
        };
        let (control, parts) = &controls[0];
        let widths = |parts: &[Ref<Class1>; 2]| [parts[0].min_width(), parts[1].min_width()];
        assert_eq!(told(&|| control.classes().add("c")), 0);
        assert_eq!(told(&|| control.classes().add("no selector names this one")), 0);
        assert_eq!((told(&|| control.classes().add("a")), widths(parts)), (1, [30.0, 0.0]));
        assert_eq!((told(&|| control.classes().add("b")), widths(parts)), (1, [30.0, 30.0]));
        // The parts of the next control go the way of those of the first one.
        let (control, parts) = &controls[1];
        take_turns();
        control.classes().add("a");
        control.classes().add("b");
        assert_eq!((take_turns(), widths(parts)), (turns(2), [30.0, 30.0]));
    });
}

/// A rule comes on over the values that a template gives a part, and goes: the parts of the next control go the way of those of the first one.
#[test]
fn a_part_goes_the_way_of_another_one_over_the_values_of_its_template() {
    undisturbed(0, || {
        let theme = ControlTheme::for_type::<Class1>();
        theme.children().add(style(of_part("a", "first"), &[2, 0], 30.0));
        let root = TestRoot::new();
        let panel = TestPanel::new();
        set_child(&root, &panel);
        let controls = [(); 2].map(|()| {
            let (control, part) = (Class1::new(), Class1::new());
            part.set_name(Some("first".to_string()));
            part.set_template_value(Layoutable::min_width_property(), 7.0);
            part.set_templated_parent(control.clone().upcast::<FerroObject>());
            set_child(&control, &part);
            control.set_theme(&theme);
            panel.add_child(&control);
            (control, part)
        });
        let made = || super::set::EDGES_OF_TEMPLATES.replace(0);
        crate::property_store::ValueStore::take_lists_written();
        made();
        for (at, (control, part)) in controls.iter().enumerate() {
            let none = part.double();
            take_turns();
            control.classes().add("a");
            assert_eq!((part.min_width(), part.double()), (30.0, 30.0));
            control.classes().remove("a");
            assert_eq!((part.min_width(), part.double()), (7.0, none));
            assert_eq!((take_turns(), made()), if at == 0 { (0, 2) } else { (turns(2), 0) });
        }
        assert_eq!(crate::property_store::ValueStore::take_lists_written(), 0);
    });
}

#[test]
fn an_element_loses_the_rules_of_a_kind_in_one_step() {
    undisturbed(0, || {
        let root = TestRoot::new();
        root.styles().add(&style(Selectors::of_type_info(None, Class1::TYPE), &[0, 2], 30.0));
        let panel = TestPanel::new();
        set_child(&root, &panel);
        let all: Vec<Ref<Class1>> = (0..2).map(|_| Class1::new()).collect();
        all[1].set_theme(&theme(5.0));
        let none = all[0].double();
        all.iter().for_each(|element| panel.add_child(element));
        let values = |at: usize| (all[at].min_width(), all[at].double());
        assert_eq!((values(0), values(1)), ((30.0, 30.0), (30.0, 30.0)));
        take_endings();
        all.iter().for_each(|element| panel.remove_child(element));
        // The second one keeps its theme.
        assert_eq!((take_endings(), values(0), values(1)), (2, (0.0, none), (5.0, none)));
    });
}

/// Takes the styles off an element with a theme, and says how many sets were made for it, and which one it has then.
fn without_styles(element: &Ref<Class1>) -> (u32, std::rc::Weak<super::StyleSet>) {
    let before = SETS_MADE.get();
    element.invalidate_styles(false);
    (SETS_MADE.get() - before, Rc::downgrade(&element.values().style_set().expect("it has a theme")))
}

#[test]
fn what_is_left_without_the_styles_of_one_control_is_made_once_for_all() {
    undisturbed(0, || {
        let root = TestRoot::new();
        let outer = TestPanel::new();
        set_child(&root, &outer);
        let theme = theme(5.0);
        // Each has a panel of its own with a style for it, as the parts of a template have that brings styles, and nothing stays of one when the next one comes.
        let one = |value: f64| {
            let panel = TestPanel::new();
            panel.styles().add(&style(Selectors::of_type_info(None, Class1::TYPE), &[0, 2], value));
            outer.add_child(&panel);
            let element = Class1::new();
            element.set_theme(&theme);
            panel.add_child(&element);
            element.apply_styling();
            assert_eq!(element.min_width(), value);
            let made = without_styles(&element);
            assert_eq!(element.min_width(), 5.0);
            panel.remove_child(&element);
            outer.remove_child(&panel);
            made
        };
        assert!(one(30.0).0 > 0);
        let (made, left) = one(40.0);
        assert_eq!((made, left.strong_count() > 0), (0, true));
        // A change of the theme lets go of what was made from it.
        theme.children().add(style(Selectors::class(Some(Selectors::nesting(None)), "b"), &[0], 50.0));
        assert_eq!(left.strong_count(), 0);
    });
}

#[test]
fn a_change_of_the_styles_of_one_control_takes_nothing_from_the_others() {
    undisturbed(0, || {
        let root = TestRoot::new();
        root.styles().add(&style(Selectors::of_type_info(None, Class1::TYPE), &[0, 2], 30.0));
        let (panel, beside) = (TestPanel::new(), TestPanel::new());
        set_child(&root, &panel);
        set_child(&root, &beside);
        let theme = theme(5.0);
        let element = Class1::new();
        element.set_theme(&theme);
        panel.add_child(&element);
        element.apply_styling();
        without_styles(&element);
        element.apply_styling();
        // An element below the other panel has the engine make something of the styles there, which then change.
        let style = style(Selectors::of_type_info(None, Class1::TYPE), &[0], 40.0);
        beside.styles().add(&style);
        let other = Class1::new();
        beside.add_child(&other);
        other.apply_styling();
        assert_eq!((element.min_width(), other.min_width()), (30.0, 40.0));
        beside.styles().remove(&style);
        assert_eq!(without_styles(&element).0, 0);
        assert_eq!(element.min_width(), 5.0);
    });
}

/// What was made of a list is looked for once, and again only after something was made of it anew: whatever is changed meanwhile, in the list or in a style
/// that came to it, the next element has it.
#[test]
fn a_list_that_nobody_asked_since_is_not_looked_for() {
    let (root, panel) = (TestRoot::new(), TestPanel::new());
    set_child(&root, &panel);
    let of = || Selectors::of_type_info(None, Class1::TYPE);
    let shown = || {
        let element = Class1::new();
        panel.add_child(&element);
        element.apply_styling();
        element.min_width()
    };
    let looked = || super::LOOKED_FOR.replace(0);
    let of_width = |value: f64| style(of(), &[0], value);
    let (one, two, three) = (of_width(1.0), of_width(2.0), of_width(3.0));
    panel.styles().add(&one);
    assert_eq!(shown(), 1.0);
    looked();
    panel.styles().add(&two);
    assert_eq!(looked(), 1);
    panel.styles().add(&three);
    panel.styles().remove(&three);
    panel.styles().add(&three);
    assert_eq!(looked(), 0);
    assert_eq!(shown(), 3.0);
    // The list is known again, with the style that came while it was not.
    panel.styles().remove(&three);
    assert_eq!((looked(), shown()), (1, 2.0));
    looked();
    // A style that left is in no list: its changes are nobody's.
    three.children().add(&style(Selectors::nesting(None), &[0], 4.0));
    assert_eq!(looked(), 0);
    // One in a style that came to the list while nobody knew it.
    panel.styles().add(&three);
    let nested = style(Selectors::nesting(None), &[0], 5.0);
    three.children().add(&nested);
    looked();
    assert_eq!(shown(), 5.0);
    three.children().remove(&nested);
    assert_ne!(looked(), 0);
    assert_eq!(shown(), 4.0);
}

/// All there is of a list is in one place. A change takes that out in one step for the list and for each theme that is based on it, and one more for what is
/// linked by no list, however much was made of them, and nothing of another list goes.
#[test]
fn a_change_of_a_list_takes_out_one_place_of_each() {
    undisturbed(0, || {
        let root = TestRoot::new();
        root.styles().add(&style(Selectors::of_type_info(None, Class1::TYPE), &[2], 30.0));
        let panel = TestPanel::new();
        set_child(&root, &panel);
        let (base, based, other) = (theme(5.0), theme(6.0), theme(7.0));
        based.set_based_on(Some(base.clone()));
        let shown = |theme: &Ref<ControlTheme>, class: &str| {
            let element = Class1::new();
            element.set_theme(theme);
            element.classes().add(class);
            panel.add_child(&element);
            element.apply_styling();
            (element.min_width(), element.double())
        };
        let is_known = |number: u32| super::ENGINE.with(|engine| engine.borrow().lists.contains_key(&number));
        let numbers = [base.known().number(), based.known().number(), other.known().number(), root.styles().known().number()];
        for theme in [&base, &based, &other] {
            shown(theme, "a");
            shown(theme, "b");
        }
        assert_eq!(numbers.map(is_known), [true; 4]);
        super::LISTS_TAKEN.set(0);
        base.children().add(style(Selectors::class(Some(Selectors::nesting(None)), "b"), &[0], 50.0));
        assert_eq!(super::LISTS_TAKEN.get(), 3);
        assert_eq!(numbers.map(is_known), [false, false, true, true]);
        assert_eq!([&base, &based, &other].map(|theme| shown(theme, "b")), [(50.0, 30.0), (50.0, 30.0), (7.0, 30.0)]);
        super::LISTS_TAKEN.set(0);
        root.styles().clear();
        assert_eq!(super::LISTS_TAKEN.get(), 2);
        assert_eq!(numbers.map(is_known), [true, true, true, false]);
        assert_eq!([&base, &based, &other].map(|theme| shown(theme, "b")), [(50.0, 0.0), (50.0, 0.0), (7.0, 0.0)]);
    });
}

/// A change of a list of setters is one of a setter, also of a style that had none: nothing listens at each style.
#[test]
fn a_rule_hears_of_other_setters_without_a_listener() {
    let (root, panel) = (TestRoot::new(), TestPanel::new());
    set_child(&root, &panel);
    let of = || Selectors::of_type_info(None, Class1::TYPE);
    let (one, empty) = (style(of(), &[0], 5.0), style(of(), &[], 0.0));
    root.styles().add(&one);
    root.styles().add(&empty);
    let shown = || {
        let element = Class1::new();
        panel.add_child(&element);
        element.apply_styling();
        (element.min_width(), element.double())
    };
    let none = Class1::new().double();
    assert_eq!(shown(), (5.0, none));
    assert_eq!((one.setters().collection_changed_handler_count(), empty.setters().collection_changed_handler_count()), (0, 0));
    empty.add_setter(Setter::new(Class1::double_property(), 7.0));
    assert_eq!(shown(), (5.0, 7.0));
    one.clear_setters();
    assert_eq!(shown(), (0.0, 7.0));
}

/// Controls with parts and elements of their own, with classes that have a bit and some that have none: whatever happens, those that go the way of another
/// one have and tell the same as those that find it by themselves.
#[test]
fn elements_that_go_the_way_of_others_tell_the_same() {
    type Seen = Vec<(Vec<(usize, u32, String)>, Vec<(f64, f64, f64, bool, usize)>)>;
    const CLASSES: [&str; 6] = ["a", "b", "c", "x", "y", "z"];
    ["a", "b", "c"].iter().for_each(|name| {
        super::mask_of(&[name.to_string()]);
    });
    use_up_the_bits();
    let run = |seed: u64, one_by_one: bool| -> Seen {
        ONE_BY_ONE.set(one_by_one);
        let mut chance = seed;
        let mut next = move |count: usize| {
            chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (chance >> 40) as usize % count
        };
        let root = TestRoot::new();
        let panel = TestPanel::new();
        set_child(&root, &panel);
        let mut value = 10.0;
        let mut setters = |next: &mut dyn FnMut(usize) -> usize| -> (Vec<usize>, f64) {
            value += 5.0;
            let from = next(4);
            ((0..1 + next(3)).map(|at| (from + at) % 4).collect(), value)
        };
        let theme = ControlTheme::for_type::<Class1>();
        for _ in 0..6 {
            let (own, part) = (CLASSES[next(6)], ["first", "second"][next(2)]);
            let selector = match next(3) {
                0 => Selectors::class(Some(Selectors::nesting(None)), own),
                1 => of_part(own, part),
                _ => Selectors::class(Some(of_part(own, part)), CLASSES[next(6)]),
            };
            let (which, value) = setters(&mut next);
            theme.children().add(style(selector, &which, value));
        }
        let styles: Vec<Ref<Style>> = (0..3)
            .map(|at| {
                let (which, value) = setters(&mut next);
                style(if at == 0 { Selectors::of_type_info(None, Class1::TYPE) } else { of_class(CLASSES[next(6)]) }, &which, value)
            })
            .collect();
        styles.iter().take(2).for_each(|style| root.styles().add(style));
        let controls: Vec<_> = (0..3).map(|_| control_with_parts(&theme)).collect();
        let all: Vec<Ref<Class1>> = controls.iter().flat_map(|(control, parts)| [control, &parts[0], &parts[1]]).cloned().collect();
        let told: Rc<RefCell<Vec<(usize, u32, String)>>> = Rc::default();
        let mut listeners = Vec::new();
        for (at, element) in all.iter().enumerate() {
            for property in properties() {
                let (told, id, reacts) = (told.clone(), property.id(), at % 3 == 1 && next(6) == 0);
                let to = all[at - at % 3].downgrade();
                listeners.push(element.property_changed_for(id, move |change| {
                    let change = change.to_owned_args();
                    told.borrow_mut().push((at, id, format!("{:?} -> {:?}", change.old_value(), change.new_value())));
                    // A handler of a part has the control change while others are told.
                    if let Some(control) = to.upgrade().filter(|_| reacts) {
                        control.classes().add("z");
                    }
                }));
            }
        }
        let mut is_in = [false; 3];
        let mut seen = Seen::new();
        for step in 0..60 {
            let at = next(all.len());
            match next(10) {
                0..5 => {
                    let (element, class) = (&all[if next(3) == 0 { at } else { at - at % 3 }], CLASSES[next(6)]);
                    if !element.classes().remove(class) {
                        element.classes().add(class);
                    }
                }
                5 | 6 => {
                    let at = at / 3;
                    if is_in[at] { panel.remove_child(&controls[at].0) } else { panel.add_child(&controls[at].0) }
                    is_in[at] = !is_in[at];
                }
                7 => {
                    let style = &styles[next(3)];
                    if !root.styles().remove(style) {
                        root.styles().add(style);
                    }
                }
                8 => match next(3) {
                    0 => all[at].set_min_width(step as f64),
                    1 => all[at].clear_value(Layoutable::min_width_property()),
                    _ => all[at].set_current_value(Class1::double_property(), step as f64),
                },
                _ => all[at].on_control_theme_changed(),
            }
            all.iter().for_each(|element| {
                element.apply_styling();
            });
            let values = |element: &Ref<Class1>| {
                (element.min_width(), element.opacity(), element.double(), element.use_layout_rounding(), element.values().applied_styles())
            };
            seen.push((std::mem::take(&mut *told.borrow_mut()), all.iter().map(values).collect()));
        }
        drop(listeners);
        ONE_BY_ONE.set(false);
        seen
    };
    let (mut turns, mut endings) = (0, 0);
    for seed in 1..=400 {
        let one_by_one = run(seed, true);
        assert_eq!((take_turns(), take_endings()), (0, 0));
        let known = run(seed, false);
        turns += take_turns();
        endings += take_endings();
        for (step, (one_by_one, known)) in one_by_one.iter().zip(&known).enumerate() {
            assert_eq!(one_by_one, known, "seed {seed}, step {step}");
        }
    }
    assert!(turns >= self::turns(400) && endings > 400, "{turns} went the way of others, {endings} lost their rules in one step");
}

/// A class that no rule of an element asks for is not even looked for by its name. A rule that comes later and asks for it finds it.
#[test]
fn a_class_that_no_rule_of_an_element_asks_for_is_not_looked_for() {
    let looked = || super::names::LOOKED_UP.replace(0);
    let of = |class: &str| Selectors::class(Some(Selectors::of_type_info(None, Class1::TYPE)), class);
    let (root, other) = (TestRoot::new(), TestRoot::new());
    let focused = style(of(":focus"), &[1], 40.0);
    root.styles().add(style(of(":pointerover"), &[0], 30.0));
    other.styles().add(&focused);
    let (element, beside) = (Class1::new(), Class1::new());
    set_child(&root, &element);
    set_child(&other, &beside);
    beside.set_pseudo_class(":focus", true);
    assert_eq!(beside.opacity(), 0.4, "a selector names the class");
    element.set_pseudo_class(":pointerover", true);
    element.set_pseudo_class(":pointerover", false);
    looked();
    for _ in 0..3 {
        element.set_pseudo_class(":focus", true);
        element.set_pseudo_class(":focus", false);
    }
    element.set_pseudo_class(":focus", true);
    assert_eq!(looked(), 0, "a rule asks for :pointerover alone");
    element.set_pseudo_class(":pointerover", true);
    assert_eq!((looked(), element.min_width(), element.opacity()), (1, 30.0, 1.0));
    assert!(other.styles().remove(&focused));
    root.styles().add(&focused);
    element.apply_styling();
    assert_eq!((element.min_width(), element.opacity()), (30.0, 0.4));
    element.set_pseudo_class(":focus", false);
    element.set_pseudo_class(":pointerover", false);
    assert_eq!((element.min_width(), element.opacity()), (0.0, 1.0));
}

/// Classes come and go at elements whose rules ask for a few of them, and the rules come and go too: each element has the value of the last rule whose
/// classes it has. There are more classes than bits.
#[test]
fn classes_that_come_and_go_unseen_are_there_for_the_rules_that_ask_for_them() {
    let names: Vec<String> = (0..200).map(|index| format!("{}{index}", ["c", ":state", "a-long-name-of-a-class-", "é"][index % 4])).collect();
    let of = |kind: &'static TypeInfo, classes: &[usize]| {
        classes.iter().fold(Selectors::of_type_info(None, kind), |selector, class| Selectors::class(Some(selector), &names[*class]))
    };
    let mut chance = 11_u64;
    let mut next = move |count: usize| {
        chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        (chance >> 40) as usize % count
    };
    let root = TestRoot::new();
    // Rules for another kind of element give every class its number, in an order of their own.
    let mut order: Vec<usize> = (0..names.len()).collect();
    for at in (1..order.len()).rev() {
        order.swap(at, next(at + 1));
    }
    order.iter().for_each(|class| root.styles().add(style(of(Class3::TYPE, &[*class]), &[0], 1.0)));
    let panel = TestPanel::new();
    set_child(&root, &panel);
    let other = Class3::new();
    set_child(&panel, &other);
    other.apply_styling();
    let elements: Vec<_> = (0..4).map(|_| Class1::new()).collect();
    elements.iter().for_each(|element| set_child(&panel, element));
    // Of these twelve each rule asks for one or two.
    let few: Vec<usize> = (0..12).map(|_| next(names.len())).collect();
    let rules: Vec<_> = (0..16)
        .map(|index| {
            let classes: Vec<usize> = (0..1 + next(2)).map(|_| few[next(few.len())]).collect();
            let classes = if classes.len() == 2 && classes[0] == classes[1] { vec![classes[0]] } else { classes };
            (style(of(Class1::TYPE, &classes), &[2], 10.0 + index as f64), classes)
        })
        .collect();
    let mut on: Vec<usize> = Vec::new();
    let mut has: Vec<Vec<usize>> = vec![Vec::new(); elements.len()];
    let mut turned = 0;
    for step in 0..6_000 {
        if next(40) == 0 {
            let rule = next(rules.len());
            match on.iter().position(|known| *known == rule) {
                Some(at) => {
                    on.remove(at);
                    assert!(panel.styles().remove(&rules[rule].0));
                }
                None if on.len() < 5 => {
                    on.push(rule);
                    panel.styles().add(&rules[rule].0);
                }
                None => {}
            }
            elements.iter().for_each(|element| {
                element.apply_styling();
            });
        } else {
            let at = next(elements.len());
            let class = if next(2) == 0 { few[next(few.len())] } else { next(names.len()) };
            let is_there = match has[at].iter().position(|known| *known == class) {
                Some(known) => {
                    has[at].remove(known);
                    false
                }
                None => {
                    has[at].push(class);
                    true
                }
            };
            elements[at].pseudo_classes().set(&names[class], is_there);
        }
        for (element, has) in elements.iter().zip(&has) {
            let expected = on.iter().rev().find(|rule| rules[**rule].1.iter().all(|class| has.contains(class))).map_or(0.0, |rule| 10.0 + *rule as f64);
            assert_eq!(element.double(), expected, "step {step}");
            turned += usize::from(expected != 0.0);
        }
    }
    assert!(turned > 2_000, "{turned} times a rule was on");
}

/// An element has one activator for each of its rules that ask for more than classes, in the order of the rules, and a list with room for no more. Where a
/// rule goes, those that stay keep the list they are in.
#[test]
fn the_activators_of_an_element_are_those_of_its_rules() {
    let nth = |offset: i32, value: f64| style(Selectors::nth_child(Some(Selectors::of_type_info(None, Class1::TYPE)), 2, offset), &[0], value);
    let (root, panel, element) = (TestRoot::new(), TestPanel::new(), Class1::new());
    panel.add_child(&element);
    let rules = [nth(1, 10.0), nth(2, 20.0), nth(1, 30.0), nth(2, 40.0)];
    rules[..3].iter().for_each(|rule| root.styles().add(rule));
    set_child(&root, &panel);
    let now = || {
        element.apply_styling();
        let (activators, room) = element.values().activators();
        assert_eq!(activators, panel.listener_count());
        (activators, room, element.min_width())
    };
    assert_eq!(now(), (3, 3, 30.0));
    assert!(root.styles().remove(&rules[1]));
    assert_eq!(now(), (2, 3, 30.0));
    root.styles().insert(0, &rules[3]);
    assert_eq!(now(), (3, 3, 30.0));
    assert!(root.styles().remove(&rules[2]));
    assert_eq!(now(), (2, 3, 10.0));
    // Another place among the children: each rule hears of it.
    panel.insert_child(0, &Class1::new());
    assert_eq!(element.min_width(), 40.0);
    element.classes().add("none asks for it");
    assert_eq!(element.min_width(), 40.0);
    root.styles().clear();
    assert_eq!(now(), (0, 0, 0.0));
}
