//! Hosts whose few styles are for other elements: an element does not count them among its lists, and still gets what they
//! come to have for it. Every case runs with both engines.

use super::test_support::*;
use super::testing::use_new_engine;
use super::*;
use crate::controls::{ResourceDictionary, ResourceKey};
use crate::*;

fn foo_style(selector: Selector, value: &str) -> Ref<Style> {
    Style::with_setters(selector, [Setter::new(Class1::foo_property(), value.to_string())])
}

/// A root with a style for [`Class1`], below it a host with one for [`Class3`], and in that a [`Class1`].
fn below_a_host() -> (Ref<TestRoot>, Ref<TestPanel>, Ref<Class1>) {
    let (root, host, target) = (TestRoot::new(), TestPanel::new(), Class1::new());
    root.styles().add(foo_style(Selectors::of_type::<Class1>(), "of the root"));
    host.styles().add(Style::with_selector(Selectors::of_type::<Class3>()));
    host.add_child(&target);
    set_child(&root, &host);
    (root, host, target)
}

fn with_both_engines(case: impl Fn()) {
    for is_new in [false, true] {
        use_new_engine(is_new);
        case();
    }
}

#[test]
fn a_style_that_comes_later_is_for_the_element() {
    with_both_engines(|| {
        let (_root, host, target) = below_a_host();
        assert_eq!("of the root", target.foo());
        let style = foo_style(Selectors::of_type::<Class1>(), "of the host");
        host.styles().add(style.clone());
        target.apply_styling();
        assert_eq!("of the host", target.foo());
        host.styles().remove(style);
        assert_eq!("of the root", target.foo());
        host.styles().add(foo_style(Selectors::is::<StyledElement>(), "of a base class"));
        target.apply_styling();
        assert_eq!("of a base class", target.foo());
    });
}

#[test]
fn styles_for_a_class_or_a_name_are_for_the_element_when_the_type_is() {
    with_both_engines(|| {
        let (_root, host, target) = below_a_host();
        host.styles().add(foo_style(Selectors::of_type::<Class1>().class("on"), "on"));
        target.apply_styling();
        assert_eq!("of the root", target.foo());
        target.classes().add("on");
        assert_eq!("on", target.foo());
        target.classes().remove("on");
        assert_eq!("of the root", target.foo());
    });
}

#[test]
fn an_element_styled_as_another_has_the_styles_of_that_one() {
    with_both_engines(|| {
        let (_root, host, _target) = below_a_host();
        let target = StyledAsClass1::new();
        host.styles().add(foo_style(Selectors::of_type::<Class1>(), "as the other"));
        host.add_child(&target);
        assert_eq!("as the other", target.foo());
    });
}

#[test]
fn a_collection_in_the_collection_and_a_style_in_a_style_are_looked_into() {
    with_both_engines(|| {
        let (_root, host, target) = below_a_host();
        let inner = Styles::new();
        inner.add(foo_style(Selectors::of_type::<Class1>(), "inside"));
        host.styles().add(inner.clone());
        target.apply_styling();
        assert_eq!("inside", target.foo());
        host.styles().remove(inner);
        assert_eq!("of the root", target.foo());

        // The outer one is for another class; the one in it is for what has a class of that kind above itself.
        let outer = Style::with_selector(Selectors::of_type::<TestPanel>());
        outer.children().add(foo_style(Selectors::nesting(None).child().of_type::<Class1>(), "nested"));
        host.styles().add(outer);
        target.apply_styling();
        assert_eq!("nested", target.foo());
    });
}

#[test]
fn an_element_that_moves_has_the_styles_of_its_new_host() {
    with_both_engines(|| {
        let (root, host, target) = below_a_host();
        let other = TestPanel::new();
        other.styles().add(foo_style(Selectors::of_type::<Class1>(), "of the other host"));
        set_child(&root, &other);
        host.remove_child(&target);
        other.add_child(&target);
        assert_eq!("of the other host", target.foo());
        other.remove_child(&target);
        host.add_child(&target);
        assert_eq!("of the root", target.foo());
    });
}

/// A subtree that is built before it is in a tree, as that of a template: its hosts begin to have styles there.
#[test]
fn hosts_that_begin_to_have_styles_outside_a_tree_give_them_in_it() {
    with_both_engines(|| {
        let root = TestRoot::new();
        root.styles().add(foo_style(Selectors::of_type::<Class1>(), "of the root"));
        for round in 0..3 {
            let (host, target) = (TestPanel::new(), Class1::new());
            host.add_child(&target);
            // Asked for its styles while it is in no tree.
            target.apply_styling();
            host.styles().add(foo_style(Selectors::of_type::<Class1>(), &format!("host {round}")));
            set_child(&root, &host);
            assert_eq!(format!("host {round}"), target.foo());
            remove_child(&root, &host);
            assert_eq!(0, host.styles().count() - 1);
        }
        let target = Class1::new();
        set_child(&root, &target);
        assert_eq!("of the root", target.foo());
    });
}

#[test]
fn an_answer_about_resources_ends_when_an_element_begins_to_have_some() {
    let (root, host, target) = below_a_host();
    let key = ResourceKey::from("key");
    root.resources().set(key.clone(), Some(boxed("of the root".to_string())));
    let found = |element: &Ref<Class1>| {
        element.find_resource(&key).and_then(|value| value.downcast_ref::<String>().cloned())
    };
    assert_eq!(Some("of the root"), found(&target).as_deref());
    let resources = ResourceDictionary::new();
    resources.set(key.clone(), Some(boxed("of the host".to_string())));
    host.set_resources(resources);
    assert_eq!(Some("of the host"), found(&target).as_deref());
    target.resources();
    assert_eq!(Some("of the host"), found(&target).as_deref());
    target.resources().set(key.clone(), Some(boxed("its own".to_string())));
    assert_eq!(Some("its own"), found(&target).as_deref());
}
