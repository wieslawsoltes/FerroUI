//! Tests for styles, style collections, control themes and setters.
//!
//! Ported from the style tests of the reference implementation, with the
//! classes of `test_support` in place of controls and observables in place
//! of binding descriptions.

use super::test_support::*;
use super::testing::use_new_engine;
use super::*;
use crate::controls::{IResourceHost, IResourceNode, ResourceDictionary, ResourceHostRef, ResourceKey, ResourceValue, ResourcesChangedEventArgs};
use crate::data::BindingPriority;
use crate::property_store::FrameType;
use crate::reactive::{Disposable, IDisposable, IObservable, IObserver, LightweightSubject, Observable};
use crate::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn foo_setter(value: &str) -> Rc<Setter> {
    Setter::new(Class1::foo_property(), value.to_string())
}

fn foo_style(selector: Selector, value: &str) -> Ref<Style> {
    Style::with_setters(selector, [foo_setter(value)])
}

/// A binding-like source that counts its subscriptions.
struct TestSource {
    value: String,
    subscriptions: Rc<Cell<i32>>,
}

impl IObservable<BoxedValue> for TestSource {
    fn subscribe(&self, observer: Rc<dyn IObserver<BoxedValue>>) -> Rc<dyn IDisposable> {
        self.subscriptions.set(self.subscriptions.get() + 1);
        observer.on_next(Rc::new(self.value.clone()));
        let subscriptions = self.subscriptions.clone();
        Disposable::create(move || subscriptions.set(subscriptions.get() - 1))
    }
}

fn source(value: &str) -> (Rc<dyn IObservable<BoxedValue>>, Rc<Cell<i32>>) {
    let subscriptions = Rc::new(Cell::new(0));
    (Rc::new(TestSource { value: value.to_string(), subscriptions: subscriptions.clone() }), subscriptions)
}

/// A resource host that records the notifications it receives.
#[derive(Default)]
struct TestHost {
    notifications: Cell<u32>,
}

impl IResourceNode for TestHost {
    fn has_resources(&self) -> bool {
        false
    }

    fn try_get_resource(&self, _key: &ResourceKey, _theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        None
    }
}

impl IResourceHost for TestHost {
    fn resources_changed(&self, _handler: Rc<dyn Fn(&ResourcesChangedEventArgs)>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }

    fn notify_hosted_resources_changed(&self, _e: ResourcesChangedEventArgs) {
        self.notifications.set(self.notifications.get() + 1);
    }
}

fn test_host() -> (Rc<TestHost>, ResourceHostRef) {
    let host = Rc::new(TestHost::default());
    (host.clone(), ResourceHostRef::from(host))
}

// --- Style -------------------------------------------------------------------

#[test]
fn style_with_only_type_selector_should_update_value() {
    let style = foo_style(Selectors::of_type::<Class1>(), "Foo");
    let target = Class1::new();

    try_attach(&style, &target, None);

    assert_eq!(target.foo(), "Foo");
}

#[test]
fn style_with_class_selector_should_update_and_restore_value() {
    let style = foo_style(Selectors::of_type::<Class1>().class("foo"), "Foo");
    let target = Class1::new();

    try_attach(&style, &target, None);
    assert_eq!(target.foo(), "foodefault");
    target.classes().add("foo");
    assert_eq!(target.foo(), "Foo");
    target.classes().remove("foo");
    assert_eq!(target.foo(), "foodefault");
}

#[test]
fn style_with_class_selector_should_update_and_restore_value_with_template_priority_value() {
    let style = foo_style(Selectors::of_type::<Class1>().class("foo"), "Foo");
    let target = Class1::new();
    target.set_value_with_priority(Class1::foo_property(), "unset-foo".to_string(), BindingPriority::Template);

    try_attach(&style, &target, None);
    assert_eq!(target.foo(), "unset-foo");
    target.classes().add("foo");
    assert_eq!(target.foo(), "Foo");
    target.classes().remove("foo");
    assert_eq!(target.foo(), "unset-foo");
}

#[test]
fn style_with_no_selector_should_apply_to_containing_control() {
    let style = Style::new();
    style.add_setter(foo_setter("Foo"));
    let target = Class1::new();

    try_attach(&style, &target, None);

    assert_eq!(target.foo(), "Foo");
}

#[test]
#[should_panic(expected = "Invalid selector: Template selector must be followed by control selector.")]
fn should_throw_for_selector_with_trailing_template_selector() {
    Style::with_selector(Selectors::of_type::<Class1>().template());
}

#[test]
fn style_with_no_selector_should_not_apply_to_other_control() {
    let style = Style::new();
    style.add_setter(foo_setter("Foo"));
    let target = Class1::new();
    let other = Class1::new();

    try_attach(&style, &target, Some(StyleHostRef::from(&other)));

    assert_eq!(target.foo(), "foodefault");
}

#[test]
fn local_value_should_override_style() {
    let style = foo_style(Selectors::of_type::<Class1>(), "Foo");
    let target = Class1::new();
    target.set_foo("Original");

    try_attach(&style, &target, None);

    assert_eq!(target.foo(), "Original");
}

#[test]
fn later_styles_should_override_earlier() {
    let styles = Styles::new();
    styles.add(foo_style(Selectors::of_type::<Class1>().class("foo"), "Foo"));
    styles.add(foo_style(Selectors::of_type::<Class1>().class("foo"), "Bar"));

    let target = Class1::new();
    let values = record_values(&target, Class1::foo_property());

    styles.try_attach(&target, None);
    target.classes().add("foo");
    target.classes().remove("foo");

    assert_eq!(*values.borrow(), vec!["foodefault", "Bar", "foodefault"]);
}

#[test]
fn later_styles_should_override_earlier_2() {
    let styles = Styles::new();
    styles.add(foo_style(Selectors::of_type::<Class1>().class("foo"), "Foo"));
    styles.add(foo_style(Selectors::of_type::<Class1>().class("bar"), "Bar"));

    let target = Class1::new();
    let values = record_values(&target, Class1::foo_property());

    styles.try_attach(&target, None);
    target.classes().add("bar");
    target.classes().add("foo");
    target.classes().remove("foo");

    assert_eq!(*values.borrow(), vec!["foodefault", "Bar"]);
}

#[test]
fn later_styles_should_override_earlier_3() {
    let (foo, _) = source("Foo");
    let (bar, _) = source("Bar");
    let styles = Styles::new();
    let style1 = Style::with_selector(Selectors::of_type::<Class1>().class("foo"));
    style1.add_setter(Setter::new_binding(Class1::foo_property(), foo));
    let style2 = Style::with_selector(Selectors::of_type::<Class1>().class("bar"));
    style2.add_setter(Setter::new_binding(Class1::foo_property(), bar));
    styles.add(style1);
    styles.add(style2);

    let target = Class1::new();
    let values = record_values(&target, Class1::foo_property());

    styles.try_attach(&target, None);
    target.classes().add("bar");
    target.classes().add("foo");
    target.classes().remove("foo");

    assert_eq!(*values.borrow(), vec!["foodefault", "Bar"]);
}

#[test]
fn later_styles_should_override_earlier_4() {
    let styles = Styles::new();
    styles.add(foo_style(Selectors::of_type::<Class1>().class("foo"), "foo1"));
    let second = foo_style(Selectors::of_type::<Class1>().class("foo"), "foo2");
    second.add_setter(Setter::new(Class1::double_property(), 123.4));
    styles.add(second);

    let target = Class1::new();
    styles.try_attach(&target, None);
    target.classes().add("foo");

    assert_eq!(target.foo(), "foo2");
    assert_eq!(target.double(), 123.4);
}

#[test]
fn later_styles_should_override_earlier_with_begin_end_styling() {
    let styles = Styles::new();
    let first = foo_style(Selectors::of_type::<Class1>().class("foo"), "foo1");
    first.add_setter(Setter::new(Class1::double_property(), 123.4));
    styles.add(first);
    styles.add(foo_style(Selectors::of_type::<Class1>().class("foo").class("bar"), "foo2"));

    let target = Class1::new();
    target.values().begin_styling();
    styles.try_attach(&target, None);
    target.values().end_styling(&target);

    target.classes().add("bar");
    target.classes().add("foo");

    assert_eq!(target.foo(), "foo2");
    assert_eq!(target.double(), 123.4);

    target.classes().remove("foo");

    assert_eq!(target.double(), 0.0);
}

fn root_with_two_styles(first: Ref<Style>, second: Ref<Style>) -> Ref<TestRoot> {
    let root = TestRoot::new();
    root.styles().add(first);
    root.styles().add(second);
    root
}

#[test]
fn inactive_values_should_not_be_made_active_during_style_attach() {
    let root = root_with_two_styles(
        foo_style(Selectors::of_type::<Class1>(), "Foo"),
        foo_style(Selectors::of_type::<Class1>(), "Bar"),
    );

    let target = Class1::new();
    let values = record_values(&target, Class1::foo_property());

    set_child(&root, &target);

    assert_eq!(*values.borrow(), vec!["foodefault", "Bar"]);
}

#[test]
fn inactive_bindings_should_not_be_made_active_during_style_attach() {
    let (foo, foo_subscriptions) = source("Foo");
    let (bar, bar_subscriptions) = source("Bar");
    let first = Style::with_selector(Selectors::of_type::<Class1>());
    first.add_setter(Setter::new_binding(Class1::foo_property(), foo));
    let second = Style::with_selector(Selectors::of_type::<Class1>());
    second.add_setter(Setter::new_binding(Class1::foo_property(), bar));
    let root = root_with_two_styles(first, second);

    let target = Class1::new();
    let values = record_values(&target, Class1::foo_property());

    set_child(&root, &target);

    assert_eq!(*values.borrow(), vec!["foodefault", "Bar"]);
    assert_eq!(foo_subscriptions.get(), 0);
    assert_eq!(bar_subscriptions.get(), 1);
}

#[test]
fn inactive_values_should_not_be_made_active_during_style_detach() {
    let root = root_with_two_styles(
        foo_style(Selectors::of_type::<Class1>(), "Foo"),
        foo_style(Selectors::of_type::<Class1>(), "Bar"),
    );

    let target = Class1::new();
    set_child(&root, &target);

    let values = record_values(&target, Class1::foo_property());
    remove_child(&root, &target);

    assert_eq!(*values.borrow(), vec!["Bar", "foodefault"]);
}

#[test]
fn inactive_values_should_not_be_made_active_during_style_detach_2() {
    let root = root_with_two_styles(
        foo_style(Selectors::of_type::<Class1>().class("foo"), "Foo"),
        foo_style(Selectors::of_type::<Class1>(), "Bar"),
    );

    let target = Class1::new();
    target.classes().add("foo");
    set_child(&root, &target);

    let values = record_values(&target, Class1::foo_property());
    remove_child(&root, &target);

    assert_eq!(*values.borrow(), vec!["Foo", "foodefault"]);
}

#[test]
fn inactive_bindings_should_not_be_made_active_during_style_detach() {
    let (foo, foo_subscriptions) = source("Foo");
    let (bar, bar_subscriptions) = source("Bar");
    let first = Style::with_selector(Selectors::of_type::<Class1>());
    first.add_setter(Setter::new_binding(Class1::foo_property(), foo));
    let second = Style::with_selector(Selectors::of_type::<Class1>());
    second.add_setter(Setter::new_binding(Class1::foo_property(), bar));
    let root = root_with_two_styles(first, second);

    let target = Class1::new();
    set_child(&root, &target);

    let values = record_values(&target, Class1::foo_property());
    remove_child(&root, &target);

    assert_eq!(*values.borrow(), vec!["Bar", "foodefault"]);
    assert_eq!(foo_subscriptions.get(), 0);
    assert_eq!(bar_subscriptions.get(), 0);
}

struct ChildTemplate {
    instantiation_count: Rc<Cell<u32>>,
}

impl ITemplate for ChildTemplate {
    fn build(&self) -> BoxedValue {
        self.instantiation_count.set(self.instantiation_count.get() + 1);
        Rc::new(Some(Class1::new()))
    }
}

fn template_style(selector: Selector, count: &Rc<Cell<u32>>) -> Ref<Style> {
    let style = Style::with_selector(selector);
    style.add_setter(Setter::new_template(
        Class1::child_property(),
        Rc::new(ChildTemplate { instantiation_count: count.clone() }),
    ));
    style
}

// The template of the reference test builds a canvas for the child of a
// decorator; here it builds the child of a `Class1`.
#[test]
fn setter_should_materialize_template_to_property() {
    let control = Class1::new();
    let template = Rc::new(ChildTemplate { instantiation_count: Rc::new(Cell::new(0)) });
    let setter = Setter::new_template(Class1::child_property(), template);

    let style = Style::with_selector(Selectors::is::<Class1>());
    style.add_setter(setter);
    try_attach(&style, &control, None);

    assert!(control.get_value(Class1::child_property()).is_some_and(|child| child.is::<Class1>()));
}

#[test]
fn template_in_non_matching_style_is_not_built() {
    let count = Rc::new(Cell::new(0));
    let styles = Styles::new();
    styles.add(template_style(Selectors::of_type::<Class1>().class("foo"), &count));
    styles.add(template_style(Selectors::of_type::<Class1>(), &count));

    let target = Class1::new();
    target.values().begin_styling();
    styles.try_attach(&target, None);
    target.values().end_styling(&target);

    assert!(target.get_value(Class1::child_property()).is_some());
    assert_eq!(count.get(), 1);
}

#[test]
fn template_in_inactive_style_is_not_built() {
    let count = Rc::new(Cell::new(0));
    let styles = Styles::new();
    styles.add(template_style(Selectors::of_type::<Class1>(), &count));
    styles.add(template_style(Selectors::of_type::<Class1>(), &count));

    let target = Class1::new();
    target.values().begin_styling();
    styles.try_attach(&target, None);
    target.values().end_styling(&target);

    assert!(target.get_value(Class1::child_property()).is_some());
    assert_eq!(count.get(), 1);
}

#[test]
fn setter_should_materialize_template_once_per_control() {
    let count = Rc::new(Cell::new(0));
    let style = template_style(Selectors::of_type::<Class1>(), &count);
    let first = Class1::new();
    let second = Class1::new();

    try_attach(&style, &first, None);
    try_attach(&style, &second, None);

    let first_child = first.get_value(Class1::child_property()).unwrap();
    let second_child = second.get_value(Class1::child_property()).unwrap();
    assert!(first_child != second_child);
    assert_eq!(first.get_value(Class1::child_property()).unwrap(), first_child);
    assert_eq!(count.get(), 2);
}

#[test]
fn style_should_detach_when_control_removed_from_logical_tree() {
    let style = foo_style(Selectors::of_type::<Class1>(), "Foo");
    let target = Class1::new();
    let root = TestRoot::with_child(&target);

    try_attach(&style, &target, None);
    assert_eq!(target.foo(), "Foo");

    remove_child(&root, &target);
    assert_eq!(target.foo(), "foodefault");
}

#[test]
fn removing_style_should_detach_from_control() {
    let target = Class1::new();
    let root = TestRoot::new();
    root.styles().add(foo_style(Selectors::of_type::<Class1>(), "Foo"));
    set_child(&root, &target);

    root.measure(Size::INFINITY);
    assert_eq!(target.foo(), "Foo");

    root.styles().remove_at(0);
    assert_eq!(target.foo(), "foodefault");
}

#[test]
fn adding_style_should_attach_to_control() {
    let target = Class1::new();
    let root = TestRoot::new();
    root.styles().add(foo_style(Selectors::of_type::<Class1>(), "Foo"));
    set_child(&root, &target);

    root.measure(Size::INFINITY);
    assert_eq!(target.foo(), "Foo");

    root.styles().add(foo_style(Selectors::of_type::<Class1>(), "Bar"));
    target.apply_styling();
    assert_eq!(target.foo(), "Bar");
}

#[test]
fn removing_style_with_nested_style_should_detach_from_control() {
    let target = Class1::new();
    let root = TestRoot::new();
    let nested = Styles::new();
    nested.add(foo_style(Selectors::of_type::<Class1>(), "Foo"));
    root.styles().add(&nested);
    set_child(&root, &target);

    assert_eq!(target.foo(), "Foo");

    root.styles().remove_at(0);
    assert_eq!(target.foo(), "foodefault");
}

#[test]
fn adding_nested_style_should_attach_to_control() {
    let target = Class1::new();
    let root = TestRoot::new();
    let nested = Styles::new();
    nested.add(foo_style(Selectors::of_type::<Class1>(), "Foo"));
    root.styles().add(&nested);
    set_child(&root, &target);

    assert_eq!(target.foo(), "Foo");

    nested.add(foo_style(Selectors::of_type::<Class1>(), "Bar"));
    target.apply_styling();
    assert_eq!(target.foo(), "Bar");
}

#[test]
fn removing_nested_style_should_detach_from_control() {
    let target = Class1::new();
    let root = TestRoot::new();
    let nested = Styles::new();
    nested.add(foo_style(Selectors::of_type::<Class1>(), "Foo"));
    nested.add(foo_style(Selectors::of_type::<Class1>(), "Bar"));
    root.styles().add(&nested);
    set_child(&root, &target);

    assert_eq!(target.foo(), "Bar");

    nested.remove_at(1);
    target.apply_styling();
    assert_eq!(target.foo(), "Foo");
}

#[test]
fn adding_style_with_no_setters_or_animations_should_not_invalidate_styles() {
    let target = Class1::new();
    let root = TestRoot::new();
    root.styles().add(foo_style(Selectors::of_type::<Class1>(), "Foo"));
    set_child(&root, &target);

    assert_eq!(target.foo(), "Foo");

    root.styles().add(Style::with_selector(Selectors::of_type::<Class1>()));

    assert_eq!(target.foo(), "Foo");
}

/// Adds `style` to a tree with an element that has a value of another one, and takes it out again: whether the element
/// looked for its styles again when it came, and whether it did when it went.
fn looks_again(style: &dyn Fn() -> Rc<dyn IStyle>) -> (bool, bool) {
    let (target, root, nested) = (Class1::new(), TestRoot::new(), Styles::new());
    root.styles().add(foo_style(Selectors::of_type::<Class1>(), "Foo"));
    root.styles().add(&nested);
    set_child(&root, &target);
    assert_eq!(target.foo(), "Foo");
    nested.add(style());
    // The styles are off until the next pass.
    let came = target.foo() != "Foo";
    target.apply_styling();
    let before = target.foo();
    nested.remove_at(0);
    (came, target.foo() != before)
}

#[test]
fn only_a_style_that_has_something_makes_elements_look_for_their_styles() {
    let empty = || Style::with_selector(Selectors::of_type::<Class1>());
    let within = |child: Ref<Style>| {
        let style = empty();
        style.children().add(child);
        style
    };
    let child = |value: Option<&str>| {
        let selector = Selectors::nesting(None).class("on");
        value.map_or_else(|| Style::with_selector(selector.clone()), |value| foo_style(selector.clone(), value))
    };
    let all = |of: Vec<Ref<Style>>| {
        let styles = Styles::new();
        of.into_iter().for_each(|style| styles.add(style));
        styles
    };
    let none = (false, false);
    assert_eq!(looks_again(&|| empty().into()), none);
    assert_eq!(looks_again(&|| within(child(None)).into()), none);
    assert_eq!(looks_again(&|| all(Vec::new()).into()), none);
    assert_eq!(looks_again(&|| all(vec![empty(), within(child(None))]).into()), none);
    // The value is another one from then on, and the first one again without it.
    assert_eq!(looks_again(&|| foo_style(Selectors::of_type::<Class1>(), "Bar").into()), (true, true));
    // One inside that has a setter is enough, also where it is for other elements.
    assert_eq!(looks_again(&|| within(child(Some("Bar"))).into()), (true, false));
    assert_eq!(looks_again(&|| all(vec![empty(), within(child(Some("Bar")))]).into()), (true, false));
}

/// A source that says whether a style has setters is not asked for them by who adds the style.
#[cfg(feature = "language-binding")]
#[test]
fn a_source_says_whether_a_style_has_setters_without_making_them() {
    let made = Rc::new(Cell::new(0));
    let from = |has_any: fn(&StyleBase) -> bool| {
        let (style, made) = (Style::with_selector(Selectors::of_type::<Class1>()), made.clone());
        style.set_known_setters_source(
            Rc::new(move |style| {
                made.set(made.get() + 1);
                if has_any(style) {
                    style.add_setter(foo_setter("Late"));
                }
            }),
            has_any,
        );
        style
    };
    let (target, root) = (Class1::new(), TestRoot::new());
    root.styles().add(foo_style(Selectors::of_type::<Class1>(), "Foo"));
    set_child(&root, &target);
    root.styles().add(from(|_| false));
    assert_eq!((target.foo().as_str(), made.get()), ("Foo", 0));
    root.styles().add(from(|_| true));
    assert_eq!((target.foo().as_str(), made.get()), ("foodefault", 0));
    // Now both may match, and are asked.
    target.apply_styling();
    assert_eq!((target.foo().as_str(), made.get()), ("Late", 2));
}

#[test]
fn invalidating_styles_should_detach_activator() {
    let style = foo_style(Selectors::of_type::<Class1>().class("foo"), "Foo");
    let target = Class1::new();

    try_attach(&style, &target, None);
    assert_eq!(target.classes().listener_count(), 1);

    target.invalidate_styles(false);
    assert_eq!(target.classes().listener_count(), 0);
}

#[test]
fn style_should_set_owner_on_assigned_resources() {
    let (_host, host_ref) = test_host();
    let target = Style::new();
    target.add_owner(&host_ref);

    let resources = ResourceDictionary::new();
    target.set_resources(resources.clone());

    assert!(resources.owner() == Some(host_ref));
}

#[test]
fn style_should_set_owner_on_assigned_resources_2() {
    let (_host, host_ref) = test_host();
    let target = Style::new();

    let resources = ResourceDictionary::new();
    target.set_resources(resources.clone());
    assert!(resources.owner().is_none());

    target.add_owner(&host_ref);

    assert!(resources.owner() == Some(host_ref));
}

#[test]
fn nested_style_can_be_added() {
    let parent = Style::with_selector(Selectors::of_type::<Class1>());
    let nested = Style::with_selector(Selectors::nesting(None).class("foo"));

    parent.children().add(&nested);

    assert_eq!(nested.parent().unwrap(), parent);
}

#[test]
fn nested_or_style_can_be_added() {
    let parent = Style::with_selector(Selectors::of_type::<Class1>());
    let nested = Style::with_selector(Selectors::or([
        Selectors::nesting(None).class("foo"),
        Selectors::nesting(None).class("bar"),
    ]));

    parent.children().add(&nested);

    assert_eq!(nested.parent().unwrap(), parent);
}

#[test]
#[should_panic(expected = "Child styles must have a selector.")]
fn nested_style_without_selector_throws() {
    let parent = Style::with_selector(Selectors::of_type::<Class1>());
    let nested = Style::new();

    parent.children().add(&nested);
}

#[test]
fn nested_style_applies_to_control() {
    let parent = Style::with_selector(Selectors::of_type::<Class1>());
    parent.children().add(foo_style(Selectors::nesting(None).class("foo"), "Nested"));
    let root = TestRoot::new();
    root.styles().add(&parent);

    let target = Class1::new();
    set_child(&root, &target);
    assert_eq!(target.foo(), "foodefault");

    target.classes().add("foo");
    assert_eq!(target.foo(), "Nested");
}

#[test]
fn should_not_share_instance_when_or_selector_is_present() {
    let style = foo_style(
        Selectors::or([Selectors::of_type::<Class1>(), Selectors::of_type::<Class2>().class("bar")]),
        "Foo",
    );

    let target1 = Class1::new();
    target1.classes().add("foo");
    let target2 = Class2::new();

    try_attach(&style, &target1, None);
    try_attach(&style, &target2, None);

    assert_eq!(target1.foo(), "Foo");
    assert_eq!(target2.foo(), "foodefault");
}

#[test]
fn style_without_activator_shares_one_instance_between_controls() {
    let style = foo_style(Selectors::of_type::<Class1>(), "Foo");
    let first = Class1::new();
    let second = Class1::new();

    try_attach(&style, &first, None);
    try_attach(&style, &second, None);

    let first_frames = first.values().frames();
    let second_frames = second.values().frames();
    assert_eq!(first_frames.len(), 1);
    assert!(Rc::ptr_eq(&first_frames[0], &second_frames[0]));
    assert_eq!(first.foo(), "Foo");
    assert_eq!(second.foo(), "Foo");
}

#[test]
fn style_with_activator_does_not_share_instances() {
    let style = foo_style(Selectors::of_type::<Class1>().class("foo"), "Foo");
    let first = Class1::new();
    let second = Class1::new();

    try_attach(&style, &first, None);
    try_attach(&style, &second, None);

    assert!(!Rc::ptr_eq(&first.values().frames()[0], &second.values().frames()[0]));
    first.classes().add("foo");
    assert_eq!(first.foo(), "Foo");
    assert_eq!(second.foo(), "foodefault");
}

#[test]
#[should_panic(expected = "Duplicate setter encountered for property 'Foo' in 'Class1'.")]
fn duplicate_setters_are_rejected() {
    let style = Style::with_setters(Selectors::of_type::<Class1>(), [foo_setter("a"), foo_setter("b")]);
    try_attach(&style, &Class1::new(), None);
}

fn duplicate_foo_style() -> Ref<Style> {
    Style::with_setters(Selectors::of_type::<Class1>(), [foo_setter("a"), foo_setter("b")])
}

#[test]
fn a_duplicate_setter_is_an_error_of_the_fallible_styling_path() {
    let root = TestRoot::new();
    root.styles().add(duplicate_foo_style());
    let target = Class1::new();

    // Attached during initialization: styling is deferred to the end of it.
    target.begin_init();
    set_child(&root, &target);
    let error = target.try_end_init().expect_err("the style has two setters for a property");
    let expected = DuplicateSetterError { property: "Foo".to_string(), style: "Class1".to_string() };
    assert_eq!(error, InitializationError::DuplicateSetter(expected.clone()));
    assert_eq!(error.to_string(), "Duplicate setter encountered for property 'Foo' in 'Class1'.");

    // As after the exception of the managed original: the initialization was ended, the
    // element is neither styled nor initialized and no frame of the style was added.
    assert!(!target.is_initialized());
    assert!(target.values().frames().is_empty());
    assert_eq!(target.foo(), "foodefault");

    // The styling pass was ended: styling can be attempted again and fails the same way.
    assert_eq!(target.try_apply_styling(), Err(expected));

    // Without the offending style the element is styled.
    root.styles().clear();
    root.styles().add(foo_style(Selectors::of_type::<Class1>(), "Root"));
    assert_eq!(target.try_apply_styling(), Ok(true));
    assert_eq!(target.foo(), "Root");
}

#[test]
fn a_duplicate_setter_of_a_control_theme_is_an_error_of_the_fallible_styling_path() {
    let root = TestRoot::new();
    let target = Class1::new();
    let theme = ControlTheme::with_setters(Class1::TYPE, [foo_setter("a"), foo_setter("b")]);
    target.begin_init();
    target.set_theme(Some(theme));
    set_child(&root, &target);
    let error = target.try_end_init().expect_err("the theme has two setters for a property");
    assert!(error.to_string().starts_with("Duplicate setter encountered for property 'Foo' in '"), "{error}");
    assert!(target.values().frames().is_empty());
}

#[test]
fn the_initialization_contract_reports_a_duplicate_setter() {
    let root = TestRoot::new();
    root.styles().add(duplicate_foo_style());
    let target = Class1::new();
    let contract: Rc<dyn ISupportInitialize> = (&target).into();
    contract.begin_init();
    set_child(&root, &target);
    let error = contract.try_end_init().expect_err("the style has two setters for a property");
    assert_eq!(error.to_string(), "Duplicate setter encountered for property 'Foo' in 'Class1'.");

    // An element without a failing style ends its initialization.
    let other = Class1::new();
    let contract: Rc<dyn ISupportInitialize> = (&other).into();
    contract.begin_init();
    assert_eq!(contract.try_end_init(), Ok(()));
}

#[test]
#[should_panic(expected = "Duplicate setter encountered for property 'Foo' in 'Class1'.")]
fn a_duplicate_setter_panics_in_end_init() {
    let root = TestRoot::new();
    root.styles().add(duplicate_foo_style());
    let target = Class1::new();
    target.begin_init();
    set_child(&root, &target);
    target.end_init();
}

#[test]
#[should_panic(expected = "Duplicate setter encountered for property 'Foo' in 'Class1'.")]
fn a_duplicate_setter_panics_in_apply_styling() {
    let root = TestRoot::new();
    root.styles().add(duplicate_foo_style());
    // Attaching to the logical tree applies styling.
    set_child(&root, &Class1::new());
}

#[test]
fn style_display_string_is_its_selector() {
    assert_eq!(Style::with_selector(Selectors::of_type::<Class1>().class("foo")).to_display_string(), "Class1.foo");
    assert_eq!(Style::new().to_display_string(), "Style");
}

#[test]
fn styles_of_ancestors_apply_with_nearer_styles_taking_precedence() {
    let root = TestRoot::new();
    root.styles().add(foo_style(Selectors::of_type::<Class1>(), "Root"));
    let parent = Class3::new();
    set_child(&root, &parent);
    let target = Class1::new();
    set_child(&parent, &target);
    assert_eq!(target.foo(), "Root");

    let other = Class1::new();
    let nearer = Class3::new();
    nearer.styles().add(foo_style(Selectors::of_type::<Class1>(), "Parent"));
    set_child(&nearer, &other);
    set_child(&parent, &nearer);
    assert_eq!(other.foo(), "Parent");
}

// --- global styles -----------------------------------------------------------

/// The global style host: what the application object is to a tree.
pub(super) struct GlobalStyles {
    pub(super) styles: Ref<Styles>,
    pub(super) resources: Ref<ResourceDictionary>,
    added: Cell<u32>,
    removed: Cell<u32>,
}

impl IResourceNode for GlobalStyles {
    fn has_resources(&self) -> bool {
        self.resources.has_resources() || self.styles.has_resources()
    }

    fn try_get_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        self.resources.try_get_resource(key, theme).or_else(|| self.styles.try_get_resource(key, theme))
    }
}

impl IResourceHost for GlobalStyles {
    fn resources_changed(&self, _handler: Rc<dyn Fn(&ResourcesChangedEventArgs)>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }

    fn notify_hosted_resources_changed(&self, _e: ResourcesChangedEventArgs) {}

    fn as_style_host(&self) -> Option<&dyn IStyleHost> {
        Some(self)
    }
}

impl IStyleHost for GlobalStyles {
    fn is_styles_initialized(&self) -> bool {
        true
    }

    fn styles(&self) -> Ref<Styles> {
        self.styles.clone()
    }

    fn styling_parent(&self) -> Option<StyleHostRef> {
        None
    }

    fn styles_added(&self, _styles: &[Rc<dyn IStyle>]) {
        self.added.set(self.added.get() + 1);
    }

    fn styles_removed(&self, _styles: &[Rc<dyn IStyle>]) {
        self.removed.set(self.removed.get() + 1);
    }
}

impl IGlobalStyles for GlobalStyles {
    fn global_styles_added(&self, _handler: Rc<GlobalStylesHandler>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }

    fn global_styles_removed(&self, _handler: Rc<GlobalStylesHandler>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }
}

pub(super) fn global_styles() -> Rc<GlobalStyles> {
    let host = Rc::new(GlobalStyles {
        styles: Styles::new(),
        resources: ResourceDictionary::new(),
        added: Cell::new(0),
        removed: Cell::new(0),
    });
    let host_ref = ResourceHostRef::from(host.clone());
    host.styles.add_owner(&host_ref);
    host.resources.add_owner(&host_ref);
    host
}

/// A logical root whose styling parent is a global style host.
#[repr(C)]
pub(super) struct AppRoot {
    base: layout::Layoutable,
    global: RefCell<Option<Rc<GlobalStyles>>>,
}

ferro_class!(AppRoot: Layoutable);
ferro_impl_classes!(AppRoot: FerroObjectImpl, VisualImpl, LayoutableImpl);
use crate::layout::{Layoutable, LayoutableImpl};

#[crate::ferro_override]
impl StyledElementImpl for AppRoot {
    fn is_logical_root(_this: &Self) -> bool {
        true
    }

    fn styling_parent(this: &Self) -> Option<StyleHostRef> {
        let global: Rc<dyn IStyleHost> = this.global.borrow().clone()?;
        Some(StyleHostRef::Other(global))
    }
}

impl AppRoot {
    pub(super) fn new(global: &Rc<GlobalStyles>) -> Ref<Self> {
        instantiate(Self { base: Layoutable::construct(), global: RefCell::new(Some(global.clone())) })
    }
}

#[test]
fn global_styles_apply_through_the_styling_parent_of_the_root() {
    let global = global_styles();
    global.styles.add(foo_style(Selectors::of_type::<Class1>(), "Global"));
    assert_eq!(global.added.get(), 1);

    let root = AppRoot::new(&global);
    let target = Class1::new();
    set_child(&root, &target);
    assert_eq!(target.foo(), "Global");

    // Styles of the tree take precedence over the global styles.
    let other = Class1::new();
    root.styles().add(foo_style(Selectors::of_type::<Class1>(), "Root"));
    set_child(&root, &other);
    assert_eq!(other.foo(), "Root");
}

#[test]
fn global_resources_are_found_through_the_styling_parent_of_the_root() {
    let global = global_styles();
    global.resources.add_value("foo", "global".to_string());

    let root = AppRoot::new(&global);
    let target = Class1::new();
    set_child(&root, &target);

    let found = target.try_find_resource(&"foo".into(), None).flatten().unwrap();
    assert_eq!((*found).downcast_ref::<String>().unwrap(), "global");
}

// --- Styles ------------------------------------------------------------------

#[test]
fn adding_style_should_set_owner() {
    let (_host, host_ref) = test_host();
    let target = Styles::new();
    target.add_owner(&host_ref);
    let style = Style::new();

    target.add(&style);

    assert!(style.owner() == Some(host_ref));
}

#[test]
fn removing_style_should_clear_owner() {
    let (_host, host_ref) = test_host();
    let target = Styles::new();
    target.add_owner(&host_ref);
    let style = Style::new();

    target.add(&style);
    assert!(target.remove(&style));

    assert!(style.owner().is_none());
    assert_eq!(target.count(), 0);
}

#[test]
fn styles_should_set_owner_on_assigned_resources() {
    let (_host, host_ref) = test_host();
    let target = Styles::new();
    target.add_owner(&host_ref);

    let resources = ResourceDictionary::new();
    target.set_resources(resources.clone());

    assert!(resources.owner() == Some(host_ref));
}

#[test]
fn styles_should_set_owner_on_assigned_resources_2() {
    let (_host, host_ref) = test_host();
    let target = Styles::new();

    let resources = ResourceDictionary::new();
    target.set_resources(resources.clone());

    target.add_owner(&host_ref);

    assert!(resources.owner() == Some(host_ref));
}

#[test]
fn styles_should_set_owner_on_child_style() {
    let (_host, host_ref) = test_host();
    let target = Styles::new();
    target.add_owner(&host_ref);

    let style = Style::new();
    target.add(&style);

    assert!(style.owner() == Some(host_ref));
}

#[test]
fn styles_should_set_owner_on_child_style_2() {
    let (_host, host_ref) = test_host();
    let target = Styles::new();

    let style = Style::new();
    target.add(&style);
    assert!(style.owner().is_none());

    target.add_owner(&host_ref);

    assert!(style.owner() == Some(host_ref));
}

#[test]
fn styles_finds_resource_in_merged_dictionary() {
    let target = Styles::new();
    let merged = ResourceDictionary::new();
    merged.add_value("foo", "bar".to_string());
    target.resources().add_merged_dictionary(&merged);

    let found = target.try_get_resource(&"foo".into(), None).flatten().unwrap();
    assert_eq!((*found).downcast_ref::<String>().unwrap(), "bar");
    assert!(target.has_resources() || merged.has_resources());
}

#[test]
fn styles_collection_operations() {
    let target = Styles::new();
    let a = Style::new();
    let b = Style::new();
    let changes = Rc::new(Cell::new(0));
    let c = changes.clone();
    target.collection_changed(move |_| c.set(c.get() + 1));

    target.add(&a);
    target.insert(0, &b);
    assert_eq!(target.count(), 2);
    assert_eq!(target.index_of(&a), Some(1));
    assert!(target.contains(&b));

    target.clear();
    assert_eq!(target.count(), 0);
    assert!(!target.contains(&a));
    assert_eq!(changes.get(), 3);
}

// --- ControlTheme ------------------------------------------------------------

fn style_instances(target: &Class1) -> Vec<Rc<dyn crate::property_store::ValueFrame>> {
    target.values().frames().into_iter().filter(|frame| frame.as_any().is::<StyleInstance>()).collect()
}

#[test]
fn control_theme_attached_as_theme_and_templated_parent_theme_creates_distinct_instances() {
    // The same control theme can legitimately be attached to a control twice:
    // once as its own theme and once via the templated parent's theme. Each
    // attach must produce a distinct style instance so that the same object is
    // never inserted twice into the same value store.
    let theme = ControlTheme::with_setters(Class1::TYPE, [foo_setter("Foo")]);

    let target = Class1::new();
    let element: Ref<StyledElement> = target.clone().upcast();

    assert_eq!(theme.try_attach(&element, FrameType::Theme), SelectorMatchResult::AlwaysThisType);
    assert_eq!(theme.try_attach(&element, FrameType::TemplatedParentTheme), SelectorMatchResult::AlwaysThisType);

    let instances = style_instances(&target);
    assert_eq!(instances.len(), 2);
    assert!(!Rc::ptr_eq(&instances[0], &instances[1]));
}

#[test]
fn control_theme_reattach_after_remove_frames_does_not_duplicate_instance() {
    let theme = ControlTheme::with_setters(Class1::TYPE, [foo_setter("Foo")]);

    let target = Class1::new();
    let element: Ref<StyledElement> = target.clone().upcast();

    assert_eq!(theme.try_attach(&element, FrameType::Theme), SelectorMatchResult::AlwaysThisType);

    let store = target.values();
    store.begin_styling();
    store.remove_frames(&target, FrameType::Theme);
    store.end_styling(&target);

    assert_eq!(theme.try_attach(&element, FrameType::Theme), SelectorMatchResult::AlwaysThisType);

    let instances = style_instances(&target);
    assert_eq!(instances.len(), 1);
}

#[test]
fn control_theme_shares_instance_between_controls_for_same_frame_type() {
    let theme = ControlTheme::with_setters(Class1::TYPE, [foo_setter("Foo")]);

    let target1 = Class1::new();
    let target2 = Class1::new();
    let element1: Ref<StyledElement> = target1.clone().upcast();
    let element2: Ref<StyledElement> = target2.clone().upcast();

    assert_eq!(theme.try_attach(&element1, FrameType::Theme), SelectorMatchResult::AlwaysThisType);
    assert_eq!(theme.try_attach(&element2, FrameType::Theme), SelectorMatchResult::AlwaysThisType);

    let instances1 = style_instances(&target1);
    let instances2 = style_instances(&target2);
    assert_eq!(instances1.len(), 1);
    assert_eq!(instances2.len(), 1);
    assert!(Rc::ptr_eq(&instances1[0], &instances2[0]));
}

#[test]
#[should_panic(expected = "ControlTheme (for Class1) cannot be added to a Styles collection.")]
fn control_theme_cannot_be_added_to_styles() {
    let target = ControlTheme::for_type::<Class1>();
    let styles = Styles::new();
    styles.add(target);
}

#[test]
#[should_panic(expected = "ControlThemes cannot be added as a nested style.")]
fn control_theme_cannot_be_added_to_style_children() {
    let target = ControlTheme::for_type::<Class1>();
    let style = Style::with_selector(Selectors::of_type::<Class1>());
    style.children().add(target);
}

#[test]
#[should_panic(expected = "ControlThemes cannot be added as a nested style.")]
fn control_theme_cannot_be_added_to_control_theme_children() {
    let target = ControlTheme::for_type::<Class1>();
    let other = ControlTheme::for_type::<Class2>();
    other.children().add(target);
}

#[test]
#[should_panic(expected = "Child styles must have a selector.")]
fn style_without_selector_cannot_be_added_to_children() {
    let target = ControlTheme::for_type::<Class1>();
    target.children().add(Style::new());
}

#[test]
#[should_panic(expected = "Child styles must have a nesting selector.")]
fn style_without_nesting_selector_cannot_be_added_to_children() {
    let target = ControlTheme::for_type::<Class1>();
    target.children().add(Style::with_selector(Selectors::class(None, "foo")));
}

#[test]
#[should_panic(expected = "ControlTheme style may not directly contain a child or descendent selector.")]
fn style_with_non_template_child_selector_cannot_be_added_to_children() {
    let target = ControlTheme::for_type::<Class1>();
    target.children().add(Style::with_selector(Selectors::nesting(None).child().of_type::<Class1>()));
}

#[test]
#[should_panic(expected = "ControlTheme style may not directly contain a child or descendent selector.")]
fn style_with_non_template_descendent_selector_cannot_be_added_to_children() {
    let target = ControlTheme::for_type::<Class1>();
    target.children().add(Style::with_selector(Selectors::nesting(None).descendant().of_type::<Class1>()));
}

#[test]
#[should_panic(expected = "ControlTheme style may not directly contain a child or descendent selector.")]
fn style_with_non_template_child_template_selector_cannot_be_added_to_children() {
    let target = ControlTheme::for_type::<Class1>();
    target
        .children()
        .add(Style::with_selector(Selectors::nesting(None).child().template().of_type::<Class1>()));
}

#[test]
#[should_panic(expected = "ControlTemplate styles cannot contain multiple template selectors.")]
fn style_with_double_template_selector_cannot_be_added_to_children() {
    let target = ControlTheme::for_type::<Class1>();
    target.children().add(Style::with_selector(
        Selectors::nesting(None).template().of_type::<Class3>().template().of_type::<Class1>(),
    ));
}

#[test]
fn style_with_template_selector_can_be_added_to_control_theme_children() {
    let target = ControlTheme::for_type::<Class1>();
    target.children().add(Style::with_selector(Selectors::nesting(None).template().of_type::<Class3>()));
    assert_eq!(target.children().count(), 1);
    assert_eq!(target.to_display_string(), "Class1");
}

// --- Setter ------------------------------------------------------------------

#[test]
fn setter_should_apply_binding_to_property() {
    let subject = LightweightSubject::<BoxedValue>::new();
    let style = Style::with_selector(Selectors::of_type::<Class1>());
    style.add_setter(Setter::new_binding(Class1::foo_property(), Rc::new(subject.clone())));
    let target = Class1::new();

    try_attach(&style, &target, None);
    assert_eq!(target.foo(), "foodefault");

    subject.on_next(boxed("foo".to_string()));
    assert_eq!(target.foo(), "foo");
}

#[test]
fn setter_should_handle_binding_producing_unset_value() {
    let style = Style::with_selector(Selectors::of_type::<Class1>());
    style.add_setter(Setter::new_binding(
        Class1::foo_property(),
        Observable::single_value(FerroProperty::unset_value()),
    ));
    let target = Class1::new();

    try_attach(&style, &target, None);

    assert_eq!(target.foo(), "foodefault");
}

#[test]
fn can_set_direct_property_in_style_without_activator() {
    let target = Class1::new();
    let style = Style::with_selector(Selectors::of_type::<Class1>());
    style.add_setter(Setter::new_untyped(Class1::direct_property(), boxed("foo".to_string())));

    try_attach(&style, &target, None);

    assert_eq!(target.direct(), "foo");
}

#[test]
fn can_set_direct_property_binding_in_style_without_activator() {
    let target = Class1::new();
    let (source, _) = source("foo");
    let style = Style::with_selector(Selectors::of_type::<Class1>());
    style.add_setter(Setter::new_binding(Class1::direct_property(), source));

    try_attach(&style, &target, None);

    assert_eq!(target.direct(), "foo");
}

#[test]
#[should_panic(expected = "Cannot set direct property 'Direct' in 'Class1.foo' because the style has an activator.")]
fn cannot_set_direct_property_binding_in_style_with_activator() {
    let target = Class1::new();
    let (source, _) = source("foo");
    let style = Style::with_selector(Selectors::of_type::<Class1>().class("foo"));
    style.add_setter(Setter::new_binding(Class1::direct_property(), source));

    try_attach(&style, &target, None);
}

#[test]
#[should_panic(expected = "Cannot set direct property 'Direct' in 'Class1.foo' because the style has an activator.")]
fn cannot_set_direct_property_in_style_with_activator() {
    let target = Class1::new();
    let style = Style::with_selector(Selectors::of_type::<Class1>().class("foo"));
    style.add_setter(Setter::new_untyped(Class1::direct_property(), boxed("foo".to_string())));

    try_attach(&style, &target, None);
}

#[test]
fn setter_should_apply_value_without_activator_with_style_priority() {
    let style = foo_style(Selectors::of_type::<Class1>(), "Foo");
    let target = Class1::new();
    let priority = Rc::new(Cell::new(BindingPriority::Unset));
    let p = priority.clone();
    target.property_changed(move |e| p.set(e.priority())).detach();

    try_attach(&style, &target, None);

    assert_eq!(target.foo(), "Foo");
    assert_eq!(priority.get(), BindingPriority::Style);
}

#[test]
fn setter_should_apply_value_with_activator_with_style_trigger_priority() {
    let style = foo_style(Selectors::of_type::<Class1>().class("foo"), "Foo");
    let target = Class1::new();
    target.classes().add("foo");
    let priority = Rc::new(Cell::new(BindingPriority::Unset));
    let p = priority.clone();
    target.property_changed(move |e| p.set(e.priority())).detach();

    try_attach(&style, &target, None);

    assert_eq!(target.foo(), "Foo");
    assert_eq!(priority.get(), BindingPriority::StyleTrigger);
}

#[test]
fn setter_should_apply_binding_without_activator_with_style_priority() {
    let (source, _) = source("Foo");
    let style = Style::with_selector(Selectors::of_type::<Class1>());
    style.add_setter(Setter::new_binding(Class1::foo_property(), source));
    let target = Class1::new();
    let priority = Rc::new(Cell::new(BindingPriority::Unset));
    let p = priority.clone();
    target.property_changed(move |e| p.set(e.priority())).detach();

    try_attach(&style, &target, None);

    assert_eq!(target.foo(), "Foo");
    assert_eq!(priority.get(), BindingPriority::Style);
}

#[test]
fn setter_should_apply_binding_with_activator_with_style_trigger_priority() {
    let (source, _) = source("Foo");
    let style = Style::with_selector(Selectors::of_type::<Class1>().class("foo"));
    style.add_setter(Setter::new_binding(Class1::foo_property(), source));
    let target = Class1::new();
    target.classes().add("foo");
    let priority = Rc::new(Cell::new(BindingPriority::Unset));
    let p = priority.clone();
    target.property_changed(move |e| p.set(e.priority())).detach();

    try_attach(&style, &target, None);

    assert_eq!(target.foo(), "Foo");
    assert_eq!(priority.get(), BindingPriority::StyleTrigger);
}

#[test]
fn non_active_styled_property_binding_should_be_unsubscribed() {
    let (source, subscriptions) = source("Foo");
    let style = Style::with_selector(Selectors::of_type::<Class1>().class("foo"));
    style.add_setter(Setter::new_binding(Class1::foo_property(), source));
    let target = Class1::new();

    try_attach(&style, &target, None);
    assert_eq!(subscriptions.get(), 0);

    target.classes().add("foo");
    assert_eq!(subscriptions.get(), 1);
    assert_eq!(target.foo(), "Foo");

    target.classes().remove("foo");
    assert_eq!(subscriptions.get(), 0);
    assert_eq!(target.foo(), "foodefault");
}

#[test]
#[should_panic(expected = "is not a valid value for property 'Foo'")]
fn setter_value_of_wrong_type_is_rejected() {
    let style = Style::with_selector(Selectors::of_type::<Class1>());
    style.add_setter(Setter::new_untyped(Class1::foo_property(), boxed(1)));
    try_attach(&style, &Class1::new(), None);
}

/// A setter without a value sets null on a property whose type admits it
/// (a reference or nullable type in the managed original).
#[test]
fn setter_with_null_value_sets_null_on_a_nullable_property() {
    let target = Class1::new();
    target.set_value(Class1::child_property(), Some(Class1::new()));
    let style = Style::with_selector(Selectors::of_type::<Class1>());
    let setter = Setter::empty();
    setter.set_property(Some(Class1::child_property().as_property()));
    style.add_setter(setter);

    try_attach(&style, &target, None);
    // The local value still wins; clearing it shows the style's null.
    target.clear_value(Class1::child_property());
    assert!(target.get_value(Class1::child_property()).is_none());
}

/// Null is not a value of a non-nullable value type.
#[test]
#[should_panic(expected = "Setter value '(null)' is not a valid value for property 'Double'")]
fn setter_with_null_value_is_rejected_for_a_value_type() {
    let style = Style::with_selector(Selectors::of_type::<Class1>());
    let setter = Setter::empty();
    setter.set_property(Some(Class1::double_property().as_property()));
    style.add_setter(setter);
    try_attach(&style, &Class1::new(), None);
}

#[test]
#[should_panic(expected = "Setter.Property must be set.")]
fn setter_without_property_is_rejected() {
    let style = Style::with_selector(Selectors::of_type::<Class1>());
    style.add_setter(Setter::empty());
    try_attach(&style, &Class1::new(), None);
}

#[test]
fn setter_display_string() {
    assert!(foo_setter("x").to_string().starts_with("Setter: Foo = "));
}

// --- ControlTheme application --------------------------------------------------

fn theme(value: &str) -> Ref<ControlTheme> {
    ControlTheme::with_setters(Class1::TYPE, [foo_setter(value)])
}

#[test]
fn theme_is_applied_when_attached_to_logical_tree() {
    let target = Class1::new();
    target.set_theme(theme("theme"));
    assert_eq!(target.foo(), "foodefault");

    let _root = TestRoot::with_child(&target);

    assert_eq!(target.foo(), "theme");
}

#[test]
fn theme_is_applied_to_derived_class_when_attached_to_logical_tree() {
    let target = Class2::new();
    target.set_theme(theme("theme"));

    let _root = TestRoot::with_child(&target);

    assert_eq!(target.foo(), "theme");
}

#[test]
fn theme_is_detached_when_theme_property_cleared() {
    let target = Class1::new();
    target.set_theme(theme("theme"));
    let _root = TestRoot::with_child(&target);
    assert_eq!(target.foo(), "theme");

    target.set_theme(None);

    assert_eq!(target.foo(), "foodefault");
}

#[test]
fn setting_explicit_theme_detaches_default_theme() {
    let target = Class1::new();
    let root = TestRoot::new();
    root.resources().add(Class1::TYPE, Some(boxed(theme("implicit"))));
    set_child(&root, &target);
    assert_eq!(target.foo(), "implicit");

    target.set_theme(theme("explicit"));
    target.apply_styling();

    assert_eq!(target.foo(), "explicit");
}

#[test]
fn unrelated_styles_are_not_detached_when_theme_property_cleared() {
    let target = Class1::new();
    target.set_theme(theme("theme"));
    let root = TestRoot::new();
    root.styles().add(Style::with_setters(
        Selectors::of_type::<Class1>(),
        [Setter::new(Class1::double_property(), 4.0)],
    ));
    set_child(&root, &target);
    assert_eq!(target.double(), 4.0);

    target.set_theme(None);

    assert_eq!(target.double(), 4.0);
    assert_eq!(target.foo(), "foodefault");
}

#[test]
fn theme_is_applied_on_layout_after_theme_property_changes() {
    let target = Class1::new();
    let root = TestRoot::with_child(&target);
    assert_eq!(target.foo(), "foodefault");

    target.set_theme(theme("theme"));
    assert_eq!(target.foo(), "foodefault");

    root.measure(Size::INFINITY);
    assert_eq!(target.foo(), "theme");
}

#[test]
fn based_on_theme_is_applied_when_attached_to_logical_tree() {
    let base = ControlTheme::with_setters(Class1::TYPE, [Setter::new(Class1::double_property(), 7.0)]);
    let derived = theme("derived");
    derived.set_based_on(Some(base));
    let target = Class1::new();
    target.set_theme(derived);

    let _root = TestRoot::with_child(&target);

    assert_eq!(target.foo(), "derived");
    assert_eq!(target.double(), 7.0);
}

#[test]
fn theme_has_lower_priority_than_style() {
    let target = Class1::new();
    target.set_theme(theme("theme"));
    let root = TestRoot::new();
    root.styles().add(foo_style(Selectors::of_type::<Class1>(), "style"));

    set_child(&root, &target);

    assert_eq!(target.foo(), "style");
}

#[test]
fn theme_has_lower_priority_than_style_after_change() {
    let target = Class1::new();
    target.set_theme(theme("theme"));
    let root = TestRoot::new();
    root.styles().add(foo_style(Selectors::of_type::<Class1>(), "style"));
    set_child(&root, &target);

    target.set_theme(theme("other"));
    target.apply_styling();

    assert_eq!(target.foo(), "style");
}

#[test]
fn nested_style_of_theme_is_applied() {
    let control_theme = theme("theme");
    control_theme.children().add(Style::with_setters(
        Selectors::nesting(None).class("foo"),
        [foo_setter("nested")],
    ));
    let target = Class1::new();
    target.set_theme(control_theme);
    let _root = TestRoot::with_child(&target);
    assert_eq!(target.foo(), "theme");

    target.classes().add("foo");
    assert_eq!(target.foo(), "nested");
}

#[test]
fn implicit_theme_is_applied_when_attached_to_logical_tree() {
    let target = Class1::new();
    let root = TestRoot::new();
    root.resources().add(Class1::TYPE, Some(boxed(theme("implicit"))));

    set_child(&root, &target);

    assert_eq!(target.foo(), "implicit");
    assert!(target.get_effective_theme().is_some());
}

#[test]
fn implicit_theme_is_not_detached_when_removed_from_logical_tree() {
    let target = Class1::new();
    let root = TestRoot::new();
    root.resources().add(Class1::TYPE, Some(boxed(theme("implicit"))));
    set_child(&root, &target);

    remove_child(&root, &target);

    assert_eq!(target.foo(), "implicit");
}

#[test]
fn can_attach_then_reattach_to_same_logical_tree() {
    let target = Class1::new();
    let root = TestRoot::new();
    root.resources().add(Class1::TYPE, Some(boxed(theme("implicit"))));
    set_child(&root, &target);

    remove_child(&root, &target);
    set_child(&root, &target);

    assert_eq!(target.foo(), "implicit");
    assert_eq!(target.values().applied_styles(), 1);
}

#[test]
fn implicit_theme_is_reevaluated_when_removed_and_added_to_different_logical_tree() {
    let target = Class1::new();
    let root1 = TestRoot::new();
    root1.resources().add(Class1::TYPE, Some(boxed(theme("first"))));
    let root2 = TestRoot::new();
    root2.resources().add(Class1::TYPE, Some(boxed(theme("second"))));

    set_child(&root1, &target);
    assert_eq!(target.foo(), "first");

    remove_child(&root1, &target);
    set_child(&root2, &target);

    assert_eq!(target.foo(), "second");
}

/// The implicit theme an element found is kept while the element stays in
/// its logical tree and is looked up again when the element enters a tree:
/// a theme that replaced it in the resources meanwhile is the one applied
/// then, and the first one is detached.
#[test]
fn implicit_theme_replaced_in_the_resources_is_applied_when_reattached_to_the_same_logical_tree() {
    let target = Class1::new();
    let root = TestRoot::new();
    root.resources().add(Class1::TYPE, Some(boxed(theme("first"))));
    set_child(&root, &target);
    assert_eq!(target.foo(), "first");

    root.resources().set(Class1::TYPE, Some(boxed(theme("second"))));
    assert_eq!(target.foo(), "first");

    remove_child(&root, &target);
    set_child(&root, &target);

    assert_eq!(target.foo(), "second");
    assert_eq!(target.values().applied_styles(), 1);
}

/// An element that found no implicit theme looks for one again when it
/// enters a logical tree: a theme added to the resources meanwhile is found.
#[test]
fn implicit_theme_added_to_the_resources_is_applied_when_reattached() {
    let target = Class1::new();
    let root = TestRoot::new();
    set_child(&root, &target);
    assert_eq!(target.foo(), "foodefault");
    assert!(target.get_effective_theme().is_none());

    root.resources().add(Class1::TYPE, Some(boxed(theme("implicit"))));
    remove_child(&root, &target);
    set_child(&root, &target);

    assert_eq!(target.foo(), "implicit");
    assert!(target.get_effective_theme().is_some());
}

/// An implicit theme that was removed from the resources is detached when
/// the element enters a logical tree again.
#[test]
fn implicit_theme_removed_from_the_resources_is_detached_when_reattached() {
    let target = Class1::new();
    let root = TestRoot::new();
    root.resources().add(Class1::TYPE, Some(boxed(theme("implicit"))));
    set_child(&root, &target);
    assert_eq!(target.foo(), "implicit");

    assert!(root.resources().remove(&ResourceKey::Type(Class1::TYPE)));
    remove_child(&root, &target);
    assert_eq!(target.foo(), "implicit");
    set_child(&root, &target);

    assert_eq!(target.foo(), "foodefault");
    assert!(target.get_effective_theme().is_none());
    assert_eq!(target.values().applied_styles(), 0);
}

/// The implicit theme is the one of the nearest host on the way up from
/// where the element is: an element moved to another parent of the same
/// logical tree gets the theme visible from there, and a theme added
/// afterwards to a host that had no resources is found from then on.
#[test]
fn implicit_theme_is_reevaluated_when_moved_between_hosts_of_the_same_logical_tree() {
    let root = TestRoot::new();
    root.resources().add(Class1::TYPE, Some(boxed(theme("root"))));
    let first = TestPanel::new();
    first.resources().add(Class1::TYPE, Some(boxed(theme("first"))));
    let second = TestPanel::new();
    set_child(&root, &first);
    set_child(&root, &second);
    let target = Class1::new();

    set_child(&first, &target);
    assert_eq!(target.foo(), "first");

    remove_child(&first, &target);
    set_child(&second, &target);
    assert_eq!(target.foo(), "root");

    second.resources().add(Class1::TYPE, Some(boxed(theme("second"))));
    remove_child(&second, &target);
    set_child(&second, &target);
    assert_eq!(target.foo(), "second");
    assert_eq!(target.values().applied_styles(), 1);
}

#[test]
fn templated_parent_theme_is_applied_to_template_children() {
    let control_theme = ControlTheme::for_type::<Class1>();
    control_theme.add_setter(foo_setter("parent"));
    control_theme.children().add(Style::with_setters(
        Selectors::nesting(None).template().of_type::<Class3>(),
        [Setter::new(Visual::opacity_property(), 0.5)],
    ));

    let templated_parent = Class1::new();
    templated_parent.set_theme(control_theme);
    let part = Class3::new();
    part.set_templated_parent(templated_parent.clone().upcast::<FerroObject>());
    set_child(&templated_parent, &part);

    let _root = TestRoot::with_child(&templated_parent);

    assert_eq!(templated_parent.foo(), "parent");
    assert_eq!(part.opacity(), 0.5);

    // Clearing the theme of the templated parent detaches the theme from the
    // parts of its template.
    templated_parent.set_theme(None);
    part.on_templated_parent_control_theme_changed();
    assert_eq!(templated_parent.foo(), "foodefault");
    assert_eq!(part.opacity(), 1.0);
}

#[test]
fn the_setters_of_a_templated_parent_theme_stay_off_a_template_child_of_its_target_type() {
    let control_theme = ControlTheme::for_type::<Class1>();
    control_theme.add_setter(foo_setter("parent"));

    let templated_parent = Class1::new();
    templated_parent.set_theme(control_theme);
    let part = Class1::new();
    part.set_templated_parent(templated_parent.clone().upcast::<FerroObject>());
    set_child(&templated_parent, &part);

    let _root = TestRoot::with_child(&templated_parent);

    assert_eq!(templated_parent.foo(), "parent");
    assert_eq!(part.foo(), "foodefault");
}

#[test]
fn primary_theme_is_not_detached_from_template_controls_when_templated_parent_theme_cleared() {
    let parent_theme = ControlTheme::for_type::<Class1>();
    parent_theme.children().add(Style::with_setters(
        Selectors::nesting(None).template().of_type::<Class3>(),
        [Setter::new(Visual::opacity_property(), 0.5)],
    ));
    let part_theme = ControlTheme::with_setters(Class3::TYPE, [Setter::new(Visual::z_index_property(), 3)]);

    let templated_parent = Class1::new();
    templated_parent.set_theme(parent_theme);
    let part = Class3::new();
    part.set_theme(part_theme);
    part.set_templated_parent(templated_parent.clone().upcast::<FerroObject>());
    set_child(&templated_parent, &part);
    let _root = TestRoot::with_child(&templated_parent);

    assert_eq!(part.opacity(), 0.5);
    assert_eq!(part.z_index(), 3);

    templated_parent.set_theme(None);
    part.on_templated_parent_control_theme_changed();

    assert_eq!(part.opacity(), 1.0);
    assert_eq!(part.z_index(), 3);

    // And the templated parent theme is kept when the primary theme is
    // cleared.
    templated_parent.set_theme(ControlTheme::for_type::<Class1>());
    part.set_theme(None);
    assert_eq!(part.z_index(), 0);
}

#[test]
fn theme_can_be_changed_by_style_class() {
    let target = Class1::new();
    let root = TestRoot::new();
    root.styles().add(Style::with_setters(
        Selectors::of_type::<Class1>().class("bar"),
        [Setter::new(StyledElement::theme_property(), Some(theme("bar-theme")))],
    ));
    target.set_value_with_priority(StyledElement::theme_property(), Some(theme("base")), BindingPriority::Style);
    set_child(&root, &target);
    assert_eq!(target.foo(), "base");

    target.classes().add("bar");
    target.apply_styling();
    assert_eq!(target.foo(), "bar-theme");

    target.classes().remove("bar");
    target.apply_styling();
    assert_eq!(target.foo(), "base");
}

#[test]
#[should_panic(expected = "ControlTheme has no TargetType.")]
fn theme_without_target_type_is_rejected() {
    let target = Class1::new();
    let control_theme = ControlTheme::new();
    control_theme.add_setter(foo_setter("x"));
    target.set_theme(control_theme);
    let _root = TestRoot::with_child(&target);
}

#[test]
fn begin_init_defers_styling_until_end_init() {
    let root = TestRoot::new();
    root.styles().add(foo_style(Selectors::of_type::<Class1>(), "Foo"));
    let target = Class1::new();
    target.begin_init();
    set_child(&root, &target);
    assert_eq!(target.foo(), "foodefault");

    target.end_init();
    assert_eq!(target.foo(), "Foo");
}

#[test]
fn style_instances_use_the_frame_type_of_their_source() {
    use_new_engine(false);
    let target = Class1::new();
    target.set_theme(theme("theme"));
    let root = TestRoot::new();
    root.styles().add(foo_style(Selectors::of_type::<Class1>(), "style"));
    set_child(&root, &target);

    let frames = target.values().frames();
    assert_eq!(frames.len(), 2);
    assert!(frames[0].base().frame_priority().is_type(FrameType::Theme));
    assert!(frames[1].base().frame_priority().is_type(FrameType::Style));
}

// --- lifetime ------------------------------------------------------------------

#[test]
fn styled_tree_is_released_when_dropped() {
    let root = TestRoot::new();
    let style = foo_style(Selectors::of_type::<Class1>().class("foo"), "Foo");
    style.resources().add_value("res", 1);
    root.styles().add(&style);
    root.styles().add(foo_style(Selectors::of_type::<Class1>(), "Plain"));
    root.styles().add(foo_style(Selectors::of_type::<TestPanel>().child().nth_child(2, 0), "Even"));
    root.styles().add(foo_style(
        Selectors::of_type::<Class1>().property_equals(Class1::double_property(), 1.0),
        "One",
    ));
    root.resources().add_value("foo", "bar".to_string());

    let panel = TestPanel::new();
    set_child(&root, &panel);
    let target = Class1::new();
    target.set_theme(theme("theme"));
    panel.add_child(&target);
    panel.add_child(&Class1::new());
    target.classes().add("foo");
    assert_eq!(target.foo(), "Foo");

    let weak_root = root.downgrade();
    let weak_panel = panel.downgrade();
    let weak_target = target.downgrade();
    let weak_style = style.downgrade();
    drop((root, panel, target, style));

    assert!(weak_root.upgrade().is_none());
    assert!(weak_panel.upgrade().is_none());
    assert!(weak_target.upgrade().is_none());
    assert!(weak_style.upgrade().is_none());
}

#[test]
fn chaining_class_extends_the_preceding_type_selector() {
    let selector = Selectors::of_type::<Class1>();
    let with_class = selector.clone().class("foo").name("bar");
    // A type selector followed by classes and a name is a single selector.
    assert_eq!(selector.to_string(), "Class1#bar.foo");
    assert_eq!(with_class.to_string(), "Class1#bar.foo");
}

/// The styling parent of an element is its inheritance parent when that is a
/// styled element (the same object), and nothing when the element has no
/// inheritance parent or one that is not a styled element.
#[test]
fn styling_parent_is_the_inheritance_parent_when_it_is_a_styled_element() {
    let target = Class1::new();
    assert!(target.styling_parent().is_none());

    let parent = Class3::new();
    target.set_inheritance_parent(&parent);
    let host = target.styling_parent().expect("a styling parent");
    assert!(host.as_element().is_some_and(|element| element.ptr_eq(&parent)));
    drop(host);

    let not_an_element = Style::new();
    target.set_inheritance_parent(&not_an_element);
    assert!(target.styling_parent().is_none());
    assert!(target.inheritance_parent().is_some_and(|p| p.ptr_eq(&not_an_element)));

    target.set_inheritance_parent(None);
    assert!(target.styling_parent().is_none());
}

// --- What the instances of a style have in common -------------------------------

fn entries_of(target: &Class1) -> Vec<Rc<dyn crate::property_store::IValueEntry>> {
    style_instances(target).iter().flat_map(|frame| (0..frame.base().entry_count()).map(|at| frame.base().get_entry(at))).collect()
}

#[test]
fn instances_with_an_activator_share_plain_setters_but_not_whether_they_are_active() {
    use_new_engine(false);
    let root = TestRoot::new();
    root.styles().add(foo_style(Selectors::of_type::<Class1>().class("on"), "Foo"));
    let (one, two) = (Class1::new(), Class1::new());
    let panel = TestPanel::new();
    set_child(&root, &panel);
    panel.add_child(&one);
    panel.add_child(&two);

    one.classes().add("on");
    assert_eq!((one.foo().as_str(), two.foo().as_str()), ("Foo", "foodefault"));
    assert!(Rc::ptr_eq(&entries_of(&one)[0], &entries_of(&two)[0]));
    assert!(!Rc::ptr_eq(&style_instances(&one)[0], &style_instances(&two)[0]));

    two.classes().add("on");
    one.classes().remove("on");
    assert_eq!((one.foo().as_str(), two.foo().as_str()), ("foodefault", "Foo"));
}

#[test]
fn a_style_with_a_binding_shares_the_plain_setters_beside_it() {
    let (bound, subscriptions) = source("Bound");
    let style = Style::with_selector(Selectors::of_type::<Class1>());
    style.add_setter(Setter::new_binding(Class1::foo_property(), bound));
    style.add_setter(Setter::new(Class1::double_property(), 5.0));
    let (one, two) = (Class1::new(), Class1::new());
    for target in [&one, &two] {
        style.try_attach(target, None, FrameType::Style);
        assert_eq!((target.foo().as_str(), target.double()), ("Bound", 5.0));
    }
    let shared = |target: &Class1| entries_of(target).into_iter().find(|entry| entry.property() == Class1::double_property().as_property()).unwrap();
    assert!(Rc::ptr_eq(&shared(&one), &shared(&two)));
    assert_eq!(subscriptions.get(), 2);
}

/// A setter that is given another value: the next element gets it, and one that has the style when it looks again.
#[test]
fn a_setter_with_another_value_gives_it_to_the_next_element() {
    for shares in [false, true] {
        use_new_engine(shares);
        let (always, by_class) = (foo_setter("one"), Setter::new(Class1::double_property(), 1.0));
        let root = TestRoot::new();
        root.styles().add(Style::with_setters(Selectors::of_type::<Class1>(), [always.clone()]));
        root.styles().add(Style::with_setters(Selectors::of_type::<Class1>().class("on"), [by_class.clone()]));
        let (first, second) = (Class1::new(), Class1::new());
        first.classes().add("on");
        second.classes().add("on");
        set_child(&root, &first);
        assert_eq!((first.foo().as_str(), first.double()), ("one", 1.0));

        always.set_value(Some(SetterValue::Value(boxed("two".to_string()))));
        by_class.set_value(Some(SetterValue::Value(boxed(2.0))));
        assert_eq!((first.foo().as_str(), first.double()), ("one", 1.0), "nothing looked again");
        set_child(&root, &second);
        assert_eq!((second.foo().as_str(), second.double()), ("two", 2.0));

        first.classes().remove("on");
        assert_eq!((first.foo().as_str(), first.double()), ("one", 0.0));
        first.classes().add("on");
        assert_eq!((first.foo().as_str(), first.double()), ("one", 2.0));
    }
}

/// A style whose setters come from a source is given others while an element has the first.
#[test]
fn a_style_with_other_setters_gives_them_to_the_next_element() {
    for shares in [false, true] {
        use_new_engine(shares);
        for selector in [Selectors::of_type::<Class1>(), Selectors::of_type::<Class1>().class("on")] {
            let style = Style::with_setters(selector, Vec::new());
            let gives = |value: &'static str| {
                style.clear_setters();
                style.set_setters_source(Rc::new(move |style| style.add_setter(foo_setter(value))));
            };
            gives("one");
            let root = TestRoot::new();
            root.styles().add(style.clone());
            let (first, second) = (Class1::new(), Class1::new());
            first.classes().add("on");
            second.classes().add("on");
            set_child(&root, &first);
            assert_eq!(first.foo().as_str(), "one");
            gives("two");
            assert_eq!(first.foo().as_str(), "one");
            set_child(&root, &second);
            assert_eq!(second.foo().as_str(), "two");
        }
    }
}

/// A style without setters, and what gives it the first one.
type Late = (Ref<Style>, Box<dyn Fn()>);

fn first_setter_of_its_own() -> Late {
    let style = Style::with_selector(Selectors::of_type::<Class1>());
    (style.clone(), Box::new(move || style.add_setter(foo_setter("Late"))))
}

/// The setters are in another language: a style is asked for them once, and tells of a change when it was asked.
#[cfg(feature = "language-binding")]
fn first_setter_of_a_source() -> Late {
    crate::ferro_thread_local!(static HAS_ANY: Cell<bool> = const { Cell::new(false) });
    fn connect(style: &StyleBase, was_asked: &Rc<Cell<bool>>) {
        let was_asked = was_asked.clone();
        let source = move |style: &StyleBase| {
            was_asked.set(true);
            if HAS_ANY.get() {
                style.add_setter(foo_setter("Late"));
            }
        };
        style.set_known_setters_source(Rc::new(source), |_| HAS_ANY.get());
    }
    HAS_ANY.set(false);
    let (style, was_asked) = (Style::with_selector(Selectors::of_type::<Class1>()), Rc::new(Cell::new(false)));
    connect(&style, &was_asked);
    let give = {
        let style = style.clone();
        move || {
            HAS_ANY.set(true);
            if was_asked.replace(false) {
                style.clear_setters();
                style.clear_animations();
                connect(&style, &was_asked);
            }
        }
    };
    (style, Box::new(give))
}

/// A style that is in a tree gets its first setter. The list of setters tells no element, so each keeps what it has and gets the value when it looks for its
/// styles the next time: one that looked before the style came, one that came after it, and a new one at once.
#[test]
fn a_first_setter_that_comes_later_is_for_who_looks_from_then_on() {
    let kinds: &[fn() -> Late] = &[
        first_setter_of_its_own,
        #[cfg(feature = "language-binding")]
        first_setter_of_a_source,
    ];
    for (at, kind) in kinds.iter().enumerate() {
        for (shares, one_comes_between) in [(false, false), (false, true), (true, false), (true, true)] {
            use_new_engine(shares);
            let (root, panel) = (TestRoot::new(), TestPanel::new());
            set_child(&root, &panel);
            let come = || {
                let one = Class1::new();
                panel.add_child(&one);
                one
            };
            let all = |elements: &[Ref<Class1>], value: &str, when: &str| {
                for (place, one) in elements.iter().enumerate() {
                    one.apply_styling();
                    assert_eq!(one.foo(), value, "{when}, element {place}, kind {at}, shares {shares}, one between {one_comes_between}");
                }
            };
            root.styles().add(foo_style(Selectors::of_type::<Class1>(), "Foo"));
            let mut elements = vec![come()];
            let (style, give) = kind();
            root.styles().add(style);
            if one_comes_between {
                elements.push(come());
            }
            all(&elements, "Foo", "without a setter");
            give();
            all(&elements, "Foo", "with the setter");
            elements.push(come());
            all(&elements[elements.len() - 1..], "Late", "a new one");
            // They look again for another style, which none of them has.
            root.styles().add(foo_style(Selectors::of_type::<Class1>().class("nobody"), "Nobody"));
            all(&elements, "Late", "after another look");
            root.styles().remove_at(1);
            all(&elements, "Foo", "without the style");
        }
    }
}

#[test]
fn a_setter_that_becomes_a_binding_is_instanced_for_each_element() {
    let setter = foo_setter("Plain");
    let style = Style::with_setters(Selectors::of_type::<Class1>().class("on"), [setter.clone()]);
    let attach = || {
        let target = Class1::new();
        target.classes().add("on");
        style.try_attach(&target, None, FrameType::Style);
        target
    };
    assert_eq!(attach().foo(), "Plain");
    let (bound, subscriptions) = source("Bound");
    setter.set_value(Some(SetterValue::Binding(bound)));
    let target = attach();
    assert_eq!((target.foo().as_str(), subscriptions.get()), ("Bound", 1));
}

/// A source may give a value and end, or end without one, while the setter is asked for it: what the element has then is what an instance of the style gives it,
/// at first, with a class that comes, and with one that goes.
#[test]
fn a_source_that_ends_while_it_is_asked_gives_what_an_instance_gives() {
    let ends = || Observable::return_(boxed("Ended".to_string()));
    let empty = || Observable::create::<BoxedValue>(|observer| {
        observer.on_completed();
        Disposable::empty()
    });
    let stays = || Observable::single_value(boxed("Stays".to_string()));
    let sources: [fn() -> Rc<dyn IObservable<BoxedValue>>; 3] = [ends, empty, stays];
    let run = |shares: bool| {
        use_new_engine(shares);
        let mut seen = Vec::new();
        for (source, has_weaker) in sources.iter().flat_map(|source| [(source, false), (source, true)]) {
            for with_class in [false, true] {
                let root = TestRoot::new();
                if has_weaker {
                    root.styles().add(Style::with_setters(Selectors::of_type::<Class1>(), [foo_setter("Weaker")]));
                }
                let of = Selectors::of_type::<Class1>();
                let setter = Setter::new_binding(Class1::foo_property().as_property(), source());
                root.styles().add(Style::with_setters(if with_class { of.class("on") } else { of }, [setter]));
                let element = Class1::new();
                let told = Rc::new(RefCell::new(Vec::new()));
                let to = told.clone();
                let _listener = element.property_changed_for(Class1::foo_property().id(), move |change| {
                    let change = change.to_owned_args();
                    let text = |value: Option<BoxedValue>| value.and_then(|value| value.downcast_ref::<String>().cloned());
                    to.borrow_mut().push((text(change.old_value()), text(change.new_value())));
                });
                set_child(&root, &element);
                let mut values = vec![element.foo()];
                for _ in 0..2 {
                    element.classes().add("on");
                    values.push(element.foo());
                    element.classes().remove("on");
                    values.push(element.foo());
                }
                seen.push((values, std::mem::take(&mut *told.borrow_mut())));
            }
        }
        seen
    };
    let reference = run(false);
    assert_eq!(run(true), reference);
}

/// The sources of a rule tell their values by themselves: where one of them ends, the others go on, whichever it is and whenever it does. An instance of the
/// style gives the same, but for a source that had ended before the element asked for it: there the instance does not ask the next one.
#[test]
fn a_source_that_ends_leaves_the_others_of_its_rule() {
    let properties = || [Class1::double_property(), Layoutable::width_property(), Layoutable::height_property()];
    // What the properties are after each of three sources gave a value, and which of the sources are listened to then.
    type Seen = ([[f64; 3]; 3], [bool; 3]);
    let run = |shares: bool, ends: usize, when: usize| -> (Vec<Seen>, Vec<Seen>) {
        use_new_engine(shares);
        let sources: [LightweightSubject<BoxedValue>; 3] = std::array::from_fn(|_| LightweightSubject::new());
        let root = TestRoot::new();
        root.styles().add(Style::with_setters(Selectors::of_type::<Class1>(), properties().map(|property| Setter::new(property, 0.5))));
        let setters: [_; 3] = std::array::from_fn(|at| Setter::new_binding(properties()[at].as_property(), Rc::new(sources[at].clone())));
        root.styles().add(Style::with_setters(Selectors::of_type::<Class1>().class("on"), setters));
        let element = Class1::new();
        set_child(&root, &element);
        let next = Cell::new(0.0);
        let step = |at: usize| {
            if at == when {
                sources[ends].on_completed();
            }
            let values = sources.each_ref().map(|source| {
                next.set(next.get() + 1.0);
                source.on_next(boxed(next.get()));
                // No width is not a number, which equals nothing.
                properties().map(|property| Some(element.get_value(property)).filter(|value| !value.is_nan()).unwrap_or(-1.0))
            });
            (values, sources.each_ref().map(LightweightSubject::has_observers))
        };
        let mut seen = vec![step(0)];
        for turn in 0..2 {
            element.classes().add("on");
            seen.extend([step(turn * 2 + 1), step(turn * 2 + 2)]);
            element.classes().remove("on");
            seen.push(step(9));
        }
        // The styles of an element that leaves the tree end, and those it gets when it comes back are made anew.
        element.classes().add("on");
        remove_child(&root, &element);
        seen.push(step(9));
        set_child(&root, &element);
        (seen, vec![step(9)])
    };
    for (ends, when) in (0..3).flat_map(|ends| (0..4).map(move |when| (ends, when))) {
        let (seen, last) = run(true, ends, when);
        // One that ended before anybody asked for it.
        let anew = if when == 0 { &seen[1..3] } else { &[] };
        for (values, listened) in anew.iter().chain(&last) {
            assert_eq!(*listened, std::array::from_fn(|at| at != ends), "{ends} {when}");
            let of = |at: usize| if at == ends { 0.5 } else { values[at][at] };
            assert_eq!(values[2], std::array::from_fn(of), "{ends} {when}");
            assert!((0..3).filter(|at| *at != ends).all(|at| values[at][at] >= 1.0), "{ends} {when}");
        }
        if when > 0 {
            assert_eq!(seen, run(false, ends, when).0, "{ends} {when}");
        }
    }
}

#[test]
fn setters_are_made_when_the_style_first_matches() {
    let made = Rc::new(Cell::new(0));
    let style = Style::with_selector(Selectors::of_type::<Class1>());
    let count = made.clone();
    style.set_setters_source(Rc::new(move |style| {
        count.set(count.get() + 1);
        style.add_setter(foo_setter("Late"));
    }));
    style.try_attach(&Class2::new(), None, FrameType::Style);
    assert_eq!(made.get(), 0);
    let target = Class1::new();
    style.try_attach(&target, None, FrameType::Style);
    style.try_attach(&Class1::new(), None, FrameType::Style);
    assert_eq!((target.foo().as_str(), made.get(), style.setters().count()), ("Late", 1, 1));
}

#[test]
fn a_property_test_runs_again_when_the_property_changes() {
    struct Long;
    impl PropertyTest for Long {
        fn is_match(&self, element: &StyledElement) -> bool {
            element.get_value(Class1::foo_property()).len() > 12
        }
        fn value_text(&self) -> String {
            "long".to_string()
        }
    }
    let selector = Selectors::property_test(Some(Selectors::of_type::<Class1>()), Class1::foo_property(), Rc::new(Long));
    assert_eq!(selector.to_string(), "Class1[Foo=long]");
    let style = Style::with_setters(selector, [Setter::new(Class1::double_property(), 7.0)]);
    let target = Class1::new();
    let before = target.double();
    style.try_attach(&target, None, FrameType::Style);
    assert_eq!(target.double(), before);
    target.set_foo("a text of more than twelve");
    assert_eq!(target.double(), 7.0);
    target.set_foo("short");
    assert_eq!(target.double(), before);
}

/// A value given at the priority of a style by code is not the theme's: it stays when the theme goes.
#[test]
fn a_value_given_at_the_priority_of_a_style_stays_when_the_theme_goes() {
    for priority in [BindingPriority::Style, BindingPriority::StyleTrigger, BindingPriority::Template] {
        for theme_sets_it in [true, false] {
            let target = Class1::new();
            let setters = if theme_sets_it { vec![foo_setter("theme")] } else { vec![Setter::new(Class1::double_property(), 5.0)] };
            target.set_theme(Some(ControlTheme::with_setters(Class1::TYPE, setters)));
            let _root = TestRoot::with_child(&target);
            let _held = target.set_value_with_priority(Class1::foo_property(), "given".to_string(), priority);
            target.set_theme(None);
            assert_eq!(target.foo(), "given", "{priority:?}, theme sets it: {theme_sets_it}");
        }
    }
}

/// The trace of a value names the style that gives it, also where the element shares the state of its rules: the source of
/// each rule is its style (the developer tools label it with the selector).
#[test]
fn the_trace_of_a_value_names_the_style_that_gives_it() {
    for shares in [false, true] {
        crate::styling::testing::use_new_engine(shares);
        let target = Class1::new();
        target.classes().add("account");
        target.classes().add("priority");
        let root = TestRoot::new();
        let plain = foo_style(Selectors::of_type::<Class1>(), "plain");
        let account = foo_style(Selectors::of_type::<Class1>().class("account"), "account");
        let priority = foo_style(Selectors::of_type::<Class1>().class("priority"), "priority");
        root.styles().add(&plain);
        root.styles().add(&account);
        root.styles().add(&priority);
        set_child(&root, &target);
        assert_eq!(target.foo(), "priority");
        let trace = crate::diagnostics::PropertyValueTrace::read(&target, Class1::foo_property().as_property());
        let effective: Vec<_> = trace.contributors.iter().filter(|row| row.state == crate::diagnostics::ValueContributorState::Effective).collect();
        assert_eq!(effective.len(), 1, "shares: {shares}");
        let source = effective[0].source.as_ref().unwrap_or_else(|| panic!("shares {shares}: the effective row has its style: {:?} {:?}", effective[0].kind, effective[0].priority));
        let style = source.cast::<Style>().expect("a style");
        assert!(std::ptr::eq(&*style, &*priority), "shares: {shares}: the effective style is the last that matches");
    }
    crate::styling::testing::use_new_engine(true);
}

/// A value set by `set_current_value` keeps what it is when a style of the element turns and nothing gives its
/// property a value (a deviation: the original coerces the default over it at the end of each look), and the element
/// takes the shared changes of its styles, without a look.
#[test]
fn a_current_value_that_nothing_gives_is_kept_when_a_style_turns() {
    let clamped = StyledProperty::create(
        "ClampedCurrent",
        Class1::TYPE,
        Class1::TYPE,
        StyledPropertyMetadata::new(Some(0.0f64)).with_coerce(|_, value: f64| value.max(10.0)),
        false,
        None,
        None,
        false,
    );
    for shares in [false, true] {
        use_new_engine(shares);
        let target = Class1::new();
        let root = TestRoot::new();
        root.styles().add(foo_style(Selectors::of_type::<Class1>().class("on"), "on"));
        set_child(&root, &target);
        target.set_current_value(clamped, 50.0);
        assert_eq!(target.get_value(clamped), 50.0);
        crate::property_store::take_going_counts();
        target.classes().add("on");
        assert_eq!(target.foo(), "on");
        assert_eq!(target.get_value(clamped), 50.0, "shares {shares}: a style that turned keeps the current value");
        if shares {
            let counts = crate::property_store::take_going_counts();
            assert_eq!((counts[0], counts[2]), (1, 0), "shares: the element went by the edge: {counts:?}");
        }
        target.classes().remove("on");
        assert_eq!(target.foo(), "foodefault");
        assert_eq!(target.get_value(clamped), 50.0, "shares {shares}");
    }
    use_new_engine(true);
}

/// The rules of a kind of element are kept by what making them read of an element: a list that read a name and found
/// none is not the list of an element that has the name, whichever of the two comes first.
#[test]
fn an_element_with_a_name_does_not_get_the_rules_of_one_without() {
    for shares in [false, true] {
        use_new_engine(shares);
        for named_first in [false, true] {
            let root = TestRoot::new();
            root.styles().add(foo_style(Selectors::of_type::<Class1>().name("wanted"), "named"));
            for is_named in [named_first, !named_first, named_first] {
                let element = Class1::new();
                if is_named {
                    element.set_name(Some("wanted".to_string()));
                }
                set_child(&root, &element);
                let expected = if is_named { "named" } else { "foodefault" };
                assert_eq!(element.foo(), expected, "shares {shares}, named first {named_first}");
                remove_child(&root, &element);
            }
        }
    }
}

/// A rule that asks for a class above the element (`.top Class1`, `.top > Class1`) turns with the classes above, at every
/// element below, in the order the elements began to listen; an element without such an element above has no rule.
#[test]
fn a_rule_that_asks_for_a_class_above_turns_with_the_classes_above() {
    for shares in [false, true] {
        use_new_engine(shares);
        for is_child in [false, true] {
            let selector = if is_child {
                Selectors::of_type::<TestRoot>().class("top").child().of_type::<Class1>()
            } else {
                Selectors::of_type::<TestRoot>().class("top").descendant().of_type::<Class1>()
            };
            let root = TestRoot::new();
            root.styles().add(foo_style(selector, "below"));
            let first = Class1::new();
            let second = Class1::new();
            set_child(&root, &first);
            let told = Rc::new(RefCell::new(Vec::new()));
            for (name, element) in [("first", &first), ("second", &second)] {
                let told = told.clone();
                element
                    .property_changed(move |e| {
                        if std::ptr::eq(e.property(), Class1::foo_property().as_property()) {
                            told.borrow_mut().push(name);
                        }
                    })
                    .detach();
            }
            assert_eq!(first.foo(), "foodefault");
            root.classes().add("top");
            assert_eq!(first.foo(), "below", "shares {shares}, child {is_child}");
            root.classes().remove("top");
            assert_eq!(first.foo(), "foodefault");
            assert_eq!(*told.borrow(), ["first", "first"]);
            told.borrow_mut().clear();
            // A second element below listens after the first; both are told, the first first.
            if !is_child {
                set_child(&first, &second);
                root.classes().add("top");
                assert_eq!((first.foo(), second.foo()), ("below".to_string(), "below".to_string()));
                assert_eq!(*told.borrow(), ["first", "second"], "shares {shares}");
                root.classes().remove("top");
                assert_eq!(second.foo(), "foodefault");
            }
        }
    }
    use_new_engine(true);
}

/// The theme variant of an element comes from an ancestor, and nobody listens at the element: what a style gives it from the resources is that of the
/// other variant all the same. An element without such a value is not told.
#[test]
fn a_resource_of_a_style_follows_the_theme_variant_of_an_ancestor() {
    let variant = ThemeVariant::actual_theme_variant_property();
    let root = TestRoot::new();
    root.set_value(variant, Some(ThemeVariant::light()));
    for (of, value) in [(ThemeVariant::light(), 1.0), (ThemeVariant::dark(), 2.0)] {
        let themed = ResourceDictionary::new();
        themed.add_value("themed", value);
        root.resources().set_theme_dictionary(of, &themed);
    }
    let follows = Setter::new_binding_base(Class1::double_property(), Rc::new(ResourceBinding("themed")));
    root.styles().add(Style::with_setters(Selectors::of_type::<Class1>(), [follows]));
    let (panel, element) = (Class3::new(), Class1::new());
    set_child(&root, &panel);
    set_child(&panel, &element);
    assert_eq!(element.double(), 1.0);
    assert!(element.hears_inherited(variant.as_property()));
    assert!(!panel.hears_inherited(variant.as_property()));

    root.set_value(variant, Some(ThemeVariant::dark()));
    assert_eq!((element.actual_theme_variant(), element.double()), (Some(ThemeVariant::dark()), 2.0));
    root.set_value(variant, Some(ThemeVariant::light()));
    assert_eq!(element.double(), 1.0);
}
