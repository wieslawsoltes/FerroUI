//! What elements share of the resources they found is what each of them would have found by itself.

use super::found::{ALONE, SEARCHES};
use crate::controls::{ResourceDictionary, ResourceKey};
use crate::data::{BindingBase, BindingExpressionBase, BindingPriority, ReflectionBinding, ResourceFound};
use crate::language_binding::{set_hooks, Hears, Hooks, Marks};
use crate::layout::Layoutable;
use crate::reactive::Subscription;
use crate::styling::test_support::*;
use crate::styling::{Selectors, Setter, Style, ThemeVariant};
use crate::{BoxedValue, FerroObject, FerroProperty, Ref, StyledElement, Visual};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What is counted where an expression is made, which only who asks for one has.
const MADE: u32 = 1000;

/// A binding to a resource, as the markup makes it.
struct Follows(&'static str, &'static Cell<u32>);

impl BindingBase for Follows {
    fn create_instance(&self, target: &FerroObject, property: Option<&'static FerroProperty>, anchor: Option<&Ref<FerroObject>>) -> Rc<dyn BindingExpressionBase> {
        self.1.set(self.1.get() + MADE);
        ReflectionBinding::new(self.0).create_instance(target, property, anchor)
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
    // The setter is what gives the value, as an expression would be, while its rule is on.
    let giver = |property| crate::language_binding::expression_priority(&all[0], property);
    let [width, opacity, double, _] = properties();
    assert_eq!([width, opacity, double].map(giver), [Some(BindingPriority::Style), None, None]);
    assert_eq!(asked.replace(0), MADE);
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
    assert_eq!([width, opacity, double].map(giver), [Some(BindingPriority::Style), Some(BindingPriority::StyleTrigger), None]);
    assert_eq!(asked.replace(0), 2 * MADE);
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

/// The resource of a setter that a stronger rule covers is looked for when that rule goes, and not before: a theme has many that nobody ever sees.
#[test]
fn a_resource_nobody_sees_is_not_looked_for() {
    let (root, covered, shown) = (TestRoot::new(), looks(), looks());
    let resources = root.resources();
    resources.add_value("covered", 40.0);
    resources.add_value("shown", 50.0);
    let style = Style::with_selector(Selectors::of_type_info(None, Class1::TYPE));
    follow(&style, Layoutable::min_width_property().as_property(), "covered", covered);
    root.styles().add(&style);
    let hot = on_class("hot");
    follow(&hot, Layoutable::min_width_property().as_property(), "shown", shown);
    root.styles().add(&hot);
    let element = Class1::new();
    element.classes().add("hot");
    set_child(&root, &element);
    element.apply_styling();
    assert_eq!((element.min_width(), shown.replace(0), covered.get()), (50.0, 1, 0));
    // Another value of it is not looked for either.
    assert!(resources.remove(&"covered".into()));
    resources.add_value("covered", 45.0);
    assert_eq!((element.min_width(), covered.get()), (50.0, 0));
    element.classes().remove("hot");
    assert_eq!((element.min_width(), covered.replace(0)), (45.0, 1));
    element.classes().add("hot");
    assert_eq!((element.min_width(), covered.get()), (50.0, 0));
}

/// What a setter finds while the resource is built is what every later one finds. The first element looks twice, since the look that builds the resource is
/// not kept; the others have what its second look found.
#[test]
fn a_resource_that_is_built_while_a_setter_looks_for_it_is_that_of_every_element() {
    let (root, panel, asked) = (TestRoot::new(), TestPanel::new(), looks());
    set_child(&root, &panel);
    root.resources().add_value("wide", 40.0);
    let above = panel.downgrade();
    panel.resources().add_deferred_fn("wide", move |_| {
        let above = above.upgrade()?.find_resource(&"wide".into())?;
        Some(Rc::new(above.downcast_ref::<f64>()? + 1.0))
    });
    let style = Style::with_selector(Selectors::of_type_info(None, Class1::TYPE));
    follow(&style, Layoutable::min_width_property().as_property(), "wide", asked);
    root.styles().add(&style);
    let hot = on_class("hot");
    follow(&hot, Class1::double_property().as_property(), "wide", looks());
    root.styles().add(&hot);
    let all: Vec<Ref<Class1>> = (0..4).map(|_| Class1::new()).collect();
    let look = |element: &Ref<Class1>| {
        panel.add_child(element);
        element.apply_styling();
        (element.min_width(), asked.replace(0))
    };
    assert_eq!(all.iter().map(look).collect::<Vec<_>>(), [(41.0, 2), (41.0, 0), (41.0, 0), (41.0, 0)]);
    // Another rule asks for the same resource when it was built.
    for element in &all {
        element.classes().add("hot");
        assert_eq!((element.min_width(), element.double()), (41.0, 41.0));
    }
}

/// An element that is asked for its resources where its state was looked for has them. A state that a class turned to has some that were known before, for
/// which nobody looked there.
#[test]
fn an_element_looks_for_its_resources_once_at_a_place() {
    let (root, asked) = (TestRoot::new(), looks());
    let resources = root.resources();
    resources.add_value("wide", 40.0);
    resources.add_value("hot", 0.5);
    let style = Style::with_selector(Selectors::of_type_info(None, Class1::TYPE));
    follow(&style, Layoutable::min_width_property().as_property(), "wide", asked);
    root.styles().add(&style);
    let hot = on_class("hot");
    follow(&hot, Visual::opacity_property().as_property(), "hot", asked);
    root.styles().add(&hot);
    let element = Class1::new();
    set_child(&root, &element);
    element.apply_styling();
    let searches = || {
        SEARCHES.set(0);
        element.values().style_resources_changed(&element, None);
        SEARCHES.get()
    };
    assert_eq!((searches(), element.min_width()), (0, 40.0));
    assert!(resources.remove(&"wide".into()));
    assert_eq!((searches(), element.min_width()), (0, 0.0));
    // A change that nobody was told of.
    crate::controls::shared_lookups::changed();
    assert_eq!([searches(), searches()], [1, 0]);
    element.classes().add("hot");
    assert_eq!([searches(), searches()], [1, 0]);
    assert_eq!((element.min_width(), element.opacity()), (0.0, 0.5));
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
            seen.push((std::mem::take(&mut *told.borrow_mut()), all.iter().map(|element| values(element)).collect::<Vec<_>>()));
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

/// Four properties that follow a resource, each by a rule of its own: the first always, the others with a class. What one change of the theme variant
/// tells an element that went `way`, by the numbers of the properties: `+n` and `-n` turn a class, `n!` gives the element a value of its own and `n?`
/// takes it off. With `reacts` the first change that is told has a handler give another property a value, and take it off again.
fn told_after(way: &[&str], reacts: bool, alone: bool, is_known: bool) -> Vec<usize> {
    ALONE.set(alone);
    let (root, asked) = (TestRoot::new(), looks());
    let properties = [Layoutable::min_width_property(), Visual::opacity_property(), Class1::double_property(), Layoutable::min_height_property()];
    // The last rule is for the property of the one before it.
    const KEYS: [&str; 5] = ["none", "one", "two", "three", "four"];
    for (at, property) in properties.iter().chain(&properties[3..]).enumerate() {
        let style = if at == 0 { Style::with_selector(Selectors::of_type_info(None, Class1::TYPE)) } else { on_class(KEYS[at]) };
        follow(&style, property.as_property(), KEYS[at], asked);
        root.styles().add(&style);
    }
    for (variant, value) in [(ThemeVariant::light(), 0.25), (ThemeVariant::dark(), 0.5)] {
        let themed = ResourceDictionary::new();
        KEYS.iter().for_each(|key| themed.add_value(*key, value));
        root.resources().add_theme_dictionary(variant, &themed);
    }
    root.set_value(ThemeVariant::requested_theme_variant_property(), Some(ThemeVariant::light()));
    // What comes before `in` is so when the element comes into the tree.
    let go = |element: &Ref<Class1>| {
        for step in way {
            let number = |text: &str| text.parse::<usize>().expect("a number");
            match step.split_at(1) {
                ("i", _) => set_child(&root, element),
                ("+", class) => element.classes().add(KEYS[number(class)]),
                ("-", class) => assert!(element.classes().remove(KEYS[number(class)])),
                (at, "!") => element.set_value(properties[number(at)], 0.75),
                (at, _) => element.clear_value(properties[number(at)]),
            }
            if element.is_attached_to_logical_tree() {
                element.apply_styling();
            }
        }
    };
    // Another element goes there before: where nobody hears the changes, this one takes the ways that one found.
    let first = is_known.then(|| {
        set_hooks(quiet_binding());
        let first = Class1::new();
        go(&first);
        first
    });
    let element = Class1::new();
    go(&element);
    let told: Rc<RefCell<Vec<usize>>> = Rc::default();
    let hearers: Vec<Subscription> = (0..4)
        .map(|at| {
            let (told, weak) = (told.clone(), element.downgrade());
            element.property_changed_for(properties[at].as_property().id(), move |_| {
                told.borrow_mut().push(at);
                let element = weak.upgrade().expect("the element is there");
                if reacts && told.borrow().len() == 1 {
                    element.set_value(Layoutable::max_width_property(), 7.0);
                    element.clear_value(Layoutable::max_width_property());
                }
            })
        })
        .collect();
    root.set_value(ThemeVariant::requested_theme_variant_property(), Some(ThemeVariant::dark()));
    drop((hearers, first));
    ALONE.set(false);
    let now = properties.map(|property| element.get_value(property));
    assert!(told.borrow().iter().all(|at| now[*at] == 0.5), "{way:?}: {now:?}");
    told.take()
}

/// A listener hears of a change of resources in the order in which the setters first gave the element a value.
#[test]
fn a_change_of_resources_is_told_in_the_order_in_which_the_setters_gave_values() {
    let ways: [(&[&str], &[usize]); 13] = [
        // All at once: the strongest rule first.
        (&["+1", "+2", "+3", "in"], &[3, 2, 1, 0]),
        // One after the other.
        (&["in", "+1", "+2", "+3"], &[0, 1, 2, 3]),
        (&["in", "+3", "+1", "+2"], &[0, 3, 1, 2]),
        (&["+2", "in", "+3"], &[2, 0, 3]),
        // A rule that is off keeps its place, and tells nothing.
        (&["in", "+3", "-3", "+1", "+3"], &[0, 3, 1]),
        (&["+3", "in", "-3", "+1", "+3"], &[3, 0, 1]),
        (&["in", "+3", "-3", "+1"], &[0, 1]),
        // A value of the element itself hid a setter, which gives its first one later.
        (&["+1", "1!", "in", "1?"], &[0, 1]),
        (&["+1", "+2", "2!", "in", "+3", "2?"], &[1, 0, 3, 2]),
        // One that came over it later leaves its place.
        (&["+1", "in", "1!", "1?"], &[1, 0]),
        (&["+1", "in", "1!"], &[0]),
        // A rule that was on under a stronger one gives its first value when that one goes: after those that gave one before.
        (&["+1", "+3", "+4", "in", "-4"], &[1, 0, 3]),
        (&["+1", "+3", "+4", "in", "-4", "+4", "-4"], &[1, 0, 3]),
    ];
    crate::property_store::take_turns();
    for is_known in [false, true] {
        for (way, told) in ways {
            for (reacts, alone) in [(false, false), (false, true), (true, false), (true, true)] {
                let (by, case) = (told_after(way, reacts, alone, is_known), format!("a handler: {reacts}, each element by itself: {alone}, a known way: {is_known}"));
                assert_eq!(by, told, "{way:?}, {case}");
            }
        }
    }
    assert_ne!(crate::property_store::take_turns(), 0, "no way was known");
}

/// A binding that hears no change.
fn quiet_binding() -> &'static Hooks {
    &Hooks {
        watch: |_, _| {},
        look: || {},
        is_own: |_| false,
        hears: |_, _| false,
        hearer: |_| Some((1, Marks::default())),
        hears_on: |_, _| Hears::No,
        hears_inherited: |_, _| true,
        asks_inherited: |_, _| true,
        assets: |_, _| None,
        keys: |_, _| {},
    }
}
