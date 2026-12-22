//! An element that gets the rules of another one like it in one step ([`super::known_set`]) has what a styling pass of its own gives it.

use super::ONE_BY_ONE;
use crate::layout::Layoutable;
use crate::property_store::take_beginnings;
use crate::styling::test_support::*;
use crate::styling::{ControlTheme, Selector, Selectors, Setter, Style};
use crate::{FerroProperty, Ref, Visual};
use std::cell::RefCell;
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
}
