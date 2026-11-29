//! Public-contract regressions for releasing temporary current-value overrides.

use crate::data::BindingPriority;
use crate::diagnostics::FerroObjectDiagnosticExtensions;
use crate::reactive::{IObserver, LightweightSubject, Subscription};
use crate::threading::Dispatcher;
use crate::Visual;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[test]
fn restoring_current_value_preserves_the_latest_local_input_beneath_an_animation() {
    let _dispatcher = Dispatcher::unit_test_scope();
    let visual = Visual::new();
    let property = Visual::opacity_property();
    visual.set_opacity(0.2);
    let animation = Subscription::new(
        visual
            .set_value_with_priority(property, 0.6, BindingPriority::Animation)
            .unwrap(),
    );
    let previous = visual.opacity();
    visual.set_current_value(property, 0.9);
    visual.set_opacity(0.4);
    assert_eq!(visual.opacity(), 0.9);
    assert_eq!(visual.get_local_value(property), Some(0.4));

    let seen = Rc::new(RefCell::new(Vec::new()));
    let changes = seen.clone();
    let _subscription = Subscription::new(visual.property_changed(move |change| {
        if change.property() == property.as_property() {
            changes
                .borrow_mut()
                .push(change.get_old_and_new_value::<f64>().1);
        }
    }));
    visual.restore_current_value(property, previous);
    assert_eq!(visual.opacity(), 0.6);
    assert_eq!(*seen.borrow(), [0.6]);
    assert!(!visual
        .get_diagnostic(property.as_property())
        .is_overridden_current_value());
    drop(animation);
    assert_eq!(visual.opacity(), 0.4);
    assert_eq!(visual.get_local_value(property), Some(0.4));
}

#[test]
fn restoring_current_value_reveals_active_or_removed_frame_sources() {
    let _dispatcher = Dispatcher::unit_test_scope();
    let property = Visual::opacity_property();
    for priority in [
        BindingPriority::Animation,
        BindingPriority::StyleTrigger,
        BindingPriority::Template,
        BindingPriority::Style,
    ] {
        for remove_before_restore in [false, true] {
            let visual = Visual::new();
            let mut source = Some(Subscription::new(
                visual
                    .set_value_with_priority(property, 0.6, priority)
                    .unwrap(),
            ));
            visual.set_current_value(property, 0.9);
            if remove_before_restore {
                source.take();
            }
            let seen = Rc::new(RefCell::new(Vec::new()));
            let changes = seen.clone();
            let _subscription = Subscription::new(visual.property_changed(move |change| {
                if change.property() == property.as_property() {
                    changes
                        .borrow_mut()
                        .push(change.get_old_and_new_value::<f64>().1);
                }
            }));
            visual.restore_current_value(property, 0.6);
            let restored = if remove_before_restore { 1.0 } else { 0.6 };
            assert_eq!(visual.opacity(), restored, "{priority:?}");
            assert_eq!(
                *seen.borrow(),
                [restored],
                "only the live source is published"
            );
            assert!(!visual
                .get_diagnostic(property.as_property())
                .is_overridden_current_value());
            source.take();
            assert_eq!(visual.opacity(), 1.0);
            assert!(!visual.is_set(property.as_property()));
            assert!(visual.get_local_value(property).is_none());

            let _new_style = Subscription::new(
                visual
                    .set_value_with_priority(property, 0.3, BindingPriority::Style)
                    .unwrap(),
            );
            assert_eq!(visual.opacity(), 0.3);
        }
    }
}

#[test]
fn restoring_current_value_preserves_a_live_local_observable_binding() {
    let _dispatcher = Dispatcher::unit_test_scope();
    let visual = Visual::new();
    let property = Visual::opacity_property();
    let source = LightweightSubject::<f64>::new();
    let _binding = Subscription::new(visual.bind(
        property,
        Rc::new(source.clone()),
        BindingPriority::LocalValue,
    ));
    source.on_next(0.2);
    let previous = visual.get_local_value(property).unwrap();
    visual.set_current_value(property, 0.9);
    visual.restore_current_value(property, previous);
    assert_eq!(visual.opacity(), 0.2);
    assert_eq!(visual.get_local_value(property), Some(0.2));
    assert!(!visual
        .get_diagnostic(property.as_property())
        .is_overridden_current_value());
    assert!(visual.has_local_value_binding(property.as_property()));
    assert!(source.has_observers());
    source.on_next(0.4);
    assert_eq!(visual.opacity(), 0.4);
}

#[test]
fn restoring_current_value_preserves_reentrant_application_writes() {
    let _dispatcher = Dispatcher::unit_test_scope();
    let visual = Visual::new();
    let property = Visual::opacity_property();
    let _style = Subscription::new(
        visual
            .set_value_with_priority(property, 0.6, BindingPriority::Style)
            .unwrap(),
    );
    visual.set_current_value(property, 0.9);
    let weak = visual.downgrade();
    let armed = Cell::new(true);
    let _subscription = Subscription::new(visual.property_changed(move |change| {
        if change.property() == property.as_property() && armed.replace(false) {
            let visual = weak.upgrade().unwrap();
            assert_eq!(visual.opacity(), 0.6);
            visual.set_current_value(property, 0.4);
        }
    }));
    visual.restore_current_value(property, 0.6);
    assert_eq!(visual.opacity(), 0.4);
    assert!(visual
        .get_diagnostic(property.as_property())
        .is_overridden_current_value());
}
