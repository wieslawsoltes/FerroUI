//! What elements share of the resources they found is what each of them would have found by itself.

use super::found::ALONE;
use crate::controls::{ResourceDictionary, ResourceKey};
use crate::data::{BindingBase, BindingExpressionBase, ResourceFound};
use crate::layout::Layoutable;
use crate::reactive::Subscription;
use crate::styling::test_support::*;
use crate::styling::{Selectors, Setter, Style, ThemeVariant};
use crate::{BoxedValue, FerroObject, FerroProperty, Ref, StyledElement, Visual};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A binding to a resource, as the markup makes it.
struct Follows(&'static str, &'static Cell<u32>);

impl BindingBase for Follows {
    fn create_instance(&self, _: &FerroObject, _: Option<&'static FerroProperty>, _: Option<&Ref<FerroObject>>) -> Rc<dyn BindingExpressionBase> {
        unreachable!("only looked up")
    }

    fn is_resource_reference(&self) -> bool {
        true
    }

    fn resolve_resource(&self, target: &StyledElement, _: &'static FerroProperty, _: &mut ResourceFound) -> Option<Option<BoxedValue>> {
        self.1.set(self.1.get() + 1);
        let found = target.try_find_resource(&ResourceKey::from(self.0), target.actual_theme_variant().as_ref());
        Some(found.unwrap_or_else(|| Some(FerroProperty::unset_value())))
    }
}

fn looks() -> &'static Cell<u32> {
    Box::leak(Box::default())
}

fn follow(style: &Style, property: &'static FerroProperty, key: &'static str, looks: &'static Cell<u32>) {
    style.add_setter(Setter::new_binding_base(property, Rc::new(Follows(key, looks))));
}

fn on_class(class: &str) -> Ref<Style> {
    Style::with_selector(Selectors::class(Some(Selectors::of_type_info(None, Class1::TYPE)), class))
}

/// The properties styles give values here: three each element may have from the state, and one that inherits and has an effective value.
fn properties() -> [&'static FerroProperty; 4] {
    [
        Layoutable::min_width_property().as_property(),
        Visual::opacity_property().as_property(),
        Class1::double_property().as_property(),
        Layoutable::use_layout_rounding_property().as_property(),
    ]
}

fn values(element: &Class1) -> (f64, f64, f64, bool) {
    (element.min_width(), element.opacity(), element.double(), element.use_layout_rounding())
}

#[test]
fn elements_with_the_same_resources_have_the_same_state() {
    let (root, asked) = (TestRoot::new(), looks());
    let panel = TestPanel::new();
    set_child(&root, &panel);
    let resources = root.resources();
    resources.add_value("wide", 40.0);
    resources.add_value("hot", 0.5);
    let style = Style::with_selector(Selectors::of_type_info(None, Class1::TYPE));
    follow(&style, Layoutable::min_width_property().as_property(), "wide", asked);
    root.styles().add(&style);
    let hot = on_class("hot");
    follow(&hot, Visual::opacity_property().as_property(), "hot", asked);
    root.styles().add(&hot);
    let all: Vec<Ref<Class1>> = (0..8).map(|_| Class1::new()).collect();
    for element in &all {
        panel.add_child(element);
        element.apply_styling();
        assert_eq!((element.min_width(), element.opacity()), (40.0, 1.0));
    }
    // One look for all of them, and none for the rule that is off.
    assert_eq!(asked.replace(0), 1);
    let told = Rc::new(Cell::new(0));
    let hearers: Vec<Subscription> = all
        .iter()
        .map(|element| {
            let told = told.clone();
            element.property_changed_for(Layoutable::min_width_property().as_property().id(), move |_| told.set(told.get() + 1))
        })
        .collect();
    all.iter().for_each(|element| element.classes().add("hot"));
    assert_eq!((asked.replace(0), told.get()), (1, 0));
    // Another value is told once at each element, and those that have the rule have the other resource still.
    assert!(resources.remove(&"wide".into()));
    assert_eq!((told.replace(0), all[0].min_width()), (8, 0.0));
    resources.add_value("wide", 50.0);
    assert_eq!(told.replace(0), 8);
    assert!(all.iter().all(|element| (element.min_width(), element.opacity()) == (50.0, 0.5)));
    // An element with a resource of its own has that.
    all[3].resources().add_value("wide", 60.0);
    assert_eq!((all[3].min_width(), all[4].min_width(), told.replace(0)), (60.0, 50.0, 1));
    drop(hearers);
}

#[test]
fn what_elements_share_is_what_each_of_them_finds() {
    /// What was told at an element in a step, and what the elements have after it.
    type Seen = Vec<(Vec<(usize, u32, String)>, Vec<(f64, f64, f64, bool)>)>;
    const KEYS: [&str; 4] = ["a", "b", "c", "themed"];
    let run = |seed: u64, alone: bool| -> Seen {
        ALONE.set(alone);
        let mut chance = seed;
        let mut next = move |count: usize| {
            chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (chance >> 40) as usize % count
        };
        let (root, asked) = (TestRoot::new(), looks());
        let panel = TestPanel::new();
        set_child(&root, &panel);
        let [width, opacity, double, rounding] = properties();
        for (at, class) in ["", "a", "b", "c", "d"].into_iter().enumerate() {
            let style = if class.is_empty() { Style::with_selector(Selectors::of_type_info(None, Class1::TYPE)) } else { on_class(class) };
            match at {
                0 => {
                    follow(&style, width, "a", asked);
                    follow(&style, double, "themed", asked);
                }
                1 => {
                    follow(&style, width, "b", asked);
                    style.add_setter(Setter::new(Visual::opacity_property(), 0.25));
                }
                2 => follow(&style, opacity, "c", asked),
                3 => {
                    follow(&style, rounding, "flag", asked);
                    follow(&style, double, "a", asked);
                }
                _ => style.add_setter(Setter::new(Layoutable::min_width_property(), 9.0)),
            }
            root.styles().add(&style);
        }
        for (variant, value) in [(ThemeVariant::light(), 1.0), (ThemeVariant::dark(), 2.0)] {
            let themed = ResourceDictionary::new();
            themed.add_value("themed", value);
            themed.add_value("c", value / 4.0);
            root.resources().add_theme_dictionary(variant, &themed);
        }
        let panels = [TestPanel::new(), TestPanel::new()];
        panels.iter().for_each(|inner| panel.add_child(inner));
        let all: Vec<Ref<Class1>> = (0..5).map(|_| Class1::new()).collect();
        let mut parents = [0; 5];
        all.iter().for_each(|element| panels[0].add_child(element));
        let told: Rc<RefCell<Vec<(usize, u32, String)>>> = Rc::default();
        let mut listeners = Vec::new();
        for (at, element) in all.iter().enumerate() {
            for property in properties() {
                let (told, id) = (told.clone(), property.id());
                listeners.push(element.property_changed_for(id, move |change| {
                    let change = change.to_owned_args();
                    told.borrow_mut().push((at, id, format!("{:?} -> {:?}", change.old_value(), change.new_value())));
                }));
            }
        }
        // Places a resource may be at: above all, above some, and at an element.
        let places: [Ref<StyledElement>; 5] =
            [root.clone().upcast(), panel.clone().upcast(), panels[0].clone().upcast(), panels[1].clone().upcast(), all[0].clone().upcast()];
        let mut seen = Seen::new();
        for step in 0..80 {
            let element = next(all.len());
            match next(12) {
                0..4 => {
                    let class = ["a", "b", "c", "d"][next(4)];
                    if !all[element].classes().remove(class) {
                        all[element].classes().add(class);
                    }
                }
                4..7 => {
                    let (resources, key) = (places[next(places.len())].resources(), KEYS[next(3)]);
                    if !resources.remove(&key.into()) || next(2) == 0 {
                        // Some values are the same as another one, and some are none for the property.
                        match next(5) {
                            0 => resources.add_value(key, "text".to_string()),
                            value => resources.add_value(key, value as f64),
                        }
                    }
                }
                7 => {
                    let resources = places[next(4)].resources();
                    if !resources.remove(&"flag".into()) {
                        resources.add_value("flag", next(2) == 0);
                    }
                }
                8 => {
                    let variant = [ThemeVariant::light(), ThemeVariant::dark()][next(2)].clone();
                    places[next(4)].set_value(ThemeVariant::requested_theme_variant_property(), Some(variant));
                }
                9 => {
                    let to = 1 - parents[element];
                    panels[parents[element]].remove_child(&all[element]);
                    panels[to].add_child(&all[element]);
                    parents[element] = to;
                }
                10 => all[element].set_min_width(step as f64),
                _ => all[element].clear_value(Layoutable::min_width_property()),
            }
            all.iter().for_each(|element| {
                element.apply_styling();
            });
            // The changes of one element after a change of resources come in the order of its rules, not in that of the look-ups.
            let mut told = std::mem::take(&mut *told.borrow_mut());
            told.sort();
            seen.push((told, all.iter().map(|element| values(element)).collect::<Vec<_>>()));
        }
        drop(listeners);
        ALONE.set(false);
        seen
    };
    for seed in 1..=200 {
        let (alone, shared) = (run(seed, true), run(seed, false));
        for (step, (alone, shared)) in alone.iter().zip(&shared).enumerate() {
            assert_eq!(alone, shared, "seed {seed}, step {step}");
        }
    }
}
