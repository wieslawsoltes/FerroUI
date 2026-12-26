//! Tests for routed events and [`Interactive`].

use super::*;
use crate::input::{InputElement, KeyEventArgs, PointerEventArgs, PointerPressedEventArgs, TextInputEventArgs};
use crate::layout::LayoutableImpl;
use crate::reactive::ObservableExt;
use crate::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[repr(C)]
struct TestInteractive {
    base: Interactive,
    label: &'static str,
    class_handler_invoked: Cell<bool>,
}

ferro_class!(TestInteractive: Interactive);
ferro_impl_classes!(
    TestInteractive: FerroObjectImpl,
    StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl
);

impl TestInteractive {
    fn new(label: &'static str) -> Ref<Self> {
        instantiate(Self { base: Interactive::construct(), label, class_handler_invoked: Cell::new(false) })
    }

    fn with_children(label: &'static str, children: Vec<Ref<TestInteractive>>) -> Ref<Self> {
        let result = Self::new(label);
        result.set_children(children);
        result
    }

    fn set_children(&self, children: Vec<Ref<TestInteractive>>) {
        self.visual_children().clear();
        self.visual_children().add_range(children.into_iter().map(Ref::upcast::<Visual>));
    }

    fn class_handler(&self, _e: &RoutedEventArgs) {
        self.class_handler_invoked.set(true);
    }

    fn mark_event_as_handled(&self, e: &RoutedEventArgs) {
        e.set_handled(true);
    }
}

fn label_of(sender: &Interactive) -> &'static str {
    sender.downcast_ref::<TestInteractive>().expect("sender is a TestInteractive").label
}

type Handler = Rc<dyn Fn(&Interactive, &RoutedEventArgs)>;

fn untyped_event(strategies: RoutingStrategies) -> RoutedEvent {
    RoutedEvent::new_untyped::<RoutedEventArgs>("test", strategies, TestInteractive::TYPE)
}

/// Keeps the root of a test tree alive: parents are only weakly referenced
/// by their children.
struct Tree {
    _root: Ref<TestInteractive>,
    target: Ref<TestInteractive>,
}

impl std::ops::Deref for Tree {
    type Target = Ref<TestInteractive>;

    fn deref(&self) -> &Ref<TestInteractive> {
        &self.target
    }
}

/// Builds the tree `1 -> (2a, 2b -> 3)`, attaches `handler` to every
/// element and returns `2b`.
fn create_tree(
    ev: RoutedEvent,
    handler: Option<Handler>,
    handler_routes: RoutingStrategies,
    handled_events_too: bool,
) -> Tree {
    let target = TestInteractive::with_children("2b", vec![TestInteractive::new("3")]);
    let tree = TestInteractive::with_children("1", vec![TestInteractive::new("2a"), target.clone()]);

    if let Some(handler) = handler {
        for visual in tree.get_self_and_visual_descendants() {
            let i = visual.cast::<Interactive>().unwrap();
            let handler = handler.clone();
            i.add_handler_as::<RoutedEventArgs, _>(
                &ev,
                move |s, e| handler(s, e),
                handler_routes,
                handled_events_too,
            );
        }
    }

    Tree { _root: tree, target }
}

fn recording_handler(invoked: &Rc<RefCell<Vec<&'static str>>>) -> Handler {
    let invoked = invoked.clone();
    Rc::new(move |s, _| invoked.borrow_mut().push(label_of(s)))
}

const BUBBLE_TUNNEL: RoutingStrategies = RoutingStrategies::BUBBLE.union(RoutingStrategies::TUNNEL);

#[test]
fn direct_event_should_go_straight_to_source() {
    let ev = untyped_event(RoutingStrategies::DIRECT);
    let invoked = Rc::new(RefCell::new(Vec::new()));
    let target = create_tree(ev, Some(recording_handler(&invoked)), RoutingStrategies::DIRECT, false);

    let args = RoutedEventArgs::with_event_and_source(&ev, &*target);
    target.raise_event(&args);

    assert_eq!(*invoked.borrow(), ["2b"]);
}

#[test]
fn an_element_says_whether_it_has_a_handler_itself() {
    let ev = untyped_event(RoutingStrategies::DIRECT);
    let other_event = untyped_event(RoutingStrategies::DIRECT);
    let target = create_tree(ev, None, RoutingStrategies::DIRECT, false);
    assert!(!target.has_handler_for(&ev));

    // A handler of another element or for another event is none of this one.
    let elsewhere = target._root.add_handler_as::<RoutedEventArgs, _>(&ev, |_, _| {}, RoutingStrategies::DIRECT, false);
    target.add_handler_as::<RoutedEventArgs, _>(&other_event, |_, _| {}, RoutingStrategies::DIRECT, false);
    assert!(target._root.has_handler_for(&ev));
    assert!(!target.has_handler_for(&ev));

    let first = target.add_handler_as::<RoutedEventArgs, _>(&ev, |_, _| {}, RoutingStrategies::DIRECT, false);
    let second = target.add_handler_as::<RoutedEventArgs, _>(&ev, |_, _| {}, RoutingStrategies::DIRECT, false);
    assert!(target.remove_handler(&ev, first));
    assert!(target.has_handler_for(&ev));
    assert!(target.remove_handler(&ev, second));
    assert!(!target.has_handler_for(&ev));

    assert!(target._root.remove_handler(&ev, elsewhere));
    assert!(!target._root.has_handler_for(&ev));
    assert!(target.has_handler_for(&other_event));
}

#[test]
fn direct_event_should_have_route_set_to_direct() {
    let ev = untyped_event(RoutingStrategies::DIRECT);
    let called = Rc::new(Cell::new(false));
    let handler: Handler = {
        let called = called.clone();
        Rc::new(move |_, e| {
            assert_eq!(e.route(), RoutingStrategies::DIRECT);
            called.set(true);
        })
    };
    let target = create_tree(ev, Some(handler), RoutingStrategies::DIRECT, false);

    let args = RoutedEventArgs::with_event_and_source(&ev, &*target);
    target.raise_event(&args);

    assert!(called.get());
}

#[test]
fn bubbling_event_should_bubble_up() {
    let ev = untyped_event(RoutingStrategies::BUBBLE);
    let invoked = Rc::new(RefCell::new(Vec::new()));
    let target = create_tree(ev, Some(recording_handler(&invoked)), BUBBLE_TUNNEL, false);

    let args = RoutedEventArgs::with_event_and_source(&ev, &*target);
    target.raise_event(&args);

    assert_eq!(*invoked.borrow(), ["2b", "1"]);
}

#[test]
fn tunneling_event_should_tunnel() {
    let ev = untyped_event(RoutingStrategies::TUNNEL);
    let invoked = Rc::new(RefCell::new(Vec::new()));
    let target = create_tree(ev, Some(recording_handler(&invoked)), BUBBLE_TUNNEL, false);

    let args = RoutedEventArgs::with_event_and_source(&ev, &*target);
    target.raise_event(&args);

    assert_eq!(*invoked.borrow(), ["1", "2b"]);
}

#[test]
fn tunneling_bubbling_event_should_tunnel_then_bubble_up() {
    let ev = untyped_event(BUBBLE_TUNNEL);
    let invoked = Rc::new(RefCell::new(Vec::new()));
    let target = create_tree(ev, Some(recording_handler(&invoked)), BUBBLE_TUNNEL, false);

    let args = RoutedEventArgs::with_event_and_source(&ev, &*target);
    target.raise_event(&args);

    assert_eq!(*invoked.borrow(), ["1", "2b", "2b", "1"]);
}

#[test]
fn events_should_have_route_set() {
    let ev = untyped_event(BUBBLE_TUNNEL);
    let invoked = Rc::new(RefCell::new(Vec::new()));
    let handler: Handler = {
        let invoked = invoked.clone();
        Rc::new(move |_, e| invoked.borrow_mut().push(e.route()))
    };
    let target = create_tree(ev, Some(handler), BUBBLE_TUNNEL, false);

    let args = RoutedEventArgs::with_event_and_source(&ev, &*target);
    target.raise_event(&args);

    assert_eq!(
        *invoked.borrow(),
        [RoutingStrategies::TUNNEL, RoutingStrategies::TUNNEL, RoutingStrategies::BUBBLE, RoutingStrategies::BUBBLE]
    );
}

#[test]
fn handled_bubbled_event_should_not_propogate_further() {
    let ev = untyped_event(RoutingStrategies::BUBBLE);
    let invoked = Rc::new(RefCell::new(Vec::new()));
    let handler: Handler = {
        let invoked = invoked.clone();
        Rc::new(move |s, e| {
            let label = label_of(s);
            invoked.borrow_mut().push(label);
            e.set_handled(label == "2b");
        })
    };
    let target = create_tree(ev, Some(handler), RoutingStrategies::BUBBLE, false);

    let args = RoutedEventArgs::with_event_and_source(&ev, &*target);
    target.raise_event(&args);

    assert_eq!(*invoked.borrow(), ["2b"]);
}

#[test]
fn handled_tunnelled_event_should_not_propogate_further() {
    let ev = untyped_event(BUBBLE_TUNNEL);
    let invoked = Rc::new(RefCell::new(Vec::new()));
    let handler: Handler = {
        let invoked = invoked.clone();
        Rc::new(move |s, e| {
            let label = label_of(s);
            invoked.borrow_mut().push(label);
            e.set_handled(label == "2b");
        })
    };
    let target = create_tree(ev, Some(handler), BUBBLE_TUNNEL, false);

    let args = RoutedEventArgs::with_event_and_source(&ev, &*target);
    target.raise_event(&args);

    assert_eq!(*invoked.borrow(), ["1", "2b"]);
}

#[test]
fn direct_subscription_should_not_catch_tunneling_or_bubbling() {
    let ev = untyped_event(BUBBLE_TUNNEL);
    let count = Rc::new(Cell::new(0));
    let handler: Handler = {
        let count = count.clone();
        Rc::new(move |_, _| count.set(count.get() + 1))
    };
    let target = create_tree(ev, Some(handler), RoutingStrategies::DIRECT, false);

    let args = RoutedEventArgs::with_event_and_source(&ev, &*target);
    target.raise_event(&args);

    assert_eq!(count.get(), 0);
}

#[test]
fn bubbling_subscription_should_not_catch_tunneling() {
    let ev = untyped_event(BUBBLE_TUNNEL);
    let count = Rc::new(Cell::new(0));
    let handler: Handler = {
        let count = count.clone();
        Rc::new(move |_, e| {
            assert_eq!(e.route(), RoutingStrategies::BUBBLE);
            count.set(count.get() + 1);
        })
    };
    let target = create_tree(ev, Some(handler), RoutingStrategies::BUBBLE, false);

    let args = RoutedEventArgs::with_event_and_source(&ev, &*target);
    target.raise_event(&args);

    assert_eq!(count.get(), 2);
}

#[test]
fn tunneling_subscription_should_not_catch_bubbling() {
    let ev = untyped_event(BUBBLE_TUNNEL);
    let count = Rc::new(Cell::new(0));
    let handler: Handler = {
        let count = count.clone();
        Rc::new(move |_, e| {
            assert_eq!(e.route(), RoutingStrategies::TUNNEL);
            count.set(count.get() + 1);
        })
    };
    let target = create_tree(ev, Some(handler), RoutingStrategies::TUNNEL, false);

    let args = RoutedEventArgs::with_event_and_source(&ev, &*target);
    target.raise_event(&args);

    assert_eq!(count.get(), 2);
}

#[test]
fn event_should_should_keep_propogating_to_handed_events_too_handlers() {
    let ev = untyped_event(BUBBLE_TUNNEL);
    let invoked = Rc::new(RefCell::new(Vec::new()));
    let handler: Handler = {
        let invoked = invoked.clone();
        Rc::new(move |s, e| {
            invoked.borrow_mut().push(label_of(s));
            e.set_handled(true);
        })
    };
    let target = create_tree(ev, Some(handler), BUBBLE_TUNNEL, true);

    let args = RoutedEventArgs::with_event_and_source(&ev, &*target);
    target.raise_event(&args);

    assert_eq!(*invoked.borrow(), ["1", "2b", "2b", "1"]);
}

fn class_handler_test(
    event_strategies: RoutingStrategies,
    handler_routes: RoutingStrategies,
) -> Vec<&'static str> {
    let ev = untyped_event(event_strategies);
    let invoked = Rc::new(RefCell::new(Vec::new()));
    let target = create_tree(ev, None, RoutingStrategies::empty(), false);

    let recorded = invoked.clone();
    let subscription = ev.add_class_handler_untyped(
        TestInteractive::TYPE,
        move |s, _| recorded.borrow_mut().push(label_of(s)),
        handler_routes,
        false,
    );

    let args = RoutedEventArgs::with_event_and_source(&ev, &*target);
    target.raise_event(&args);
    subscription.dispose();

    let result = invoked.borrow().clone();
    result
}

#[test]
fn direct_class_handlers_should_be_called() {
    assert_eq!(class_handler_test(RoutingStrategies::DIRECT, RoutingStrategies::DIRECT), ["2b"]);
}

#[test]
fn tunneling_class_handlers_should_be_called() {
    assert_eq!(class_handler_test(BUBBLE_TUNNEL, RoutingStrategies::TUNNEL), ["1", "2b"]);
}

#[test]
fn bubbling_class_handlers_should_be_called() {
    assert_eq!(class_handler_test(BUBBLE_TUNNEL, RoutingStrategies::BUBBLE), ["2b", "1"]);
}

#[test]
fn typed_class_handlers_should_be_called() {
    let ev = RoutedEvent::<RoutedEventArgs>::new("test", BUBBLE_TUNNEL, TestInteractive::TYPE);
    let target = create_tree(ev.as_routed_event(), None, RoutingStrategies::empty(), false);

    ev.add_class_handler_with::<TestInteractive>(|x, e| x.class_handler(e), RoutingStrategies::BUBBLE, false).detach();

    let args = RoutedEventArgs::with_event_and_source(&ev, &*target);
    target.raise_event(&args);

    assert!(target.class_handler_invoked.get());
    let interactive = target.get_visual_parent_of_type::<TestInteractive>().unwrap();
    assert!(interactive.class_handler_invoked.get());
}

#[test]
fn typed_class_handlers_should_be_called_for_handled_events() {
    let ev = RoutedEvent::<RoutedEventArgs>::new("test", BUBBLE_TUNNEL, TestInteractive::TYPE);
    let target = create_tree(ev.as_routed_event(), None, RoutingStrategies::empty(), false);

    ev.add_class_handler_with::<TestInteractive>(|x, e| x.mark_event_as_handled(e), RoutingStrategies::BUBBLE, false).detach();
    ev.add_class_handler_with::<TestInteractive>(|x, e| x.class_handler(e), RoutingStrategies::BUBBLE, true).detach();

    let args = RoutedEventArgs::with_event_and_source(&ev, &*target);
    target.raise_event(&args);

    assert!(args.handled());
    assert!(target.class_handler_invoked.get());
    let interactive = target.get_visual_parent_of_type::<TestInteractive>().unwrap();
    assert!(interactive.class_handler_invoked.get());
}

#[test]
fn get_observable_should_listen_to_event() {
    let ev = RoutedEvent::<RoutedEventArgs>::new("test", RoutingStrategies::DIRECT, TestInteractive::TYPE);
    let target = TestInteractive::new("target");
    let called = Rc::new(Cell::new(0));
    let counter = called.clone();
    let subscription = target.get_observable(&ev).subscribe_fn(move |_| counter.set(counter.get() + 1));

    let args = RoutedEventArgs::with_event_and_source(&ev, &target);
    target.raise_event(&args);
    subscription.dispose();
    target.raise_event(&args);

    assert_eq!(called.get(), 1);
}

#[test]
fn removing_control_in_handler_should_not_stop_event() {
    let ev = untyped_event(RoutingStrategies::BUBBLE);
    let invoked = Rc::new(RefCell::new(Vec::new()));
    let parent = create_tree(ev, Some(recording_handler(&invoked)), BUBBLE_TUNNEL, false);
    let target = parent.get_visual_children()[0].cast::<Interactive>().unwrap();

    let removed_from = parent.target.clone();
    target.add_handler_as::<RoutedEventArgs, _>(
        &ev,
        move |_, _| removed_from.set_children(Vec::new()),
        Interactive::DEFAULT_ROUTES,
        false,
    );

    let args = RoutedEventArgs::with_event_and_source(&ev, &target);
    target.raise_event(&args);

    assert_eq!(*invoked.borrow(), ["3", "2b", "1"]);
}

// --- additional tests for the port ------------------------------------------

#[test]
fn remove_handler_removes_only_that_handler() {
    let ev = RoutedEvent::<RoutedEventArgs>::new("test", RoutingStrategies::BUBBLE, TestInteractive::TYPE);
    let target = TestInteractive::new("target");
    let count = Rc::new(Cell::new(0));
    let before = Interactive::total_handlers_count();

    let first = {
        let count = count.clone();
        target.add_handler(&ev, move |_, _| count.set(count.get() + 1))
    };
    let second = {
        let count = count.clone();
        target.add_handler(&ev, move |_, _| count.set(count.get() + 10))
    };
    assert_eq!(Interactive::total_handlers_count(), before + 2);

    target.raise_event(&RoutedEventArgs::with_event(&ev));
    assert_eq!(count.get(), 11);

    assert!(target.remove_handler(&ev, first));
    assert!(!target.remove_handler(&ev, first));
    assert_eq!(Interactive::total_handlers_count(), before + 1);

    target.raise_event(&RoutedEventArgs::with_event(&ev));
    assert_eq!(count.get(), 21);

    assert!(target.remove_handler(&ev, second));
    target.raise_event(&RoutedEventArgs::with_event(&ev));
    assert_eq!(count.get(), 21);
}

#[test]
fn handlers_can_add_and_remove_handlers_during_raise() {
    let ev = RoutedEvent::<RoutedEventArgs>::new("test", RoutingStrategies::BUBBLE, TestInteractive::TYPE);
    let target = TestInteractive::new("target");
    let log = Rc::new(RefCell::new(Vec::new()));

    let token = Rc::new(Cell::new(None));
    {
        let log = log.clone();
        let token_cell = token.clone();
        let target_weak = target.downgrade();
        let ev_copy = ev;
        let added = target.add_handler(&ev, move |_, _| {
            log.borrow_mut().push("first");
            let target = target_weak.upgrade().unwrap();
            // Remove ourselves and add another handler: neither affects the
            // raise in progress.
            target.remove_handler(&ev_copy, token_cell.get().unwrap());
            let log = log.clone();
            target.add_handler(&ev_copy, move |_, _| log.borrow_mut().push("added"));
        });
        token.set(Some(added));
    }
    {
        let log = log.clone();
        target.add_handler(&ev, move |_, _| log.borrow_mut().push("second"));
    }

    target.raise_event(&RoutedEventArgs::with_event(&ev));
    assert_eq!(*log.borrow(), ["first", "second"]);

    log.borrow_mut().clear();
    target.raise_event(&RoutedEventArgs::with_event(&ev));
    assert_eq!(*log.borrow(), ["second", "added"]);
}

#[test]
fn untyped_handler_can_be_attached_to_event_with_derived_args() {
    let ev = RoutedEvent::<TextInputEventArgs>::new("test", RoutingStrategies::BUBBLE, TestInteractive::TYPE);
    let target = TestInteractive::new("target");
    let base_called = Rc::new(Cell::new(false));
    let typed_text = Rc::new(RefCell::new(None));

    {
        let base_called = base_called.clone();
        target.add_handler_as::<RoutedEventArgs, _>(
            &ev,
            move |_, e: &RoutedEventArgs| base_called.set(e.routed_event().is_some()),
            Interactive::DEFAULT_ROUTES,
            false,
        );
    }
    {
        let typed_text = typed_text.clone();
        target.add_handler(&ev, move |_, e| *typed_text.borrow_mut() = e.text.clone());
    }

    let mut args = TextInputEventArgs::new();
    args.text = Some("hello".to_string());
    args.set_routed_event(Some(&ev));
    target.raise_event(&args);

    assert!(base_called.get());
    assert_eq!(typed_text.borrow().as_deref(), Some("hello"));
}

#[test]
#[should_panic(expected = "cannot be attached")]
fn handler_with_unrelated_args_cannot_be_attached() {
    let ev = RoutedEvent::<TextInputEventArgs>::new("test", RoutingStrategies::BUBBLE, TestInteractive::TYPE);
    let target = TestInteractive::new("target");
    target.add_handler_as::<KeyEventArgs, _>(&ev, |_, _| {}, Interactive::DEFAULT_ROUTES, false);
}

#[test]
fn args_hierarchy_supports_downcasting_to_every_base() {
    assert!(InputElement::pointer_pressed_event().event_args_is::<PointerPressedEventArgs>());
    assert!(InputElement::pointer_pressed_event().event_args_is::<PointerEventArgs>());
    assert!(InputElement::pointer_pressed_event().event_args_is::<RoutedEventArgs>());
    assert!(!InputElement::pointer_moved_event().event_args_is::<PointerPressedEventArgs>());
    assert!(!InputElement::pointer_pressed_event().event_args_is::<KeyEventArgs>());
}

#[test]
#[should_panic(expected = "Cannot raise an event whose RoutedEvent is null.")]
fn raising_args_without_event_panics() {
    let target = TestInteractive::new("target");
    target.raise_event(&RoutedEventArgs::new());
}

#[test]
fn route_finished_is_raised_per_route() {
    let ev = RoutedEvent::<RoutedEventArgs>::new("test", BUBBLE_TUNNEL, TestInteractive::TYPE);
    let target = TestInteractive::new("target");
    let routes = Rc::new(RefCell::new(Vec::new()));
    let recorded = routes.clone();
    let subscription = ev.route_finished().subscribe(move |e| recorded.borrow_mut().push(e.route()));

    target.raise_event(&RoutedEventArgs::with_event(&ev));
    subscription.dispose();
    target.raise_event(&RoutedEventArgs::with_event(&ev));

    assert_eq!(*routes.borrow(), [RoutingStrategies::TUNNEL, RoutingStrategies::BUBBLE]);
}

#[test]
fn routed_event_display_and_equality() {
    let ev = RoutedEvent::<RoutedEventArgs>::new("Click", RoutingStrategies::BUBBLE, TestInteractive::TYPE);
    assert_eq!(ev.to_string(), "TestInteractive.Click");
    assert_eq!(ev.as_routed_event(), ev);
    assert_eq!(ev.name(), "Click");
    assert!(std::ptr::eq(ev.owner_type(), TestInteractive::TYPE));

    let other = RoutedEvent::<RoutedEventArgs>::new("Click", RoutingStrategies::BUBBLE, TestInteractive::TYPE);
    assert_ne!(ev, other);
}

#[test]
fn source_is_set_to_raising_element() {
    let ev = RoutedEvent::<RoutedEventArgs>::new("test", RoutingStrategies::BUBBLE, TestInteractive::TYPE);
    let child = TestInteractive::new("child");
    let parent = TestInteractive::with_children("parent", vec![child.clone()]);
    let seen = Rc::new(Cell::new(false));

    {
        let seen = seen.clone();
        let child = child.clone();
        parent.add_handler(&ev, move |sender, e| {
            assert_eq!(label_of(sender), "parent");
            seen.set(e.source().is_some_and(|source| source == child) && e.is_source(&child));
        });
    }

    child.raise_event(&RoutedEventArgs::with_event(&ev));
    assert!(seen.get());
}

// --- routed event registry ----------------------------------------------------

struct Owner1;

impl StaticType for Owner1 {
    const TYPE: &'static TypeInfo = {
        static TYPE: TypeInfo = TypeInfo::new("Owner1", None);
        &TYPE
    };
}

#[test]
fn pointer_events_should_be_registered() {
    // Routed events are registered on first use.
    let expected = [
        InputElement::pointer_pressed_event().as_routed_event(),
        InputElement::pointer_released_event().as_routed_event(),
    ];
    let registered = RoutedEventRegistry::instance().get_registered_for::<InputElement>();

    assert!(expected.iter().all(|e| registered.contains(e)));
    assert!(expected.iter().all(|e| RoutedEventRegistry::instance().get_all_registered().contains(e)));
}

#[test]
fn events_should_be_registered_on_their_owner_only() {
    let ev = RoutedEvent::register::<Owner1, RoutedEventArgs>("Click", RoutingStrategies::BUBBLE);
    let registry = RoutedEventRegistry::instance();

    assert!(registry.get_registered_for::<Owner1>().contains(&ev.as_routed_event()));
    assert!(!registry.get_registered_for::<InputElement>().contains(&ev.as_routed_event()));
    assert!(!registry
        .get_registered_for::<Owner1>()
        .contains(&InputElement::pointer_pressed_event().as_routed_event()));
    assert!(registry.get_registered(TestInteractive::TYPE).is_empty());
}

struct FindBase;

impl StaticType for FindBase {
    const TYPE: &'static TypeInfo = {
        static TYPE: TypeInfo = TypeInfo::new("FindBase", None);
        &TYPE
    };
}

struct FindDerived;

impl StaticType for FindDerived {
    const TYPE: &'static TypeInfo = {
        static TYPE: TypeInfo = TypeInfo::new("FindDerived", Some(FindBase::TYPE));
        &TYPE
    };
}

#[test]
fn events_are_found_by_name_on_the_type_and_its_base_types() {
    let tapped = RoutedEvent::register::<FindBase, RoutedEventArgs>("Tapped", RoutingStrategies::BUBBLE);
    let pressed = RoutedEvent::register::<FindDerived, RoutedEventArgs>("Pressed", RoutingStrategies::DIRECT);
    let registry = RoutedEventRegistry::instance();

    // By the name of the event or of the field that holds it (`<Name>Event`).
    assert_eq!(registry.find_by_name(FindDerived::TYPE, "Pressed"), Some(pressed.as_routed_event()));
    assert_eq!(registry.find_by_name(FindDerived::TYPE, "PressedEvent"), Some(pressed.as_routed_event()));
    // On a base type.
    assert_eq!(registry.find_by_name(FindDerived::TYPE, "Tapped"), Some(tapped.as_routed_event()));
    assert_eq!(registry.find_by_name(FindDerived::TYPE, "TappedEvent"), Some(tapped.as_routed_event()));
    // Not on a deriving type, case-sensitive, and the suffix alone names nothing.
    assert_eq!(registry.find_by_name(FindBase::TYPE, "Pressed"), None);
    assert_eq!(registry.find_by_name(FindDerived::TYPE, "pressed"), None);
    assert_eq!(registry.find_by_name(FindDerived::TYPE, "Event"), None);

    // An event whose name ends with the suffix is found by its exact name first.
    let named = RoutedEvent::register::<FindDerived, RoutedEventArgs>("TappedEvent", RoutingStrategies::BUBBLE);
    assert_eq!(registry.find_by_name(FindDerived::TYPE, "TappedEvent"), Some(named.as_routed_event()));
    assert_eq!(registry.find_by_name(FindDerived::TYPE, "Tapped"), Some(tapped.as_routed_event()));

    // The events of the input elements; a base class of them has none.
    let pointer_pressed = InputElement::pointer_pressed_event().as_routed_event();
    assert_eq!(registry.find_by_name(InputElement::TYPE, "PointerPressedEvent"), Some(pointer_pressed));
    assert_eq!(registry.find_by_name(TestInteractive::TYPE, "PointerPressed"), None);
}

// --- untyped handlers ---------------------------------------------------------

/// The args handle an untyped handler was given.
fn untyped_args(arguments: &[crate::metadata::MarkupValue]) -> Rc<dyn IRoutedEventArgs> {
    let args = arguments[1].as_ref().expect("the args");
    args.downcast_ref::<Rc<dyn IRoutedEventArgs>>().expect("an args handle").clone()
}

#[test]
fn untyped_handler_receives_the_sender_and_the_live_args() {
    let ev = RoutedEvent::<RoutedEventArgs>::new("test", RoutingStrategies::BUBBLE, TestInteractive::TYPE);
    let child = TestInteractive::new("child");
    let parent = TestInteractive::with_children("parent", vec![child.clone()]);

    // The untyped handler on the source marks the event as handled.
    let senders = Rc::new(RefCell::new(Vec::new()));
    let recorded = senders.clone();
    let handler = crate::metadata::MarkupDelegate::new(move |arguments| {
        assert_eq!(arguments.len(), 2);
        let sender = arguments[0].as_ref().expect("the sender");
        let sender = sender.downcast_ref::<Ref<Interactive>>().expect("an interactive");
        recorded.borrow_mut().push(label_of(sender));
        untyped_args(arguments).set_handled(true);
        None
    });
    child.add_handler_untyped(&ev, handler, RoutingStrategies::BUBBLE, false);

    // Typed handlers further along the route observe it.
    let unhandled_only = Rc::new(Cell::new(0));
    let count = unhandled_only.clone();
    parent.add_handler(&ev, move |_, _| count.set(count.get() + 1));
    let observed = Rc::new(Cell::new(None));
    let seen = observed.clone();
    parent.add_handler_with(&ev, move |_, e: &RoutedEventArgs| seen.set(Some(e.handled())), RoutingStrategies::BUBBLE, true);

    let args = RoutedEventArgs::with_event(&ev);
    child.raise_event(&args);

    assert_eq!(*senders.borrow(), vec!["child"]);
    assert!(args.handled());
    assert_eq!(unhandled_only.get(), 0);
    assert_eq!(observed.get(), Some(true));
}

#[test]
fn untyped_handler_is_removed_by_its_token() {
    let ev = RoutedEvent::<RoutedEventArgs>::new("test", RoutingStrategies::BUBBLE, TestInteractive::TYPE);
    let target = TestInteractive::new("target");
    let count = Rc::new(Cell::new(0));
    let before = Interactive::total_handlers_count();

    let calls = count.clone();
    let token = target.add_handler_untyped(
        &ev,
        crate::metadata::MarkupDelegate::new(move |_| {
            calls.set(calls.get() + 1);
            None
        }),
        RoutingStrategies::BUBBLE,
        false,
    );
    assert_eq!(Interactive::total_handlers_count(), before + 1);

    target.raise_event(&RoutedEventArgs::with_event(&ev));
    assert_eq!(count.get(), 1);

    assert!(target.remove_handler(&ev, token));
    assert!(!target.remove_handler(&ev, token));
    assert_eq!(Interactive::total_handlers_count(), before);

    target.raise_event(&RoutedEventArgs::with_event(&ev));
    assert_eq!(count.get(), 1);
}

#[test]
fn untyped_handler_shares_the_state_of_derived_args() {
    let ev = RoutedEvent::<CancelRoutedEventArgs>::new("test", RoutingStrategies::BUBBLE, TestInteractive::TYPE);
    let target = TestInteractive::new("target");
    let handles = Rc::new(RefCell::new(Vec::new()));

    let kept = handles.clone();
    target.add_handler_untyped(
        &ev,
        crate::metadata::MarkupDelegate::new(move |arguments| {
            let args = untyped_args(arguments);
            args.downcast_ref::<CancelRoutedEventArgs>().expect("the args type of the event").set_cancel(true);
            kept.borrow_mut().push(args);
            None
        }),
        RoutingStrategies::BUBBLE,
        false,
    );
    let kept = handles.clone();
    target.add_handler_untyped(
        &ev,
        crate::metadata::MarkupDelegate::new(move |arguments| {
            kept.borrow_mut().push(untyped_args(arguments));
            None
        }),
        RoutingStrategies::BUBBLE,
        false,
    );

    let args = CancelRoutedEventArgs::with_event(&ev);
    target.raise_event(&args);

    assert!(args.cancel());
    // Every handle refers to the same args.
    let handles = handles.borrow();
    assert_eq!(handles.len(), 2);
    assert!(*handles[0] == *handles[1]);
    assert!(*handles[0] == *args.share());
    let other = CancelRoutedEventArgs::with_event(&ev);
    assert!(*handles[0] != *other.share());
}

#[test]
fn a_copy_of_routed_event_args_shares_the_routing_state() {
    let args = RoutedEventArgs::new();
    let copy = args.clone();
    copy.set_handled(true);
    copy.set_route(RoutingStrategies::TUNNEL);
    assert!(args.handled());
    assert_eq!(args.route(), RoutingStrategies::TUNNEL);
    assert!(args == copy);
    assert!(args != RoutedEventArgs::new());
}

// --- the count of instance handlers (desktop-performance.md, section 9.28) ---

#[test]
fn the_count_of_instance_handlers_follows_added_removed_and_dropped_handlers() {
    let ev = RoutedEvent::<RoutedEventArgs>::new("test", RoutingStrategies::BUBBLE, TestInteractive::TYPE);
    let child = TestInteractive::new("child");
    let parent = TestInteractive::with_children("parent", vec![child.clone()]);
    let count = Rc::new(Cell::new(0));

    // Nothing listens: the route is empty and the ancestors are not asked.
    assert!(!ev.has_instance_handlers());
    assert!(!child.build_event_route(&ev).has_handlers());
    child.raise_event(&RoutedEventArgs::with_event(&ev));

    // A handler on an ancestor is reached by a raise on the child.
    let token = {
        let count = count.clone();
        parent.add_handler(&ev, move |_, _| count.set(count.get() + 1))
    };
    assert!(ev.has_instance_handlers());
    assert!(child.build_event_route(&ev).has_handlers());
    child.raise_event(&RoutedEventArgs::with_event(&ev));
    assert_eq!(count.get(), 1);

    // Removed: nothing listens again.
    assert!(parent.remove_handler(&ev, token));
    assert!(!ev.has_instance_handlers());
    child.raise_event(&RoutedEventArgs::with_event(&ev));
    assert_eq!(count.get(), 1);

    // Handlers that go away with their interactive are not counted either.
    {
        let short_lived = TestInteractive::new("short lived");
        short_lived.add_handler(&ev, |_, _| {});
        short_lived.add_handler(&ev, |_, _| {});
        assert!(ev.has_instance_handlers());
    }
    assert!(!ev.has_instance_handlers());
}

#[test]
fn a_class_handler_is_reached_when_no_instance_handler_is_attached() {
    let ev = RoutedEvent::<RoutedEventArgs>::new("test", RoutingStrategies::BUBBLE, TestInteractive::TYPE);
    let child = TestInteractive::new("child");
    let parent = TestInteractive::with_children("parent", vec![child.clone()]);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let recorded = seen.clone();
    let subscription = ev.raised().subscribe(move |sender, _| recorded.borrow_mut().push(label_of(sender)));

    assert!(!ev.has_instance_handlers());
    child.raise_event(&RoutedEventArgs::with_event(&ev));
    subscription.dispose();
    child.raise_event(&RoutedEventArgs::with_event(&ev));

    assert_eq!(*seen.borrow(), ["child", "parent"]);
    drop(parent);
}

#[test]
fn local_delivery_invokes_all_source_handlers_without_visiting_ancestors() {
    let event = RoutedEvent::<RoutedEventArgs>::new("local", BUBBLE_TUNNEL, TestInteractive::TYPE);
    let source = TestInteractive::new("source");
    let parent = TestInteractive::with_children("parent", vec![source.clone()]);
    let trace = Rc::new(RefCell::new(Vec::new()));
    let t = trace.clone();
    parent.add_handler_with(
        &event,
        move |_, _| t.borrow_mut().push("parent"),
        BUBBLE_TUNNEL,
        true,
    );
    let t = trace.clone();
    source.add_handler(&event, move |_, e| {
        t.borrow_mut().push("first");
        e.set_handled(true);
    });
    let t = trace.clone();
    source.add_handler(&event, move |sender, e| {
        assert_eq!(label_of(sender), "source");
        assert!(e.handled());
        assert_eq!(e.route(), RoutingStrategies::DIRECT);
        assert!(e.is_source(sender));
        t.borrow_mut().push("second");
    });
    source.raise_event_local(&RoutedEventArgs::with_event(&event));
    assert_eq!(*trace.borrow(), ["first", "second"]);
}

#[test]
fn local_delivery_uses_a_snapshot_when_handlers_change() {
    let event = RoutedEvent::<RoutedEventArgs>::new(
        "local",
        RoutingStrategies::BUBBLE,
        TestInteractive::TYPE,
    );
    let source = TestInteractive::new("source");
    let trace = Rc::new(RefCell::new(Vec::new()));
    let removed = Rc::new(Cell::new(None));
    let once = Rc::new(Cell::new(false));
    let t = trace.clone();
    let token = removed.clone();
    source.add_handler(&event, move |sender, e| {
        t.borrow_mut().push("first");
        e.set_handled(true);
        if !once.replace(true) {
            assert!(sender.remove_handler(&event, token.get().unwrap()));
            let t = t.clone();
            sender.add_handler(&event, move |_, _| t.borrow_mut().push("added"));
        }
    });
    let t = trace.clone();
    removed.set(Some(
        source.add_handler(&event, move |_, _| t.borrow_mut().push("removed")),
    ));
    source.raise_event_local(&RoutedEventArgs::with_event(&event));
    source.raise_event_local(&RoutedEventArgs::with_event(&event));
    assert_eq!(*trace.borrow(), ["first", "removed", "first", "added"]);
}

#[test]
fn local_delivery_keeps_nested_args_and_handler_order_independent() {
    let event = RoutedEvent::<RoutedEventArgs>::new(
        "local",
        RoutingStrategies::BUBBLE,
        TestInteractive::TYPE,
    );
    let source = TestInteractive::new("source");
    let trace = Rc::new(RefCell::new(Vec::new()));
    let nested = Rc::new(Cell::new(false));
    let t = trace.clone();
    let n = nested.clone();
    source.add_handler(&event, move |sender, e| {
        let inner = n.get();
        t.borrow_mut()
            .push(if inner { "inner-first" } else { "outer-first" });
        assert!(!e.handled());
        if !inner {
            n.set(true);
            sender.raise_event_local(&RoutedEventArgs::with_event(&event));
            n.set(false);
            assert!(!e.handled());
        }
        e.set_handled(true);
    });
    let t = trace.clone();
    source.add_handler(&event, move |_, e| {
        assert!(e.handled());
        t.borrow_mut().push(if nested.get() {
            "inner-second"
        } else {
            "outer-second"
        });
    });
    source.raise_event_local(&RoutedEventArgs::with_event(&event));
    assert_eq!(
        *trace.borrow(),
        ["outer-first", "inner-first", "inner-second", "outer-second"]
    );
}

#[test]
fn local_delivery_propagates_panics_and_releases_its_snapshot() {
    let event = RoutedEvent::<RoutedEventArgs>::new(
        "local",
        RoutingStrategies::BUBBLE,
        TestInteractive::TYPE,
    );
    let source = TestInteractive::new("source");
    let owner = source.downgrade();
    let calls = Rc::new(Cell::new(0));
    let first = source.add_handler(&event, |_, _| panic!("local handler failure"));
    let c = calls.clone();
    source.add_handler(&event, move |_, _| c.set(c.get() + 1));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        source.raise_event_local(&RoutedEventArgs::with_event(&event));
    }));
    assert!(result.is_err());
    assert_eq!(calls.get(), 0);
    assert!(source.remove_handler(&event, first));
    source.raise_event_local(&RoutedEventArgs::with_event(&event));
    assert_eq!(calls.get(), 1);
    drop(source);
    assert!(owner.upgrade().is_none());
}

#[test]
fn local_delivery_invokes_prehandled_args_without_route_filtering() {
    let event = RoutedEvent::<RoutedEventArgs>::new(
        "local",
        RoutingStrategies::BUBBLE,
        TestInteractive::TYPE,
    );
    let source = TestInteractive::new("source");
    let calls = Rc::new(Cell::new(0));
    for routes in [
        RoutingStrategies::empty(),
        RoutingStrategies::TUNNEL,
        RoutingStrategies::BUBBLE,
        RoutingStrategies::DIRECT,
    ] {
        let calls = calls.clone();
        source.add_handler_with(
            &event,
            move |_, e| {
                assert!(e.handled());
                calls.set(calls.get() + 1);
            },
            routes,
            false,
        );
    }
    let args = RoutedEventArgs::with_event(&event);
    args.set_handled(true);
    source.raise_event_local(&args);
    assert_eq!(calls.get(), 4);
    assert!(args.handled());
    assert_eq!(event.routing_strategies(), RoutingStrategies::BUBBLE);
}

#[test]
fn local_delivery_notifies_class_and_finished_observers_once_with_shared_args() {
    let event = RoutedEvent::<RoutedEventArgs>::new("local", BUBBLE_TUNNEL, TestInteractive::TYPE);
    let source = TestInteractive::new("source");
    let parent = TestInteractive::with_children("parent", vec![source.clone()]);
    let trace = Rc::new(RefCell::new(Vec::new()));
    let args = RoutedEventArgs::with_event(&event);
    let shared = args.clone();
    let t = trace.clone();
    let raised = event.raised().subscribe(move |sender, e| {
        assert_eq!(label_of(sender), "source");
        assert_eq!(e.route(), RoutingStrategies::DIRECT);
        assert!(*e.downcast_ref::<RoutedEventArgs>().unwrap() == shared);
        t.borrow_mut().push("raised");
        e.set_handled(true);
    });
    let t = trace.clone();
    let finished = event.route_finished().subscribe(move |e| {
        assert!(e.handled());
        t.borrow_mut().push("finished");
    });
    let t = trace.clone();
    source.add_handler(&event, move |_, _| t.borrow_mut().push("handler"));
    source.raise_event_local(&args);
    assert_eq!(*trace.borrow(), ["raised", "handler", "finished"]);
    raised.dispose();
    finished.dispose();
    drop(parent);
}

#[test]
fn an_error_a_fallible_handler_returns_reaches_the_dispatcher_and_the_route_goes_on() {
    #[derive(Debug)]
    struct HandlerFailed;
    impl std::fmt::Display for HandlerFailed {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("the handler failed")
        }
    }
    impl std::error::Error for HandlerFailed {}

    let _scope = crate::threading::Dispatcher::unit_test_scope();
    let dispatcher = crate::threading::Dispatcher::current_dispatcher();
    let received = Rc::new(RefCell::new(Vec::new()));
    let seen = received.clone();
    let _handler = dispatcher.unhandled_exception(move |args| {
        assert!(args.error().is_some_and(|error| error.is::<HandlerFailed>()));
        seen.borrow_mut().push(args.exception_message().unwrap_or_default().to_owned());
        args.set_handled(true);
    });

    let ev = RoutedEvent::<RoutedEventArgs>::new("test", RoutingStrategies::BUBBLE, TestInteractive::TYPE);
    let child = TestInteractive::new("child");
    let parent = TestInteractive::with_children("parent", vec![child.clone()]);
    child.add_fallible_handler(&ev, |_, _| Err(HandlerFailed));
    let reached = Rc::new(Cell::new(false));
    let parent_reached = reached.clone();
    parent.add_handler(&ev, move |_, _| parent_reached.set(true));

    child.raise_event(&RoutedEventArgs::with_event_and_source(&ev, &child));

    assert_eq!(*received.borrow(), ["the handler failed"]);
    assert!(reached.get(), "a handled error does not stop the route");
}

/// Args that count how often they are asked for their routing state.
#[derive(Clone)]
struct CountedArgs {
    base: RoutedEventArgs,
    asked: Rc<Cell<usize>>,
}

impl IRoutedEventArgs for CountedArgs {
    fn as_routed_event_args(&self) -> &RoutedEventArgs {
        self.asked.set(self.asked.get() + 1);
        &self.base
    }

    fn query_args(&self, type_id: std::any::TypeId) -> Option<&dyn std::any::Any> {
        if type_id == std::any::TypeId::of::<Self>() {
            Some(self)
        } else {
            self.base.query_args(type_id)
        }
    }

    fn is_args_type(type_id: std::any::TypeId) -> bool {
        type_id == std::any::TypeId::of::<Self>() || RoutedEventArgs::is_args_type(type_id)
    }

    fn share(&self) -> Rc<dyn IRoutedEventArgs> {
        Rc::new(self.clone())
    }
}

/// How often the args of one raise of `event` on `source` are asked.
fn asked_in_one_raise(event: &RoutedEvent<CountedArgs>, source: &Interactive) -> usize {
    let args = CountedArgs { base: RoutedEventArgs::with_event(event), asked: Rc::default() };
    source.raise_event(&args);
    args.asked.get()
}

/// A tree that is one element wide, with its root first.
fn chain(depth: usize) -> Vec<Ref<TestInteractive>> {
    let elements: Vec<_> = (0..depth).map(|_| TestInteractive::new("link")).collect();
    for pair in elements.windows(2) {
        pair[0].set_children(vec![pair[1].clone()]);
    }
    elements
}

#[test]
fn a_pass_nobody_listens_to_visits_no_element() {
    const DEPTH: usize = 60;
    let elements = chain(DEPTH);
    let source = &elements[DEPTH - 1];
    let event = |strategies| RoutedEvent::<CountedArgs>::new("counted", strategies, TestInteractive::TYPE);
    let (one_pass, two_passes) = (event(RoutingStrategies::BUBBLE), event(BUBBLE_TUNNEL));
    let calls = Rc::new(Cell::new(0));
    for event in [&one_pass, &two_passes] {
        let calls = calls.clone();
        event.add_class_handler::<TestInteractive>(move |_, _| calls.set(calls.get() + 1)).detach();
    }

    // The elements the passes of a raise go over, and how often the args are asked.
    let raise = |event| {
        let before = event_route::VISITED.get();
        let asked = asked_in_one_raise(event, source);
        (event_route::VISITED.get() - before, asked)
    };

    // The tunnel pass of the second event costs the change of the route alone, whatever the depth is.
    let (_, expected) = raise(&one_pass);
    assert_eq!(calls.replace(0), DEPTH);
    let (visited, asked) = raise(&two_passes);
    assert_eq!(calls.replace(0), DEPTH);
    assert_eq!(visited, DEPTH, "in the bubble pass alone");
    assert!(asked < expected + 10, "asked {asked} times, {expected} times in the bubble pass alone");

    // An instance handler of the bubble pass does not bring the other pass back, and one of the tunnel pass does.
    let bubble = |_: &Interactive, _: &CountedArgs| {};
    let token = elements[DEPTH / 2].add_handler(&two_passes, bubble);
    assert_eq!(raise(&two_passes).0, DEPTH);
    assert!(elements[DEPTH / 2].remove_handler(&two_passes, token));
    let tunnelled = calls.clone();
    elements[0].add_handler_with(&two_passes, move |_, _| tunnelled.set(tunnelled.get() + 100), RoutingStrategies::TUNNEL, false);
    calls.set(0);
    assert_eq!(raise(&two_passes).0, 2 * DEPTH);
    assert_eq!(calls.get(), 100 + DEPTH);
}

/// Args are asked for their state by a call of a table: once for each raise, and not once or more for each element.
#[test]
fn an_event_asks_its_args_for_their_state_whatever_the_depth_is() {
    let asked = [4, 40].map(|depth| {
        let elements = chain(depth);
        let event = |strategies| RoutedEvent::<CountedArgs>::new("counted", strategies, TestInteractive::TYPE);
        let (of_handlers, of_another_class) = (event(BUBBLE_TUNNEL), event(RoutingStrategies::BUBBLE));
        let calls = Rc::new(Cell::new(0));
        for element in &elements {
            let calls = calls.clone();
            element.add_handler(&of_handlers, move |_, _| calls.set(calls.get() + 1));
        }
        of_another_class.add_class_handler::<InputElement>(|_, _| panic!("no element is one")).detach();
        let asked = [&of_handlers, &of_another_class].map(|event| asked_in_one_raise(event, &elements[depth - 1]));
        assert_eq!(calls.get(), depth);
        asked
    });
    assert_eq!(asked[0], asked[1], "of 4 elements and of 40");
}

/// Random routes run as the rule says: from the root down and up again, and at each element the handlers of its class before its own. An element has
/// a place on the route for each of its handlers, and one if it has none.
#[test]
fn the_handlers_of_random_routes_run_in_their_order() {
    const PASSES: [RoutingStrategies; 2] = [RoutingStrategies::TUNNEL, RoutingStrategies::BUBBLE];

    /// A handler of an element, or of the class of all.
    struct Told {
        at: Option<usize>,
        routes: RoutingStrategies,
        hears_handled: bool,
        handles: bool,
        leaves_another_route: bool,
    }

    let mut most = 0;
    for seed in crate::tree_tests::seeds(500) {
        let chance = Cell::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let below = |count: usize| {
            chance.set(chance.get().wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F));
            (chance.get() >> 40) as usize % count
        };
        let routes = || [PASSES[0], PASSES[1], BUBBLE_TUNNEL][below(3)];
        let strategies = routes();
        let event = RoutedEvent::<RoutedEventArgs>::new("test", strategies, TestInteractive::TYPE);
        let elements = chain(1 + below(5));
        let count = below(8);
        let told: Vec<Told> = (0..count)
            .map(|_| Told {
                at: below(elements.len() + 2).checked_sub(2),
                routes: routes(),
                hears_handled: below(3) == 0,
                handles: below(8) == 0,
                leaves_another_route: below(3) == 0,
            })
            .collect();

        // The handler, the element and the pass.
        let heard: Rc<RefCell<Vec<(usize, usize, RoutingStrategies)>>> = Rc::default();
        let places: Rc<[usize]> = elements.iter().map(|element| std::ptr::from_ref::<Interactive>(element).addr()).collect();
        for (number, one) in told.iter().enumerate() {
            let (heard, places, handles, turns) = (heard.clone(), places.clone(), one.handles, one.leaves_another_route);
            let run = move |sender: &Interactive, e: &RoutedEventArgs| {
                let sender = std::ptr::from_ref(sender).addr();
                heard.borrow_mut().push((number, places.iter().position(|place| *place == sender).expect("one of the chain"), e.route()));
                if handles {
                    e.set_handled(true);
                }
                if turns {
                    e.set_route(RoutingStrategies::DIRECT);
                }
            };
            match one.at {
                Some(at) => {
                    elements[at].add_handler_with(&event, run, one.routes, one.hears_handled);
                }
                None => {
                    let run = move |sender: &TestInteractive, e: &RoutedEventArgs| run(sender, e);
                    event.add_class_handler_with::<TestInteractive>(run, one.routes, one.hears_handled).detach();
                }
            }
        }

        let args = RoutedEventArgs::with_event(&event);
        let before = event_route::VISITED.get();
        elements[elements.len() - 1].raise_event(&args);
        let visited = event_route::VISITED.get() - before;

        let (mut expected, mut is_handled, mut visits) = (Vec::new(), false, 0);
        let has_class_handler = told.iter().any(|one| one.at.is_none());
        for pass in PASSES.into_iter().filter(|pass| strategies.contains(*pass) && told.iter().any(|one| one.routes.contains(*pass))) {
            let is_down = pass == RoutingStrategies::TUNNEL;
            for step in 0..elements.len() {
                let at = if is_down { step } else { elements.len() - 1 - step };
                let (class, mut own): (Vec<_>, Vec<_>) = (0..count).filter(|one| told[*one].at.is_none_or(|of| of == at)).partition(|one| told[*one].at.is_none());
                visits += own.len().max(usize::from(has_class_handler));
                if is_down {
                    own.reverse();
                }
                // The handlers of a class read the pass one of them leaves, and all hear a direct event; the handlers of the element get theirs back.
                let mut route = pass;
                for number in class.into_iter().chain(own) {
                    let one = &told[number];
                    if one.at.is_some() {
                        route = pass;
                    }
                    if (one.routes | RoutingStrategies::DIRECT).contains(route) && (!is_handled || one.hears_handled) {
                        expected.push((number, at, route));
                        is_handled |= one.handles;
                        if one.leaves_another_route {
                            route = RoutingStrategies::DIRECT;
                        }
                    }
                }
            }
        }
        assert_eq!(*heard.borrow(), expected, "seed {seed}");
        assert_eq!((args.handled(), visited), (is_handled, visits), "seed {seed}");
        most = most.max(expected.len());
    }
    assert!(most > 10, "at most {most} handlers ran");
}

#[test]
fn the_passes_of_an_event_follow_its_class_handlers() {
    let event = RoutedEvent::<RoutedEventArgs>::new("test", BUBBLE_TUNNEL, TestInteractive::TYPE);
    let child = TestInteractive::new("child");
    let parent = TestInteractive::with_children("parent", vec![child.clone()]);
    let heard = Rc::new(RefCell::new(Vec::new()));
    let listen = |routes: RoutingStrategies, name: &'static str| {
        let heard = heard.clone();
        event.add_class_handler_with::<TestInteractive>(move |x, _| heard.borrow_mut().push((name, x.label)), routes, false)
    };
    let raise = || {
        child.raise_event(&RoutedEventArgs::with_event(&event));
        heard.take()
    };

    let tunnel = listen(RoutingStrategies::TUNNEL, "tunnel");
    let bubble = listen(RoutingStrategies::BUBBLE, "bubble");
    assert_eq!(raise(), [("tunnel", "parent"), ("tunnel", "child"), ("bubble", "child"), ("bubble", "parent")]);
    tunnel.dispose();
    assert_eq!(raise(), [("bubble", "child"), ("bubble", "parent")]);
    bubble.dispose();
    assert_eq!(raise(), []);

    // A handler added at the end of a pass is heard in the next one, also when nobody listened to that before.
    let _tunnel = listen(RoutingStrategies::TUNNEL, "tunnel");
    let added = Rc::new(RefCell::new(None));
    let finished = {
        let (added, heard) = (added.clone(), heard.clone());
        event.route_finished().subscribe(move |e| {
            if e.route() == RoutingStrategies::TUNNEL {
                let heard = heard.clone();
                let handler = move |x: &TestInteractive, _: &RoutedEventArgs| heard.borrow_mut().push(("late", x.label));
                added.replace(Some(event.add_class_handler::<TestInteractive>(handler)));
            }
        })
    };
    assert_eq!(raise(), [("tunnel", "parent"), ("tunnel", "child"), ("late", "child"), ("late", "parent")]);
    finished.dispose();
    drop(added.take());
    assert_eq!(raise(), [("tunnel", "parent"), ("tunnel", "child")]);
    drop(parent);
}

/// The pointer enters and leaves, a capture goes, a size changes: each is told to one object, mostly for its class alone.
#[test]
fn a_direct_event_only_a_class_hears_makes_no_route() {
    const DIRECT: RoutingStrategies = RoutingStrategies::DIRECT;
    let event = RoutedEvent::<RoutedEventArgs>::new("test", DIRECT, TestInteractive::TYPE);
    let target = TestInteractive::new("target");
    let other = TestInteractive::new("other");
    other.add_handler(&event, |_, _| {});
    let heard = Rc::new(RefCell::new(Vec::new()));

    let (class, late, has_late) = (heard.clone(), heard.clone(), Cell::new(false));
    let class_handler = move |x: &TestInteractive, e: &RoutedEventArgs| {
        assert!(e.is_source(x));
        class.borrow_mut().push(("class", e.route()));
        // A handler that comes during the event hears the next one, as it does on a route.
        if !has_late.replace(true) {
            let late = late.clone();
            x.add_handler(&event, move |_, e| late.borrow_mut().push(("late", e.route())));
        }
        e.set_route(RoutingStrategies::BUBBLE);
    };
    event.add_class_handler::<TestInteractive>(class_handler).detach();
    let finished = heard.clone();
    event.route_finished().subscribe(move |e| finished.borrow_mut().push(("finished", e.route()))).detach();
    let raise = || {
        let before = event_route::LISTS_RENTED.get();
        target.raise_event(&RoutedEventArgs::with_event(&event));
        (heard.take(), event_route::LISTS_RENTED.get() - before)
    };

    assert_eq!(raise(), (vec![("class", DIRECT), ("finished", DIRECT)], 0));
    assert_eq!(raise(), (vec![("class", DIRECT), ("late", DIRECT), ("finished", DIRECT)], 1));
}

/// A route that ends lets go of each element and of each handler once and in their order, with places without a handler between them, and also where a handler
/// panics as it goes.
#[test]
fn a_route_that_ends_releases_each_place_once() {
    struct Goes {
        index: usize,
        panics: bool,
        gone: Rc<RefCell<Vec<usize>>>,
    }
    impl Drop for Goes {
        fn drop(&mut self) {
            self.gone.borrow_mut().push(self.index);
            assert!(!self.panics, "a handler that panics as it goes");
        }
    }
    const BUBBLE: RoutingStrategies = RoutingStrategies::BUBBLE;
    let ev = untyped_event(BUBBLE);
    for length in [0, 1, 2, 5, 17, 40, 300] {
        for panics_at in [None, Some(0), Some(length / 2), Some(length)] {
            let gone = Rc::new(RefCell::new(Vec::new()));
            let targets: Vec<Ref<Interactive>> = (0..length).map(|_| TestInteractive::new("place").upcast()).collect();
            let mut route = EventRoute::new(&ev);
            let mut with_handler = Vec::new();
            for (index, target) in targets.iter().enumerate() {
                if index % 3 == 1 {
                    route.add_class_handler(target);
                    continue;
                }
                let goes = Goes { index, panics: panics_at == Some(index), gone: gone.clone() };
                route.add(target, Rc::new(move |_, _| _ = &goes), BUBBLE, false);
                with_handler.push(index);
            }
            let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(route)));
            assert_eq!(ended.is_err(), panics_at.is_some_and(|index| with_handler.contains(&index)));
            assert_eq!(*gone.borrow(), with_handler, "{length} places, a panic at {panics_at:?}");
            let places: Vec<_> = targets.iter().map(Ref::downgrade).collect();
            drop(targets);
            assert!(places.iter().all(|place| place.upgrade().is_none()), "the route has none of them any more");
        }
    }
}
