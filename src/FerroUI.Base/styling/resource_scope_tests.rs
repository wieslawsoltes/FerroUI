//! The resources that setters look up, as values of a set where elements find the same (`engine::scope`).

use super::test_support::*;
use super::testing::use_new_engine;
use super::*;
use crate::controls::{IDeferredContent, ResourceDictionary, ResourceValue};
use crate::data::{BindingBase, BindingExpressionBase, ResourceFound};
use crate::metadata::IServiceProvider;
use crate::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// [`ResourceBinding`], and how often it was asked.
struct Counted(ResourceBinding, Rc<Cell<usize>>);

impl BindingBase for Counted {
    fn create_instance(&self, target: &FerroObject, property: Option<&'static FerroProperty>, anchor: Option<&Ref<FerroObject>>) -> Rc<dyn BindingExpressionBase> {
        self.0.create_instance(target, property, anchor)
    }

    fn is_resource_reference(&self) -> bool {
        true
    }

    fn resolve_resource(&self, target: &StyledElement, property: &'static FerroProperty, found: &mut ResourceFound) -> Option<Option<BoxedValue>> {
        self.1.set(self.1.get() + 1);
        self.0.resolve_resource(target, property, found)
    }
}

fn text(value: &str) -> ResourceValue {
    Some(Rc::new(value.to_string()))
}

/// A root with `count` elements below it whose `Foo` is the resource `foo`, `on` with the class `on`, and how often one was
/// looked up.
fn elements(count: usize) -> (Ref<TestRoot>, Vec<Ref<Class1>>, Rc<Cell<usize>>) {
    use_new_engine(true);
    let asked = Rc::new(Cell::new(0));
    let of = |key| Setter::new_binding_base(Class1::foo_property(), Rc::new(Counted(ResourceBinding(key), asked.clone())));
    let root = TestRoot::new();
    root.styles().add(Style::with_setters(Selectors::of_type::<Class1>(), [of("foo")]));
    root.styles().add(Style::with_setters(Selectors::of_type::<Class1>().class("on"), [of("on")]));
    root.resources().set("foo", text("foo"));
    root.resources().set("on", text("on"));
    let all = (0..count).map(|_| Class1::new()).collect::<Vec<_>>();
    all.iter().for_each(|element| root.logical_children().add(element.clone().upcast()));
    asked.set(0);
    (root, all, asked)
}

fn foos(all: &[Ref<Class1>]) -> Vec<String> {
    all.iter().map(|element| element.foo()).collect()
}

#[test]
fn elements_that_find_the_same_look_it_up_once() {
    let (root, mut all, asked) = elements(3);
    let more: Vec<_> = (0..9).map(|_| Class1::new()).collect();
    more.iter().for_each(|element| root.logical_children().add(element.clone().upcast()));
    all.extend(more);
    assert_eq!(0, asked.get());
    assert!(foos(&all).iter().all(|foo| foo == "foo"));
    all.iter().for_each(|element| element.classes().add("on"));
    assert!(foos(&all).iter().all(|foo| foo == "on"));
    // The first looks up what the class gives; the next one asks whether it finds what the others were given.
    assert!(asked.get() <= 3, "{} lookups", asked.get());
}

#[test]
fn a_change_of_a_resource_is_told_to_each_element_once() {
    let (root, all, _) = elements(3);
    let told = Rc::new(RefCell::new(Vec::new()));
    for (at, element) in all.iter().enumerate() {
        let told = told.clone();
        element
            .property_changed(move |change| {
                if change.property().id() == Class1::foo_property().as_property().id() {
                    told.borrow_mut().push((at, change.get_old_value::<String>(), change.get_new_value::<String>()));
                }
            })
            .detach();
    }
    root.resources().set("foo", text("other"));
    let expected: Vec<_> = (0..3).map(|at| (at, Some("foo".to_string()), "other".to_string())).collect();
    assert_eq!(expected, told.take());
    // One that gives nothing now, and one with the same value.
    root.resources().set("on", text("on again"));
    root.resources().set("foo", text("other"));
    assert!(told.take().is_empty());
    all[1].classes().add("on");
    assert_eq!(vec![(1, Some("other".to_string()), "on again".to_string())], told.take());
    // Without the resource the property has its default value, which the style gives.
    root.resources().remove(&"foo".into());
    assert_eq!("foodefault", all[0].foo());
    assert_eq!(data::BindingPriority::Style, all[0].values().get_priority(Class1::foo_property()));
}

#[test]
fn a_nearer_host_gives_its_elements_other_values() {
    let (root, all, _) = elements(3);
    let host = TestPanel::new();
    host.resources().set("foo", text("near"));
    let below: Vec<_> = (0..3).map(|_| Class1::new()).collect();
    below.iter().for_each(|element| host.add_child(element));
    root.logical_children().add(host.clone().upcast());
    assert_eq!(["near"; 3].map(String::from).to_vec(), foos(&below));
    assert_eq!(["foo"; 3].map(String::from).to_vec(), foos(&all));
    // An element that begins to have one itself.
    below[1].resources().set("foo", text("own"));
    assert_eq!(["near", "own", "near"].map(String::from).to_vec(), foos(&below));
    // The class gives all of them what only the root has.
    all.iter().chain(&below).for_each(|element| element.classes().add("on"));
    assert!(foos(&all).iter().chain(&foos(&below)).all(|foo| foo == "on"));
    host.resources().set("on", text("near on"));
    assert_eq!(["near on"; 3].map(String::from).to_vec(), foos(&below));
    assert_eq!(["on"; 3].map(String::from).to_vec(), foos(&all));
    host.resources().clear();
    below.iter().for_each(|element| assert!(element.classes().remove("on")));
    assert_eq!(["foo", "own", "foo"].map(String::from).to_vec(), foos(&below));
}

#[test]
fn theme_variants_give_each_their_values() {
    let (root, all, asked) = elements(4);
    root.resources().remove(&"foo".into());
    for (variant, value) in [(ThemeVariant::light(), "light"), (ThemeVariant::dark(), "dark")] {
        let of = ResourceDictionary::new();
        of.set("foo", text(value));
        root.resources().add_theme_dictionary(variant, &of);
    }
    let change = |variant| root.set_value(ThemeVariant::actual_theme_variant_property(), Some(variant));
    change(ThemeVariant::light());
    assert_eq!(["light"; 4].map(String::from).to_vec(), foos(&all));
    change(ThemeVariant::dark());
    assert_eq!(["dark"; 4].map(String::from).to_vec(), foos(&all));
    asked.set(0);
    change(ThemeVariant::light());
    assert_eq!(["light"; 4].map(String::from).to_vec(), foos(&all));
    change(ThemeVariant::dark());
    all[2].set_value(ThemeVariant::actual_theme_variant_property(), Some(ThemeVariant::light()));
    assert_eq!(["dark", "dark", "light", "dark"].map(String::from).to_vec(), foos(&all));
    // Both variants were seen before: nothing is looked up again.
    assert_eq!(0, asked.get());
}

/// A resource that each question has made anew.
struct NewChild;

impl IDeferredContent for NewChild {
    fn build(&self, _: Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue> {
        Some(Rc::new(Some(Class1::new())))
    }
}

#[test]
fn a_resource_that_is_not_shared_is_not_shared() {
    use_new_engine(true);
    let root = TestRoot::new();
    let child = Setter::new_binding_base(Class1::child_property(), Rc::new(ResourceBinding("child")));
    root.styles().add(Style::with_setters(Selectors::of_type::<Class1>(), [child]));
    root.resources().add_not_shared_deferred("child", Rc::new(NewChild));
    let all: Vec<_> = (0..4).map(|_| Class1::new()).collect();
    all.iter().for_each(|element| root.logical_children().add(element.clone().upcast()));
    let children: Vec<_> = all.iter().map(|element| element.get_value(Class1::child_property()).expect("a child")).collect();
    for (at, child) in children.iter().enumerate() {
        assert!(children[..at].iter().all(|other| other != child));
        assert!(all[at].get_value(Class1::child_property()).as_ref() == Some(child));
    }
}

#[test]
fn a_host_that_leaves_takes_its_resources_with_it() {
    let (root, all, _) = elements(2);
    let child = Class1::new();
    let gone = child.downgrade();
    let host = TestPanel::new();
    let setter = Setter::new_binding_base(Class1::child_property(), Rc::new(ResourceBinding("child")));
    root.styles().add(Style::with_setters(Selectors::of_type::<Class1>(), [setter]));
    host.resources().set("child", Some(Rc::new(Some(child))));
    let below: Vec<_> = (0..3).map(|_| Class1::new()).collect();
    below.iter().for_each(|element| host.add_child(element));
    root.logical_children().add(host.clone().upcast());
    assert!(below.iter().all(|element| element.get_value(Class1::child_property()).is_some()));
    assert!(all.iter().all(|element| element.get_value(Class1::child_property()).is_none()));
    root.logical_children().remove(&host.clone().upcast());
    drop((host, below));
    assert!(gone.upgrade().is_none(), "nobody has the resource any more");
}

#[test]
fn an_element_out_of_its_tree_finds_nothing_and_then_the_same_again() {
    let (root, all, asked) = elements(2);
    let element: Ref<StyledElement> = all[0].clone().upcast();
    for _ in 0..3 {
        root.logical_children().remove(&element);
        assert_eq!("foodefault", all[0].foo());
        root.logical_children().add(element.clone());
        assert_eq!("foo", all[0].foo());
    }
    assert!(asked.get() <= 2, "{} lookups", asked.get());
}
