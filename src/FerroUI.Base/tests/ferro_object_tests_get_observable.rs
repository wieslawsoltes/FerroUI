//! Port of the upstream `GetObservable` object tests.

use super::*;
use crate::reactive::ObservableExt;
use crate::*;

test_class!(Class1: FerroObject);

impl Class1 {
    ferro_property!(pub fn foo_property() -> StyledProperty<String> {
        FerroProperty::register::<Class1, _>("Foo", s("foodefault"))
    });
}

test_class!(Class2: Class1);

impl Class2 {
    ferro_property!(pub fn bar_property() -> StyledProperty<String> {
        FerroProperty::register::<Class2, _>("Bar", s("bardefault"))
    });

    // Not upstream.
    ferro_property!(pub fn length_property() -> StyledProperty<f64> {
        FerroProperty::register::<Class2, _>("Length", 0.0)
    });
}

#[test]
fn get_observable_returns_initial_value() {
    let target = Class1::new();
    let raised = Counter::new();

    let r = raised.clone();
    target.get_observable(Class1::foo_property()).subscribe_fn(move |x| {
        if x == "foodefault" {
            r.increment();
        }
    });

    assert_eq!(1, raised.get());
}

#[test]
fn get_observable_returns_property_change() {
    let target = Class1::new();
    let raised = Flag::new();

    let r = raised.clone();
    target.get_observable(Class1::foo_property()).subscribe_fn(move |x| r.set(x == "newvalue"));
    raised.set(false);
    target.set_value(Class1::foo_property(), s("newvalue"));

    assert!(raised.get());
}

#[test]
fn get_observable_returns_property_change_only_for_correct_property() {
    let target = Class2::new();
    let raised = Flag::new();

    let r = raised.clone();
    target.get_observable(Class1::foo_property()).subscribe_fn(move |_| r.set(true));
    raised.set(false);
    target.set_value(Class2::bar_property(), s("newvalue"));

    assert!(!raised.get());
}

#[test]
fn get_observable_dispose_stops_property_changes() {
    let target = Class1::new();
    let raised = Flag::new();

    let r = raised.clone();
    target.get_observable(Class1::foo_property()).subscribe_fn(move |_| r.set(true)).dispose();
    raised.set(false);
    target.set_value(Class1::foo_property(), s("newvalue"));

    assert!(!raised.get());
}

// The tests below are not upstream tests: they cover the remaining members
// of the object extensions.

#[test]
fn get_observable_with_converter_and_untyped_return_values() {
    let target = Class1::new();
    let lengths: Recorder<usize> = Recorder::new();
    let untyped: Recorder<String> = Recorder::new();

    let l = lengths.clone();
    target.get_observable_with(Class1::foo_property(), |v| v.len()).subscribe_fn(move |x| l.push(x));
    let u = untyped.clone();
    target
        .get_observable_untyped(Class1::foo_property())
        .subscribe_fn(move |x| u.push(x.downcast_ref::<String>().expect("a string").clone()));

    target.set_value(Class1::foo_property(), s("ab"));
    // The projected value is unchanged, so nothing is published for it.
    target.set_value(Class1::foo_property(), s("cd"));

    assert_eq!(vec![10, 2], lengths.get());
    assert_eq!(vec![s("foodefault"), s("ab"), s("cd")], untyped.get());
}

#[test]
fn get_binding_observable_returns_binding_values() {
    let target = Class1::new();
    let values: Recorder<crate::data::BindingValue<String>> = Recorder::new();

    let v = values.clone();
    let subscription = target.get_binding_observable(Class1::foo_property()).subscribe_fn(move |x| v.push(x));
    target.set_value(Class1::foo_property(), s("newvalue"));
    subscription.dispose();
    target.set_value(Class1::foo_property(), s("ignored"));

    assert_eq!(vec![bv("foodefault"), bv("newvalue")], values.get());
}

/// Not from upstream, which has no test of the untyped overload with a
/// converter.
#[test]
fn get_binding_observable_untyped_with_converter_returns_converted_binding_values() {
    let target = Class1::new();
    let values: Recorder<crate::data::BindingValue<usize>> = Recorder::new();

    let v = values.clone();
    let subscription = target
        .get_binding_observable_untyped_with(Class1::foo_property().as_property(), |x| {
            x.downcast_ref::<String>().map_or(0, String::len)
        })
        .subscribe_fn(move |x| v.push(x));
    target.set_value(Class1::foo_property(), s("newvalue"));
    subscription.dispose();
    target.set_value(Class1::foo_property(), s("ignored"));

    assert_eq!(
        vec![crate::data::BindingValue::new("foodefault".len()), crate::data::BindingValue::new("newvalue".len())],
        values.get()
    );
}

#[test]
fn get_property_changed_observable_fires_only_for_the_property_and_supports_class_handlers() {
    let target = Class2::new();
    let changes: Recorder<(Option<String>, String)> = Recorder::new();
    let class1 = Counter::new();
    let class2 = Counter::new();

    let observable = target.get_property_changed_observable(Class1::foo_property());
    let c = changes.clone();
    let subscription = observable.subscribe(move |e| c.push((old_string(e), new_string(e))));
    let c1 = class1.clone();
    observable.add_class_handler::<Class1>(move |_, _| c1.increment()).detach();
    let c2 = class2.clone();
    target
        .get_property_changed_observable(Class2::bar_property())
        .add_class_handler::<Class2>(move |_, _| c2.increment())
        .detach();

    target.set_value(Class1::foo_property(), s("a"));
    target.set_value(Class2::bar_property(), s("b"));
    subscription.dispose();
    target.set_value(Class1::foo_property(), s("c"));

    assert_eq!(vec![(Some(s("foodefault")), s("a"))], changes.get());
    assert_eq!(2, class1.get());
    assert_eq!(1, class2.get());
}

#[test]
fn observable_does_not_keep_the_object_alive() {
    let target = Class1::new();
    let weak = target.downgrade();
    let observable = target.get_observable(Class1::foo_property());
    let _subscription = observable.subscribe_fn(|_| {});

    drop(target);

    assert!(weak.upgrade().is_none());
}

#[test]
fn typed_accessors_route_by_property_kind() {
    use crate::data::BindingPriority;

    let target = Class1::new();
    let source: Subject<String> = Subject::new();

    let binding = target.bind_typed(Class1::foo_property(), source.observable(), BindingPriority::Style);
    source.on_next(s("style"));
    target.set_value_with_priority(Class1::foo_property(), s("anim"), BindingPriority::Animation);

    assert_eq!("anim", target.get_typed_value(Class1::foo_property()));
    assert_eq!(Some(s("style")), target.get_typed_base_value(Class1::foo_property()));
    assert_eq!(
        Some(&s("style")),
        target.get_base_value_untyped(Class1::foo_property()).downcast_ref::<String>()
    );

    binding.dispose();

    let other = Class1::new();
    assert!(other.get_typed_base_value(Class1::foo_property()).is_none());
    assert!(other.get_base_value_untyped(Class1::foo_property()).is::<UnsetValueType>());
}

/// The number in a text, none for one that is no number.
fn number(text: String) -> f64 {
    text.parse().unwrap_or(f64::NAN)
}

/// Not a port: an observable tells a value again only when it is another one, and one that is not a number is the same as another that is not.
#[test]
fn an_observable_tells_what_is_not_a_number_once() {
    let target = Class2::new();
    let told: std::rc::Rc<std::cell::RefCell<[Vec<String>; 4]>> = Default::default();
    let tells = |at: usize| {
        let told = told.clone();
        move |value: f64| told.borrow_mut()[at].push(value.to_string())
    };
    let property = Class1::foo_property();
    target.get_observable_with(property, number).subscribe_fn(tells(0));
    let tell = tells(1);
    target.get_binding_observable_with(property, number).subscribe_fn(move |value| tell(*value.value()));
    target.get_observable(Class2::length_property()).subscribe_fn(tells(2));
    let tell = tells(3);
    target.get_binding_observable(Class2::length_property()).subscribe_fn(move |value| tell(*value.value()));
    target.bind_to_own(Class2::length_property(), property.as_property(), |object| number(object.get_value(Class1::foo_property())));
    for text in ["one", "2", "2.0", "three", "four", "5"] {
        target.set_value(property, s(text));
    }
    let told = told.borrow();
    assert_eq!((&told[0], &told[1]), (&vec![s("NaN"), s("2"), s("NaN"), s("5")], &told[0]));
    assert_eq!((&told[2], &told[3]), (&vec![s("0"), s("NaN"), s("2"), s("NaN"), s("5")], &told[2]));
}

/// Not a port: what a property that follows another one is given is given once, so that a value set since stays until there is another one to follow.
#[test]
fn a_property_that_follows_what_is_not_a_number_keeps_the_value_set_since() {
    for is_own in [true, false] {
        let target = Class2::new();
        if is_own {
            target.bind_to_own(Class2::length_property(), Class1::foo_property().as_property(), |object| number(object.get_value(Class1::foo_property())));
        } else {
            target.bind(Class2::length_property(), target.get_observable_with(Class1::foo_property(), number), crate::data::BindingPriority::LocalValue);
        }
        assert!(target.get_value(Class2::length_property()).is_nan());
        target.set_value(Class2::length_property(), 1.0);
        target.set_value(Class1::foo_property(), s("not a number either"));
        assert_eq!(target.get_value(Class2::length_property()), 1.0, "in one block: {is_own}");
        target.set_value(Class1::foo_property(), s("2"));
        assert_eq!(target.get_value(Class2::length_property()), 2.0, "in one block: {is_own}");
    }
}

/// A property that follows another one of its object in one block against a binding to an observable of it: the same changes in the same order, on
/// histories in which both properties are set, cleared and bound again.
#[test]
fn bind_to_own_does_what_a_binding_to_the_observable_does() {
    fn told_by(is_own: bool, seed: u64) -> Vec<String> {
        let target = Class2::new();
        let told: std::rc::Rc<std::cell::RefCell<Vec<String>>> = Default::default();
        let log = told.clone();
        target
            .property_changed(move |e| {
                let shown = |value: &dyn std::any::Any| value.downcast_ref::<String>().cloned();
                log.borrow_mut().push(format!("{} {:?} {:?} {:?}", e.property().name(), e.old_value().and_then(shown), shown(e.new_value()), e.priority()));
            })
            .detach();
        let bind = |target: &Class2| {
            if is_own {
                target.bind_to_own(Class2::bar_property(), Class1::foo_property().as_property(), |object| object.get_value(Class1::foo_property()) + "!");
            } else {
                let observable = target.get_observable_with(Class1::foo_property(), |value| value + "!");
                let _binding = target.bind(Class2::bar_property(), observable, crate::data::BindingPriority::LocalValue);
            }
        };
        let mut state = seed * 0x9E37_79B9;
        let mut below = move |end: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 16) % end
        };
        for _ in 0..40 {
            match below(8) {
                0 | 1 => bind(&target),
                2 => target.set_value(Class2::bar_property(), format!("set {}", below(3))),
                3 => target.clear_value(Class2::bar_property()),
                4 => target.clear_value(Class1::foo_property()),
                _ => target.set_value(Class1::foo_property(), format!("source {}", below(3))),
            }
            let line = format!("{} {}", target.get_value(Class2::bar_property()), target.property_changed_subscriber_count());
            told.borrow_mut().push(line);
        }
        let told = told.borrow().clone();
        told
    }
    for seed in 1..60 {
        assert_eq!(told_by(true, seed), told_by(false, seed), "seed {seed}");
    }
}
