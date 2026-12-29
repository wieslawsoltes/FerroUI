//! The rules of the elements of a subtree that enters a tree: what is known of one element is known of the next one like it, until something changes
//! (`Plain`). Each case runs at both engines, and the one with a frame for each style, which asks every host for every element, is the judge.

use crate::controls::{IResourceNode, ResourceDictionary, ResourceKey, ResourceValue};
use crate::layout::{Layoutable, LayoutableImpl};
use crate::reactive::Subscription;
use crate::styling::test_support::*;
use crate::styling::testing::use_new_engine;
use crate::styling::{ControlTheme, IStyle, Selector, Selectors, Setter, Style, ThemeVariant};
use crate::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Gives the elements it matches a width.
fn width(selector: Selector, value: f64) -> Ref<Style> {
    Style::with_setters(selector, [Setter::new(Layoutable::min_width_property(), value)])
}

fn theme(value: f64) -> Ref<ControlTheme> {
    let theme = ControlTheme::for_type::<Class1>();
    theme.add_setter(Setter::new(Layoutable::min_width_property(), value));
    theme
}

fn of() -> Selector {
    Selectors::of_type::<Class1>()
}

/// Gives a host rules that are for none of the elements, so many that its list is one of those of each: a short one is left out where it is not for
/// the kind of an element (`Styles::speaks_to`), and what was found with it is asked for no other element.
fn add_rules_for_others(host: &StyledElement) {
    for _ in 0..5 {
        host.styles().add(width(Selectors::of_type::<Class2>(), 99.0));
    }
}

fn root() -> Ref<TestRoot> {
    let root = TestRoot::new();
    add_rules_for_others(&root);
    root
}

/// A panel with `count` elements, in no tree yet.
fn panel(count: usize) -> (Ref<TestPanel>, Vec<Ref<Class1>>) {
    let panel = TestPanel::new();
    let items: Vec<_> = (0..count).map(|_| Class1::new()).collect();
    items.iter().for_each(|item| set_child(&panel, item));
    (panel, items)
}

/// The widths the elements were given where they came into the tree, and those after a pass for what is not applied by then.
fn widths(items: &[Ref<Class1>]) -> Vec<f64> {
    let now = items.iter().map(|item| item.min_width()).collect::<Vec<_>>();
    items.iter().for_each(|item| assert!(item.apply_styling()));
    now.into_iter().chain(items.iter().map(|item| item.min_width())).collect()
}

/// What `case` gives at both engines.
#[track_caller]
fn at_both(case: impl Fn() -> Vec<f64>) -> Vec<f64> {
    use_new_engine(false);
    let judge = case();
    use_new_engine(true);
    assert_eq!(case(), judge, "the engine that shares rules gives something else");
    judge
}

/// The widths of `items` where all are right at once.
fn at_once(items: &[f64]) -> Vec<f64> {
    [items, items].concat()
}

#[test]
fn a_rule_that_comes_while_a_subtree_is_attached_is_for_the_elements_after_it() {
    for (above, by_a_value) in [(false, false), (false, true), (true, false), (true, true)] {
        let seen = at_both(|| {
            let (root, outer, (inner, items)) = (root(), TestPanel::new(), panel(4));
            add_rules_for_others(&outer);
            items[1].set_name(Some("tells".into()));
            root.styles().add(Style::with_setters(of().name("tells"), [Setter::new(Class1::double_property(), 1.0)]));
            set_child(&outer, &inner);
            let host: Ref<Visual> = if above { outer.clone().upcast() } else { root.clone().upcast() };
            // Told while it is attached: by the event, or by a value that a rule gives it there.
            let _told = if by_a_value {
                // The new rule has the value of the other one applied anew, which tells it again.
                let is_first = Cell::new(true);
                items[1].property_changed_for(Class1::double_property().id(), move |_| {
                    if is_first.replace(false) {
                        host.styles().add(width(of(), 5.0));
                    }
                })
            } else {
                items[1].attached_to_logical_tree(move |_| host.styles().add(width(of(), 5.0)))
            };
            set_child(&root, &outer);
            widths(&items)[4..].to_vec()
        });
        assert_eq!(seen, [5.0; 4], "above: {above}, by a value: {by_a_value}");
    }
}

#[test]
fn a_rule_that_goes_while_a_subtree_is_attached_is_not_for_the_elements_after_it() {
    let seen = at_both(|| {
        let (root, (panel, items)) = (root(), panel(4));
        let rule = width(of(), 5.0);
        root.styles().add(rule.clone());
        let host = root.clone();
        let _told = items[1].attached_to_logical_tree(move |_| assert!(host.styles().remove(rule.clone())));
        set_child(&root, &panel);
        widths(&items)
    });
    assert_eq!(seen, at_once(&[0.0; 4]));
}

/// A style of other code: nobody is told that it has other rules.
struct Foreign(RefCell<Rc<Vec<Rc<dyn IStyle>>>>);

impl IResourceNode for Foreign {
    fn has_resources(&self) -> bool {
        false
    }

    fn try_get_resource(&self, _key: &ResourceKey, _theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        None
    }
}

impl IStyle for Foreign {
    fn children(&self) -> Rc<Vec<Rc<dyn IStyle>>> {
        self.0.borrow().clone()
    }
}

#[test]
fn a_style_of_other_code_that_changes_while_a_subtree_is_attached() {
    let seen = at_both(|| {
        let (root, (panel, items)) = (root(), panel(4));
        let style = Rc::new(Foreign(RefCell::new(Rc::new(Vec::new()))));
        root.styles().add(style.clone() as Rc<dyn IStyle>);
        let _told = items[1].attached_to_logical_tree(move |_| *style.0.borrow_mut() = Rc::new(vec![width(of(), 5.0).into()]));
        set_child(&root, &panel);
        widths(&items)
    });
    assert_eq!(seen, at_once(&[0.0, 0.0, 5.0, 5.0]));
}

#[test]
fn a_theme_that_comes_while_a_subtree_is_attached() {
    for above in [false, true] {
        at_both(|| {
            let (root, (panel, items)) = (root(), panel(4));
            let host: Ref<Visual> = if above { panel.clone().upcast() } else { root.clone().upcast() };
            let _told = items[1].attached_to_logical_tree(move |_| host.resources().add(Class1::TYPE, Some(boxed(theme(7.0)))));
            set_child(&root, &panel);
            widths(&items)
        });
    }
}

/// Elements that come back into a tree have their theme applied still, and nothing else for their kind: the next one like them, which is new, is given the
/// theme of the kind. That is the one they have, or another one where theirs is a value of their own.
#[test]
fn a_new_element_after_those_that_come_back_with_their_theme_has_the_theme_of_the_kind() {
    for of_their_own in [false, true] {
        let seen = at_both(|| {
            let (root, (panel, items)) = (root(), panel(3));
            root.resources().add(Class1::TYPE, Some(boxed(theme(5.0))));
            if of_their_own {
                let own = theme(8.0);
                items.iter().for_each(|item| item.set_theme(own.clone()));
            }
            set_child(&root, &panel);
            remove_child(&root, &panel);
            let new = Class1::new();
            set_child(&panel, &new);
            set_child(&root, &panel);
            widths(&[items[0].clone(), items[2].clone(), new])
        });
        let theirs = if of_their_own { 8.0 } else { 5.0 };
        assert_eq!(seen, at_once(&[theirs, theirs, 5.0]), "of their own: {of_their_own}");
    }
}

/// The theme of a kind is looked up for no variant, so in the dictionaries for the variants it is that of the default one, whatever variant an element
/// or one above it asks for. This is why the walk may keep it for all elements below the last one with resources.
#[test]
fn the_theme_of_a_kind_is_the_same_for_every_variant() {
    let seen = at_both(|| {
        let (root, outer) = (root(), TestPanel::new());
        for (variant, value) in [(ThemeVariant::default(), 5.0), (ThemeVariant::light(), 6.0), (ThemeVariant::dark(), 7.0)] {
            let dictionary = ResourceDictionary::new();
            dictionary.add(Class1::TYPE, Some(boxed(theme(value))));
            root.resources().add_theme_dictionary(variant, &dictionary);
        }
        let items = [None, Some(ThemeVariant::light()), Some(ThemeVariant::dark())].map(|requested| {
            let (panel, items) = panel(1);
            if requested.is_some() {
                panel.set_value(ThemeVariant::requested_theme_variant_property(), requested);
            }
            set_child(&outer, &panel);
            items[0].clone()
        });
        set_child(&root, &outer);
        widths(&items)
    });
    assert_eq!(seen, at_once(&[5.0; 3]));
}

#[test]
fn a_theme_of_one_branch_is_for_the_elements_of_that_branch() {
    let seen = at_both(|| {
        let (root, outer) = (root(), TestPanel::new());
        let branches: Vec<_> = (0..5).map(|_| panel(2)).collect();
        branches[1].0.resources().add(Class1::TYPE, Some(boxed(theme(5.0))));
        // The kind has no theme below this one, and the one of the branch around it again after it.
        branches[2].0.resources().add(Class1::TYPE, None);
        set_child(&branches[1].0, &branches[2].0);
        let after = Class1::new();
        set_child(&branches[1].0, &after);
        // An element with a theme of its own among others without one.
        branches[4].1[1].set_theme(theme(8.0));
        for at in [0, 1, 3, 4] {
            set_child(&outer, &branches[at].0);
        }
        let last = Class1::new();
        set_child(&outer, &last);
        set_child(&root, &outer);
        let items: Vec<_> = branches.iter().flat_map(|(_, items)| items.clone()).chain([after, last]).collect();
        widths(&items)
    });
    assert_eq!(seen, at_once(&[0.0, 0.0, 5.0, 5.0, 0.0, 0.0, 0.0, 0.0, 0.0, 8.0, 5.0, 0.0]));
}

/// Resources of other code, which does something when it is asked for one.
struct Asked(Box<dyn Fn()>);

impl IResourceNode for Asked {
    fn has_resources(&self) -> bool {
        true
    }

    fn try_get_resource(&self, key: &ResourceKey, _theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        if *key == ResourceKey::from(Class1::TYPE) {
            (self.0)();
        }
        None
    }
}

impl IStyle for Asked {
    fn children(&self) -> Rc<Vec<Rc<dyn IStyle>>> {
        Rc::default()
    }
}

#[test]
fn an_element_that_gets_a_theme_while_the_theme_of_its_kind_is_looked_up() {
    let seen = at_both(|| {
        let (root, (panel, items)) = (root(), panel(3));
        let (is_first, first) = (Cell::new(true), items[0].clone());
        let gives = move || {
            if is_first.replace(false) {
                first.set_theme(theme(5.0));
            }
        };
        root.styles().add(Rc::new(Asked(Box::new(gives))) as Rc<dyn IStyle>);
        set_child(&root, &panel);
        widths(&items)
    });
    assert_eq!(seen, at_once(&[5.0, 0.0, 0.0]));
}

/// The walk knows who is above it until that changes: the elements it comes to later have the new rule at once.
#[test]
fn an_element_above_that_begins_to_have_styles_while_a_subtree_is_attached() {
    let seen = at_both(|| {
        let (root, outer, (inner, items)) = (root(), TestPanel::new(), panel(4));
        set_child(&outer, &inner);
        let host = outer.clone();
        let _told = items[1].attached_to_logical_tree(move |_| host.styles().add(width(of(), 5.0)));
        set_child(&root, &outer);
        let last = Class1::new();
        set_child(&inner, &last);
        assert_eq!(widths(&[last]), at_once(&[5.0]), "one that comes later has it");
        widths(&items)[4..].to_vec()
    });
    assert_eq!(seen, [5.0; 4]);
}

#[test]
fn a_rule_that_an_initialized_element_adds() {
    let seen = at_both(|| {
        let (root, (panel, items)) = (root(), panel(4));
        let host = root.clone();
        let _told = items[1].initialized(move || host.styles().add(width(of(), 5.0)));
        items[1].begin_init();
        set_child(&root, &panel);
        items[1].end_init();
        widths(&items)[4..].to_vec()
    });
    assert_eq!(seen, [5.0; 4]);
}

#[test]
fn the_styles_of_one_branch_are_for_the_elements_of_that_branch() {
    let seen = at_both(|| {
        let (root, outer) = (root(), TestPanel::new());
        let branches: Vec<_> = (0..3).map(|_| panel(2)).collect();
        let (below, deepest) = panel(2);
        branches[1].0.styles().add(width(of(), 5.0));
        below.styles().add(width(of(), 6.0));
        set_child(&branches[1].0, &below);
        let after = Class1::new();
        set_child(&branches[1].0, &after);
        // An element with styles of its own, for itself and what is below it.
        branches[2].1[0].styles().add(width(of(), 8.0));
        branches.iter().for_each(|(panel, _)| set_child(&outer, panel));
        let last = Class1::new();
        set_child(&outer, &last);
        set_child(&root, &outer);
        let items: Vec<_> = branches.iter().flat_map(|(_, items)| items.clone()).chain(deepest).chain([after, last]).collect();
        widths(&items)
    });
    assert_eq!(seen, at_once(&[0.0, 0.0, 5.0, 5.0, 8.0, 0.0, 6.0, 6.0, 5.0, 0.0]));
}

/// The styles of an element are for what is below it, most of the time: it has the rules of those like it then, and nothing is made of its list for it.
#[test]
fn an_element_whose_own_styles_are_for_others_is_styled_as_one_without_them() {
    let below = || width(Selectors::of_type::<Class3>(), 7.0);
    let seen = at_both(|| {
        let (root, (panel, items)) = (root(), panel(3));
        root.styles().add(width(of(), 5.0));
        items[1].styles().add(below());
        set_child(&root, &panel);
        let mut seen = widths(&items);
        // A style for the element itself comes to its list and goes.
        let own = width(of(), 9.0);
        items[1].styles().add(own.clone());
        items[1].apply_styling();
        seen.push(items[1].min_width());
        assert!(items[1].styles().remove(own));
        items[1].apply_styling();
        seen.push(items[1].min_width());
        seen
    });
    assert_eq!(seen, [at_once(&[5.0; 3]), vec![9.0, 5.0]].concat());

    let (root, (panel, items)) = (root(), panel(3));
    root.styles().add(width(of(), 5.0));
    items[1].styles().add(below());
    set_child(&root, &panel);
    assert_eq!(widths(&items), at_once(&[5.0; 3]));
    let number = |item: &Ref<Class1>| item.styles().known().number.get();
    assert_eq!(number(&items[1]), 0, "nobody asked the list");
    super::LOOKED_FOR.set(0);
    let more = below();
    items[1].styles().add(more.clone());
    assert!(items[1].styles().remove(more));
    items[1].apply_styling();
    assert_eq!((number(&items[1]), super::LOOKED_FOR.get(), items[1].min_width()), (0, 0, 5.0));
}

/// A host that begins to have styles, or has none any more, concerns those below it that know what is above them, and nobody else.
#[cfg(not(feature = "language-binding"))]
#[test]
fn the_scopes_stay_where_nobody_below_the_host_has_one() {
    // One that somebody asked for: it is none any more as soon as the scopes are thrown away.
    let scope = || super::scope_of(&[]).expect("a scope");
    let (root, outer, (inner, items)) = (root(), TestPanel::new(), panel(3));
    let beside = TestPanel::new();
    set_child(&outer, &inner);
    outer.add_child(&beside);
    set_child(&root, &outer);
    let before = scope();
    let rule = width(of(), 5.0);
    beside.styles().add(rule.clone());
    assert!(beside.styles().remove(rule.clone()));
    assert!(super::is_scope(before), "nobody is below it");
    // What comes there later has the styles that came meanwhile.
    beside.styles().add(rule.clone());
    let late = Class1::new();
    beside.add_child(&late);
    late.apply_styling();
    assert_eq!(late.min_width(), 5.0);
    assert!(beside.styles().remove(rule.clone()));
    late.apply_styling();
    assert_eq!(late.min_width(), 0.0);
    for host in [&inner, &outer] {
        // The elements below it know what is above them once they looked at their rules anew: nobody has asked since the last change.
        items.iter().for_each(|item| item.invalidate_styles(false));
        assert_eq!(widths(&items)[3..], [0.0; 3]);
        let before = scope();
        host.styles().add(rule.clone());
        assert_eq!(widths(&items)[3..], [5.0; 3]);
        assert!(!super::is_scope(before));
        let before = scope();
        assert!(host.styles().remove(rule.clone()));
        assert_eq!(widths(&items)[3..], [0.0; 3]);
        assert!(!super::is_scope(before));
    }
}

#[test]
fn elements_of_one_kind_that_differ_in_what_a_rule_asks_for() {
    type Sets = fn(&Ref<Class1>);
    let named: Sets = |item| item.set_name(Some("one".into()));
    let with_class: Sets = |item| item.classes().add("one");
    let in_a_state: Sets = |item| {
        item.pseudo_classes().set(":one", true);
    };
    let with_a_value: Sets = |item| item.set_foo("one");
    let with_a_theme: Sets = |item| item.set_theme(theme(5.0));
    let with_styles: Sets = |item| item.styles().add(width(of(), 5.0));
    let rules: [(&str, fn() -> Option<Selector>, Sets); 6] = [
        ("name", || Some(of().name("one")), named),
        ("class", || Some(of().class("one")), with_class),
        ("pseudo class", || Some(of().class(":one")), in_a_state),
        ("value", || Some(of().property_equals(Class1::foo_property(), "one".to_string())), with_a_value),
        ("theme", || None, with_a_theme),
        ("styles", || None, with_styles),
    ];
    for (name, rule, sets) in rules {
        for first in [0, 1] {
            let seen = at_both(|| {
                let (root, (panel, items)) = (root(), panel(6));
                if let Some(rule) = rule() {
                    root.styles().add(width(rule, 5.0));
                }
                items.iter().skip(first).step_by(2).for_each(sets);
                set_child(&root, &panel);
                widths(&items)
            });
            let expected: Vec<f64> = (0..6).map(|at| if at % 2 == first { 5.0 } else { 0.0 }).collect();
            assert_eq!(seen, at_once(&expected), "{name}, from {first} on");
        }
    }
}

#[test]
fn elements_of_one_kind_below_parents_that_differ() {
    let seen = at_both(|| {
        let (root, outer) = (root(), TestPanel::new());
        root.styles().add(width(Selectors::of_type::<TestPanel>().name("one").child().of_type::<Class1>(), 5.0));
        let branches: Vec<_> = (0..4).map(|_| panel(2)).collect();
        for (at, (panel, _)) in branches.iter().enumerate() {
            if at % 2 == 1 {
                panel.set_name(Some("one".into()));
            }
            set_child(&outer, panel);
        }
        set_child(&root, &outer);
        widths(&branches.iter().flat_map(|(_, items)| items.clone()).collect::<Vec<_>>())
    });
    assert_eq!(seen, at_once(&[0.0, 0.0, 5.0, 5.0, 0.0, 0.0, 5.0, 5.0]));
}

#[test]
fn a_subtree_that_moves_to_another_root_has_the_rules_there() {
    let seen = at_both(|| {
        let (first, second, (panel, items)) = (root(), root(), panel(3));
        second.styles().add(width(of(), 5.0));
        let mut seen = Vec::new();
        for root in [&first, &second, &first, &second] {
            set_child(root, &panel);
            seen.extend(widths(&items));
            remove_child(root, &panel);
        }
        seen
    });
    assert_eq!(seen, [[0.0; 6], [5.0; 6], [0.0; 6], [5.0; 6]].concat());
}

#[test]
fn a_subtree_that_moves_away_from_a_theme_has_it_no_more() {
    let seen = at_both(|| {
        let (first, second, (panel, items)) = (root(), root(), panel(3));
        first.resources().add(Class1::TYPE, Some(boxed(theme(5.0))));
        let mut seen = Vec::new();
        for root in [&second, &first, &second, &first] {
            set_child(root, &panel);
            seen.extend(widths(&items));
            remove_child(root, &panel);
        }
        seen
    });
    assert_eq!(seen, [[0.0; 6], [5.0; 6], [0.0; 6], [5.0; 6]].concat());
}

#[test]
fn an_element_that_moves_while_its_subtree_is_attached_has_the_rules_of_its_new_place() {
    for other_root in [false, true] {
        let seen = at_both(|| {
            let (first_root, second_root, (first, items), second) = (root(), root(), panel(4), TestPanel::new());
            second.styles().add(width(of(), 5.0));
            set_child(if other_root { &second_root } else { &first_root }, &second);
            let (from, to, moved) = (first.clone(), second.clone(), items[2].clone());
            let _told = items[0].attached_to_logical_tree(move |_| {
                remove_child(&from, &moved);
                set_child(&to, &moved);
            });
            set_child(&first_root, &first);
            widths(&items)
        });
        assert_eq!(seen, at_once(&[0.0, 0.0, 5.0, 0.0]), "to another root: {other_root}");
    }
}

/// An element can have its styles from another element than its logical parent: the content of a control is a logical child of the control, and has the
/// presenter above it.
#[test]
fn an_element_below_another_styling_parent_has_the_rules_there() {
    let seen = at_both(|| {
        let (root, outer, presenter, (parent, items)) = (root(), TestPanel::new(), TestPanel::new(), panel(2));
        presenter.styles().add(width(of(), 5.0));
        set_child(&outer, &presenter);
        set_child(&outer, &parent);
        set_child(&root, &outer);
        // The last element like it, at the same logical parent, had no rule.
        let content = Class1::new();
        content.set_inheritance_parent(presenter.clone().upcast::<FerroObject>());
        join(&parent, &content);
        widths(&[items[0].clone(), items[1].clone(), content])
    });
    assert_eq!(seen, at_once(&[0.0, 0.0, 5.0]));
}

/// The styling parent of an element in a tree changes and its logical parent stays: what comes below it from then on has the rules of the new place, in
/// both directions.
#[test]
fn an_element_whose_styling_parent_alone_changes_has_what_comes_below_it_at_the_new_place() {
    let seen = at_both(|| {
        let (root, outer, presenter, parent) = (root(), TestPanel::new(), TestPanel::new(), TestPanel::new());
        presenter.styles().add(width(of(), 5.0));
        set_child(&outer, &presenter);
        set_child(&outer, &parent);
        set_child(&root, &outer);
        let content = TestPanel::new();
        join(&parent, &content);
        let places = [&parent, &presenter, &parent, &presenter];
        let mut seen = Vec::new();
        for place in places {
            content.set_inheritance_parent(place.clone().upcast::<FerroObject>());
            // Two: the second one is like the last element that was asked about.
            let items = [Class1::new(), Class1::new()];
            items.iter().for_each(|item| join(&content, item));
            seen.extend(items.iter().map(|item| item.min_width()));
        }
        seen
    });
    assert_eq!(seen, [0.0, 0.0, 5.0, 5.0, 0.0, 0.0, 5.0, 5.0]);
}

/// The styling parent of an element in a tree changes, and its logical parent stays: all that is below it has the rules of the new place the next time it
/// is styled, in both directions, also right after an element of its kind that has none.
#[test]
fn what_is_below_an_element_with_a_new_styling_parent_is_styled_there_the_next_time() {
    let seen = at_both(|| {
        let (root, outer, presenter, (parent, beside)) = (root(), TestPanel::new(), TestPanel::new(), panel(1));
        presenter.styles().add(width(of(), 5.0));
        set_child(&outer, &presenter);
        let (content, below) = panel(1);
        let (inner, deep) = panel(1);
        join(&content, &inner);
        join(&parent, &content);
        set_child(&outer, &parent);
        set_child(&root, &outer);
        let items = [beside[0].clone(), below[0].clone(), deep[0].clone()];
        let mut seen = Vec::new();
        for place in [&presenter, &parent, &presenter] {
            content.set_inheritance_parent(place.clone().upcast::<FerroObject>());
            // Every element is styled again, the one beside it first.
            add_rules_for_others(&root);
            seen.extend_from_slice(&widths(&items)[items.len()..]);
        }
        seen
    });
    assert_eq!(seen, [0.0, 5.0, 5.0, 0.0, 0.0, 0.0, 0.0, 5.0, 5.0]);
}

/// A handler takes the element above out of the tree in the middle: the elements the walk comes to later have nothing of the place they left.
#[test]
fn a_subtree_that_is_detached_while_it_is_attached_has_no_rules_of_the_place_it_left() {
    let seen = at_both(|| {
        let (root, outer, (inner, items)) = (root(), TestPanel::new(), panel(4));
        outer.styles().add(width(of(), 5.0));
        set_child(&root, &outer);
        let (from, moved) = (outer.clone(), inner.clone());
        let _told = items[1].attached_to_logical_tree(move |_| leave(&from, &moved));
        join(&outer, &inner);
        items.iter().map(|item| item.min_width()).collect()
    });
    // Elements in no tree have no rule of one.
    assert_eq!(seen, [0.0; 4]);
}

/// A handler gives the element above a theme for the kind, then moves the element whose children are attached: each has the theme of the place it is at.
#[test]
fn an_element_that_moves_while_its_children_are_attached_leaves_no_theme_to_its_siblings() {
    let seen = at_both(|| {
        let (root, outer, other) = (root(), TestPanel::new(), TestPanel::new());
        other.resources().add(Class1::TYPE, Some(boxed(theme(5.0))));
        set_child(&root, &other);
        let (inner, below) = panel(3);
        let after = Class1::new();
        join(&outer, &inner);
        join(&outer, &after);
        let (from, to, moved) = (outer.clone(), other.clone(), inner.clone());
        let _told = below[0].attached_to_logical_tree(move |_| {
            leave(&from, &moved);
            join(&to, &moved);
        });
        join(&root, &outer);
        widths(&[below[0].clone(), below[1].clone(), below[2].clone(), after])[4..].to_vec()
    });
    assert_eq!(seen, [5.0, 5.0, 5.0, 0.0]);
}

/// What is below an element with another styling parent has the themes there, and what comes after it those of the logical parent.
#[test]
fn a_theme_above_another_styling_parent_is_for_what_is_below_it_alone() {
    let seen = at_both(|| {
        let (root, outer, presenter, (parent, items)) = (root(), TestPanel::new(), TestPanel::new(), panel(1));
        presenter.resources().add(Class1::TYPE, Some(boxed(theme(5.0))));
        set_child(&outer, &presenter);
        let (content, below) = panel(2);
        content.set_inheritance_parent(presenter.clone().upcast::<FerroObject>());
        join(&parent, &content);
        let after = Class1::new();
        join(&parent, &after);
        join(&outer, &parent);
        set_child(&root, &outer);
        widths(&[items[0].clone(), below[0].clone(), below[1].clone(), after])
    });
    assert_eq!(seen, at_once(&[0.0, 5.0, 5.0, 0.0]));
}

/// An element is taken for one without a rule because the last one with the same facts had an empty list. So whatever a rule can ask for is in the facts,
/// or the rule is in the list of every element with these facts.
#[test]
fn elements_a_rule_tells_apart_have_other_facts_or_a_list_that_is_not_empty() {
    crate::property_store::undisturbed(0, || {
        type Sets = fn(&Ref<TestPanel>, &Ref<Class1>);
        let none: Sets = |_, _| ();
        let name: Sets = |_, item| item.set_name(Some("one".into()));
        let class: Sets = |_, item| item.classes().add("one");
        let pseudo_class: Sets = |_, item| {
            item.pseudo_classes().set(":one", true);
        };
        let value: Sets = |_, item| item.set_foo("one");
        let class_above: Sets = |panel, _| panel.classes().add("one");
        let name_above: Sets = |panel, _| panel.set_name(Some("one".into()));
        let in_panel = |panel: Selector| panel.descendant().of_type::<Class1>();
        let above = Selectors::of_type::<TestPanel>;
        let rules: [(&str, Selector, Sets, bool); 9] = [
            ("name", of().name("one"), name, true),
            ("class", of().class("one"), class, false),
            ("pseudo class", of().class(":one"), pseudo_class, false),
            ("no class", of().not(Selectors::class(None, "one")), class, false),
            ("value", of().property_equals(Class1::foo_property(), "one".to_string()), value, false),
            ("place", of().nth_child(2, 1), none, false),
            ("class above", in_panel(above().class("one")), class_above, false),
            ("pseudo class above", in_panel(above().class(":one")), none, false),
            ("name above", in_panel(above().name("one")), name_above, false),
        ];
        for (asked, rule, sets, is_fact) in rules {
            use_new_engine(true);
            let root = TestRoot::new();
            root.styles().add(width(rule, 5.0));
            let ((plain_panel, plain), (other_panel, other)) = (panel(1), panel(1));
            sets(&other_panel, &other[0]);
            set_child(&root, &other_panel);
            set_child(&root, &plain_panel);
            let (plain, other) = (super::facts(&plain[0]), super::facts(&other[0]));
            assert_eq!(plain != other, is_fact, "{asked}: whether the facts differ");
            let asks = super::Asks::of_lists(plain, 0, 0, &[super::list_number(&root.styles())]).expect("one host");
            let list = super::last_found(&asks);
            assert!(is_fact || list.is_some_and(|list| !list.items.is_empty()), "{asked}: the list of all elements with these facts has the rule");
        }
    });
}

/// The lists of the hosts are looked up for the first element of a kind, not for each.
#[cfg(not(feature = "language-binding"))]
#[test]
fn the_lists_are_looked_up_once_for_elements_of_one_kind() {
    crate::property_store::undisturbed(0, || {
        use_new_engine(true);
        let looks = |count: usize| {
            let (root, (panel, _items)) = (root(), panel(count));
            super::LOOKS.set(0);
            set_child(&root, &panel);
            super::LOOKS.get()
        };
        let few = looks(3);
        assert_ne!(few, 0);
        assert_eq!(looks(300), few);
    });
}

/// The same for each kind of a deep subtree, whatever is between two elements of a kind.
#[cfg(not(feature = "language-binding"))]
#[test]
fn the_lists_are_looked_up_once_for_each_kind_of_a_deep_subtree() {
    crate::property_store::undisturbed(0, || {
        use_new_engine(true);
        let looks = |count: usize| {
            let (root, outer) = (root(), TestPanel::new());
            for _ in 0..count {
                let (tile, inner) = (TestPanel::new(), TestPanel::new());
                inner.set_name(Some("inner".into()));
                let named = Class1::new();
                named.set_name(Some("named".into()));
                set_child(&tile, &Class1::new());
                set_child(&tile, &inner);
                set_child(&inner, &Class3::new());
                set_child(&inner, &named);
                set_child(&inner, &Class1::new());
                set_child(&outer, &tile);
            }
            // Each time from the same: nothing is there that the other one asked.
            super::forget_last();
            super::LOOKS.set(0);
            set_child(&root, &outer);
            super::LOOKS.get()
        };
        let few = looks(2);
        assert_ne!(few, 0);
        assert_eq!(looks(200), few);
    });
}

/// Two kinds of elements in turn, both with a rule, whose questions have the same place: neither has the lists looked up again for the other. Which types
/// share a place follows from their addresses, so these are names, and the test looks for two that do.
#[cfg(not(feature = "language-binding"))]
#[test]
fn kinds_that_share_a_place_are_looked_up_once_each() {
    crate::property_store::undisturbed(0, || {
        use super::Question;
        use_new_engine(true);
        let root = TestRoot::new();
        // More than there are places.
        let names: Vec<String> = (0..=super::PLACES).map(|index| format!("kind-{index}")).collect();
        names.iter().for_each(|name| root.styles().add(width(of().name(name), 5.0)));
        let named = |name: &str| {
            let item = Class1::new();
            item.set_name(Some(name.into()));
            item
        };
        // The names have numbers once the rules were asked for.
        set_child(&root, &named(&names[0]));
        let scope = super::scope_of(&[super::list_number(&root.styles())]).expect("the number of the styles above");
        let like = |name: &str| super::Like { facts: super::facts(&named(name)), theme: 0, parent_theme: 0, scope };
        let mut first = vec![None; super::PLACES];
        let (one, other) = names.iter().find_map(|name| first[like(name).place()].replace(name).map(|known| (known, name))).expect("two of one place");
        let looks = |count: usize| {
            let (panel, items): (_, Vec<_>) = (TestPanel::new(), (0..count).flat_map(|_| [named(one), named(other)]).collect());
            items.iter().for_each(|item| set_child(&panel, item));
            super::forget_last();
            super::LOOKS.set(0);
            set_child(&root, &panel);
            let looks = super::LOOKS.get();
            assert!(items.iter().all(|item| item.min_width() == 5.0));
            // The place of the question that is there for an element like this one.
            let kept = |item: &Ref<Class1>| {
                let facts = super::facts(item);
                super::LAST.with(|last| last.borrow().likes.all.iter().flatten().find(|(like, _)| like.facts == facts).map(|(like, _)| like.place()))
            };
            let (one, other) = (kept(&items[0]), kept(&items[1]));
            assert!(one.is_some() && one == other, "both were asked for with one place, and are beside each other: {one:?}, {other:?}");
            looks
        };
        let few = looks(3);
        assert_ne!(few, 0);
        assert_eq!(looks(100), few);
    });
}

/// Answers whose questions have one place are kept beside each other, the last place before the first.
#[test]
fn questions_of_one_place_do_not_take_it_from_each_other() {
    use super::{Question, Table, NEAR, PLACES};
    #[derive(Clone, Copy, PartialEq, Debug)]
    struct Asked(usize);
    impl Question for Asked {
        fn place(&self) -> usize {
            PLACES - 1
        }
    }
    let mut table = Table::<Asked, usize>::default();
    assert_eq!(table.get(&Asked(0)), None);
    (0..NEAR).for_each(|one| assert_eq!(table.put(Asked(one), one), ((PLACES - 1 + one) % PLACES, None)));
    (0..NEAR).for_each(|one| assert_eq!(table.get(&Asked(one)), Some(&one)));
    // The same question has one answer.
    assert_eq!(table.put(Asked(2), 7), (1, Some((Asked(2), 2))));
    assert_eq!(table.get(&Asked(2)), Some(&7));
    // One that finds all places taken takes that of one other.
    assert!(table.put(Asked(NEAR), NEAR).1.is_some());
    assert_eq!((0..NEAR).filter(|one| table.get(&Asked(*one)).is_some()).count(), NEAR - 1);
    assert_eq!(table.get(&Asked(NEAR)), Some(&NEAR));
}

/// An element is found to be like the last one, and then changes itself where it is told: what is below it has what is there after that.
#[test]
fn an_element_like_the_last_one_that_changes_when_it_is_told() {
    type Change = fn(&Ref<TestPanel>, &Ref<TestPanel>, &Ref<TestPanel>);
    let changes: [(&str, Change, f64); 5] = [
        ("a rule", |panel, _, _| panel.styles().add(width(of(), 5.0)), 5.0),
        ("a theme", |panel, _, _| panel.resources().add(Class1::TYPE, Some(boxed(theme(6.0)))), 6.0),
        ("empty styles", |panel, _, _| assert_eq!(panel.styles().count(), 0), 0.0),
        ("empty resources", |panel, _, _| assert!(!panel.resources().has_resources()), 0.0),
        (
            "another place",
            |panel, from, to| {
                leave(from, panel);
                join(to, panel);
            },
            7.0,
        ),
    ];
    for (name, change, value) in changes {
        let seen = at_both(|| {
            let (root, outer, other) = (root(), TestPanel::new(), TestPanel::new());
            other.styles().add(width(of(), 7.0));
            set_child(&root, &other);
            let branches: Vec<_> = (0..4).map(|_| panel(2)).collect();
            branches.iter().for_each(|(panel, _)| join(&outer, panel));
            let (is_first, panel, from) = (Cell::new(true), branches[1].0.clone(), outer.clone());
            // It is told again where it comes to another place.
            let _told = branches[1].0.attached_to_logical_tree(move |_| {
                if is_first.replace(false) {
                    change(&panel, &from, &other);
                }
            });
            join(&root, &outer);
            widths(&branches.iter().flat_map(|(_, items)| items.clone()).collect::<Vec<_>>())
        });
        assert_eq!(seen, at_once(&[0.0, 0.0, value, value, 0.0, 0.0, 0.0, 0.0]), "{name}");
    }
}

/// More kinds than the walk knows at a time, twice, with a rule for some of them.
#[test]
fn more_kinds_than_are_known_at_a_time() {
    let seen = at_both(|| {
        let (root, (panel, items)) = (root(), panel(120));
        for (at, item) in items.iter().enumerate() {
            item.set_name(Some(format!("n{}", at % 60)));
        }
        for name in ["n7", "n33", "n59"] {
            root.styles().add(width(of().name(name), 5.0));
        }
        set_child(&root, &panel);
        widths(&items)
    });
    let expected: Vec<f64> = (0..120).map(|at| if [7, 33, 59].contains(&(at % 60)) { 5.0 } else { 0.0 }).collect();
    assert_eq!(seen, at_once(&expected));
}

/// A class with a theme by default.
#[repr(C)]
struct Themed {
    base: Class1,
}

ferro_class!(Themed: Class1);
ferro_impl_classes!(Themed: FerroObjectImpl, StyledElementImpl, VisualImpl, LayoutableImpl);

/// An element without a value for its theme has the one of its class, also where the one before it was given none.
#[test]
fn an_element_with_the_theme_of_its_class_after_one_that_was_given_none() {
    let theme = ControlTheme::for_type::<Themed>();
    theme.add_setter(Setter::new(Layoutable::min_width_property(), 5.0));
    StyledElement::theme_property().override_default_value::<Themed>(Some(theme));
    let seen = at_both(|| {
        let (root, panel) = (root(), TestPanel::new());
        let items: Vec<_> = (0..4).map(|_| instantiate(Themed { base: Class1::construct() })).collect();
        items.iter().step_by(2).for_each(|item| item.set_value(StyledElement::theme_property(), None));
        items.iter().for_each(|item| set_child(&panel, item));
        set_child(&root, &panel);
        items.iter().map(|item| item.min_width()).collect()
    });
    assert_eq!(seen, [0.0, 5.0, 0.0, 5.0]);
}

/// Trees, rules and changes chosen by chance, many of them made while a subtree is attached.
struct History {
    roots: [Ref<TestRoot>; 2],
    panels: Vec<Ref<TestPanel>>,
    items: Vec<Ref<Visual>>,
    chance: Cell<u64>,
    /// How many changes a handler may still make.
    left: Cell<u32>,
    told: RefCell<Vec<Subscription>>,
    log: RefCell<Vec<String>>,
}

/// Makes `child` a logical child alone: a handler may move it again before the outer call is over.
fn join<T: ObjectType + Upcast<StyledElement>>(parent: &StyledElement, child: &Ref<T>) {
    parent.logical_children().add(child.clone().upcast());
}

fn leave<T: ObjectType + Upcast<StyledElement>>(parent: &StyledElement, child: &Ref<T>) {
    parent.logical_children().remove(&child.clone().upcast());
}

impl History {
    fn below(&self, count: usize) -> usize {
        let next = self.chance.get().wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        self.chance.set(next);
        (next >> 40) as usize % count
    }

    fn new(seed: u64) -> Rc<Self> {
        let panels = (0..5).map(|_| TestPanel::new()).collect();
        let items = (0..14).map(|at| if at % 3 == 2 { Class3::new().upcast() } else { Class1::new().upcast() }).collect();
        let this = Rc::new(Self {
            roots: [TestRoot::new(), TestRoot::new()],
            panels,
            items,
            chance: Cell::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            left: Cell::new(12),
            told: RefCell::default(),
            log: RefCell::default(),
        });
        for host in this.roots.iter().map(|root| root.clone().upcast::<Visual>()).chain(this.panels.iter().map(|panel| panel.clone().upcast())) {
            if this.below(2) == 0 {
                add_rules_for_others(&host);
            }
        }
        for _ in 0..this.below(6) {
            this.host().styles().add(this.rule());
        }
        for (at, panel) in this.panels.iter().enumerate().skip(1) {
            join(&this.panels[this.below(at)], panel);
        }
        for item in &this.items {
            join(&this.panels[this.below(this.panels.len())], item);
        }
        for element in this.elements() {
            if this.below(4) == 0 {
                element.set_name(Some("n".into()));
            }
            if this.below(4) == 0 {
                element.classes().add(this.class());
            }
            if this.below(3) == 0 {
                let weak = Rc::downgrade(&this);
                let subscription = element.attached_to_logical_tree(move |_| {
                    let Some(this) = weak.upgrade().filter(|this| this.left.get() > 0) else { return };
                    this.left.set(this.left.get() - 1);
                    this.change();
                });
                this.told.borrow_mut().push(subscription);
            }
        }
        this
    }

    fn elements(&self) -> Vec<Ref<Visual>> {
        self.panels.iter().map(|panel| panel.clone().upcast()).chain(self.items.iter().cloned()).collect()
    }

    fn class(&self) -> &'static str {
        ["a", "b"][self.below(2)]
    }

    fn host(&self) -> Ref<Visual> {
        match self.below(8) {
            at @ (0 | 1) => self.roots[at].clone().upcast(),
            2 => self.items[self.below(self.items.len())].clone(),
            at => self.panels[at - 3].clone().upcast(),
        }
    }

    fn kind(&self, before: Option<Selector>) -> Selector {
        let of = match self.below(5) {
            0 | 1 => Selectors::of_type_info(before, Class1::TYPE),
            2 => Selectors::of_type_info(before, Class3::TYPE),
            3 => Selectors::of_type_info(before, TestPanel::TYPE),
            _ => Selectors::is_type_info(before, Layoutable::TYPE),
        };
        match self.below(6) {
            0 | 1 => of.class(self.class()),
            2 => of.class(":on"),
            3 => of.name("n"),
            _ => of,
        }
    }

    fn rule(&self) -> Ref<Style> {
        let before = match self.below(4) {
            0 => Some(Selectors::descendant(Some(self.kind(None)))),
            1 => Some(Selectors::child(Some(self.kind(None)))),
            _ => None,
        };
        let mut selector = self.kind(before);
        if self.below(6) == 0 {
            selector = selector.nth_child(2, 1);
        }
        let style = width(selector, 1.0 + self.below(50) as f64);
        if self.below(3) == 0 {
            style.add_setter(Setter::new(Visual::opacity_property(), self.below(10) as f64 / 10.0));
        }
        style
    }

    fn change(&self) {
        let element = |elements: Vec<Ref<Visual>>| elements[self.below(elements.len())].clone();
        match self.below(11) {
            0..=2 => {
                let host = self.host();
                host.styles().add(self.rule());
            }
            3 => {
                let host = self.host();
                if host.styles().count() > 0 {
                    host.styles().remove_at(self.below(host.styles().count()));
                }
            }
            4 => element(self.elements()).classes().add(self.class()),
            5 => {
                element(self.elements()).classes().remove(self.class());
            }
            6 => {
                element(self.elements()).pseudo_classes().set(":on", self.below(2) == 0);
            }
            7 => {
                let host = self.host();
                let key = ResourceKey::from(Class1::TYPE);
                if !host.resources().remove(&key) {
                    host.resources().add(key, Some(boxed(theme(100.0 + self.below(50) as f64))));
                }
            }
            8 => {
                let theme = (self.below(2) == 0).then(|| theme(200.0 + self.below(50) as f64));
                element(self.items.clone()).set_value(StyledElement::theme_property(), theme);
            }
            _ => {
                let item = element(self.items.clone());
                if let Some(from) = item.parent().and_then(|parent| parent.downcast::<TestPanel>().ok()) {
                    leave(&from, &item);
                }
                if item.parent().is_none() {
                    join(&self.panels[self.below(self.panels.len())], &item);
                }
            }
        }
    }

    fn look(&self, at: &str) {
        let values = |element: &Ref<Visual>| format!("{}/{}", element.get_value(Layoutable::min_width_property()), element.opacity());
        let seen = self.elements().iter().map(values).collect::<Vec<_>>().join(" ");
        self.log.borrow_mut().push(format!("{at}: {seen}"));
    }

    fn run(seed: u64) -> Vec<String> {
        let this = Self::new(seed);
        for step in 0..8 {
            let root = &this.roots[this.below(2)];
            this.left.set(12);
            join(root, &this.panels[0]);
            this.look(&format!("step {step}, attached"));
            this.elements().iter().for_each(|element| assert!(element.apply_styling()));
            this.look(&format!("step {step}, applied"));
            for _ in 0..this.below(3) {
                this.change();
            }
            this.elements().iter().for_each(|element| assert!(element.apply_styling()));
            this.look(&format!("step {step}, changed"));
            leave(root, &this.panels[0]);
        }
        this.told.borrow_mut().clear();
        this.log.take()
    }
}

#[test]
fn a_subtree_has_the_same_values_at_both_engines() {
    for seed in 1..=400 {
        use_new_engine(false);
        let judge = History::run(seed);
        use_new_engine(true);
        let ours = History::run(seed);
        if let Some(at) = (0..judge.len()).find(|at| ours[*at] != judge[*at]) {
            panic!("seed {seed} differs\nthe judge {}\nshared    {}", judge[at], ours[at]);
        }
    }
}
