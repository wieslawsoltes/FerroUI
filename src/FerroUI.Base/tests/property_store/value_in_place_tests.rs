//! A value that changes while it is the one that counts is written in its place: no other source of the property is looked at.

use super::super::Subject;
use crate::data::core::SinkRef;
use crate::data::{BindingExpressionBase, BindingPriority, BindingValue};
use crate::property_store::{FixedValueEntry, FrameType, IValueEntry, ImmediateValueFrame, ValueFrame, ValueFrameBase, TOLD_WITH_WHAT_FOLLOWS};
use crate::layout::{Layoutable, LayoutableImpl};
use crate::reactive::IDisposable;
use crate::styling::test_support::Class1;
use crate::{ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, FerroObjectImplExt, StyledElementImpl, VisualImpl};
use crate::{BoxedValue, FerroObject, FerroProperty, FerroPropertyChangedEventArgs, Size, StyledPropertyOptions};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// A frame that counts how often it is looked at.
struct Looked {
    base: ValueFrameBase,
    looks: Cell<u32>,
}

impl ValueFrame for Looked {
    fn base(&self) -> &ValueFrameBase {
        &self.base
    }

    fn get_is_active(&self) -> (bool, bool) {
        self.looks.set(self.looks.get() + 1);
        (true, false)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

type Source = Subject<BindingValue<f64>>;

#[test]
fn a_changed_value_is_written_in_its_place_only_where_it_is_the_one_that_counts() {
    let property = Class1::double_property();
    let element = Class1::new();
    let told: Rc<RefCell<Vec<(f64, f64, BindingPriority)>>> = Rc::default();
    let tells = told.clone();
    let subscription = element.property_changed_for(property.id(), move |change| {
        let (old, new) = change.get_old_and_new_value::<f64>();
        tells.borrow_mut().push((old, new, change.priority()));
    });
    element.set_value(property, 1.0);
    let (lower, upper): (Source, Source) = (Subject::new(), Subject::new());
    let first = element.bind_value(property, lower.observable(), BindingPriority::Animation);
    let second = element.bind_value(property, upper.observable(), BindingPriority::Animation);
    lower.on_next(BindingValue::new(10.0));
    lower.on_next(BindingValue::new(11.0));
    upper.on_next(BindingValue::new(20.0));
    upper.on_next(BindingValue::new(21.0));
    // Nobody listens to a source whose value was replaced by that of another one: this one is not heard.
    lower.on_next(BindingValue::new(12.0));
    element.set_value(property, 2.0);
    upper.on_next(BindingValue::new(22.0));
    assert_eq!(element.get_base_value(property), Some(2.0));
    // A source without a value gives the default one, and counts as before.
    upper.on_next(BindingValue::unset());
    lower.on_next(BindingValue::new(13.0));
    upper.on_next(BindingValue::new(23.0));
    // The one below counts again, with the last value it was heard with.
    second.dispose();
    lower.on_next(BindingValue::new(14.0));
    first.dispose();
    let above = BindingPriority::Animation;
    assert_eq!(
        told.take().into_iter().filter(|(old, new, _)| old != new).collect::<Vec<_>>(),
        [
            (0.0, 1.0, BindingPriority::LocalValue),
            (1.0, 10.0, above),
            (10.0, 11.0, above),
            (11.0, 20.0, above),
            (20.0, 21.0, above),
            (21.0, 22.0, above),
            (22.0, 0.0, above),
            (0.0, 23.0, above),
            (23.0, 11.0, above),
            (11.0, 14.0, above),
            (14.0, 2.0, BindingPriority::LocalValue),
        ]
    );
    drop(subscription);
}

#[test]
fn a_value_below_an_animation_is_not_written_in_the_place_of_the_animated_one() {
    let property = Class1::double_property();
    let element = Class1::new();
    let (below, above): (Source, Source) = (Subject::new(), Subject::new());
    let _style = element.bind_value(property, below.observable(), BindingPriority::Style);
    below.on_next(BindingValue::new(1.0));
    let animation = element.bind_value(property, above.observable(), BindingPriority::Animation);
    let values = || (element.get_value(property), element.get_base_value(property));
    above.on_next(BindingValue::new(10.0));
    assert_eq!(values(), (10.0, Some(1.0)));
    // The value of a style is still heard below an animation, which it does not change.
    below.on_next(BindingValue::new(2.0));
    assert_eq!(values(), (10.0, Some(2.0)));
    above.on_next(BindingValue::new(11.0));
    assert_eq!(values(), (11.0, Some(2.0)));
    below.on_next(BindingValue::new(3.0));
    animation.dispose();
    assert_eq!(values(), (3.0, Some(3.0)));
    below.on_next(BindingValue::new(4.0));
    assert_eq!(values(), (4.0, Some(4.0)));
}

#[test]
fn a_value_that_counts_changes_without_a_look_at_the_others() {
    let property = Class1::double_property();
    let element = Class1::new();
    let below = Rc::new(Looked { base: ValueFrameBase::new(BindingPriority::Style, FrameType::Style), looks: Cell::new(0) });
    below.base().add(Rc::new(FixedValueEntry { property: property.as_property(), value: Rc::new(1.0) }));
    element.values().add_frame(&element, below.clone());
    let source: Source = Subject::new();
    let animation = element.bind_value(property, source.observable(), BindingPriority::Animation);
    source.on_next(BindingValue::new(10.0));
    below.looks.set(0);

    for value in 11..20 {
        source.on_next(BindingValue::new(f64::from(value)));
        assert_eq!(element.get_value(property), f64::from(value));
    }
    assert_eq!(below.looks.get(), 0);
    assert_eq!(element.get_base_value(property), Some(1.0));
    animation.dispose();
    assert_eq!(element.get_value(property), 1.0);
}

/// A binding of a property that counts how often it is asked for its priority.
struct Asked(&'static FerroProperty, BindingPriority, Cell<u32>);

impl IDisposable for Asked {
    fn dispose(&self) {}
}

impl IValueEntry for Asked {
    fn property(&self) -> &'static FerroProperty {
        self.0
    }

    fn has_value(&self) -> bool {
        false
    }

    fn try_get_value(&self, _: &mut dyn Any) -> bool {
        false
    }

    fn get_value_boxed(&self) -> Option<BoxedValue> {
        None
    }

    fn unsubscribe(&self) {}
}

impl BindingExpressionBase for Asked {
    fn priority(&self) -> BindingPriority {
        self.2.set(self.2.get() + 1);
        self.1
    }

    fn target_property(&self) -> Option<&'static FerroProperty> {
        Some(self.0)
    }

    fn default_priority(&self) -> BindingPriority {
        self.1
    }

    fn is_data_validation_enabled(&self) -> bool {
        false
    }

    fn attach(&self, _: SinkRef, _: Option<Weak<ImmediateValueFrame>>, _: &FerroObject, _: &'static FerroProperty, _: BindingPriority) {}

    fn start(&self, _: bool) {}

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[test]
fn a_binding_is_asked_once_for_its_priority() {
    let element = Class1::new();
    for priority in [BindingPriority::LocalValue, BindingPriority::Style] {
        let asked = Rc::new(Asked(Class1::double_property().as_property(), priority, Cell::new(0)));
        let binding: Rc<dyn BindingExpressionBase> = asked.clone();
        element.values().on_expression_changed(&element, &binding, false, false);
        assert_eq!(asked.2.get(), 1);
        element.values().on_expression_completed(&element, &binding);
        assert_eq!(asked.2.get(), 2);
    }
}

/// A change is told with what a property does before and after it, and with nothing else for one that does nothing: in a slot and in an effective value.
#[test]
fn only_a_property_that_announces_or_is_inherited_does_more_than_tell() {
    crate::ferro_thread_local! {
        static SEEN: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    }
    fn announce(_: &FerroObject, begins: bool) {
        SEEN.with_borrow_mut(|seen| seen.push(if begins { "begins" } else { "ends" }));
    }
    let options = || StyledPropertyOptions::new(0.0);
    let plain = FerroProperty::register_with::<Class1, f64>("ToldAlone", options());
    let announced = FerroProperty::register_with::<Class1, f64>("ToldAnnounced", options().notifying(announce));
    let inherited = FerroProperty::register_with::<Class1, f64>("ToldInherited", options().inherits(true));
    for (property, more, seen) in [(plain, 0, vec!["told"]), (announced, 1, vec!["begins", "told", "ends"]), (inherited, 1, vec!["told"])] {
        let element = Class1::new();
        let subscription = element.property_changed_for(property.id(), |_| SEEN.with_borrow_mut(|seen| seen.push("told")));
        let change = |value: f64| {
            let before = TOLD_WITH_WHAT_FOLLOWS.get();
            SEEN.take();
            element.set_value(property, value);
            assert_eq!((TOLD_WITH_WHAT_FOLLOWS.get() - before, SEEN.take()), (more, seen.clone()), "{} to {value}", property.name());
        };
        change(1.0);
        change(2.0);
        // A local value over one of a style is an effective value.
        element.set_value_with_priority(property, 5.0, BindingPriority::Style);
        assert!(element.values().get_effective_value(property.as_property()).is_some());
        change(3.0);
        subscription.dispose();
    }
}

crate::ferro_thread_local! {
    static HEARD: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

fn heard(who: &'static str) {
    HEARD.with_borrow_mut(|heard| heard.push(who));
}

/// A control whose class hears the changes of its properties.
#[repr(C)]
struct Hearing {
    base: Layoutable,
}

ferro_class!(Hearing: Layoutable);
ferro_impl_classes!(Hearing: StyledElementImpl, VisualImpl, LayoutableImpl);

#[crate::ferro_override]
impl FerroObjectImpl for Hearing {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        if change.property().name().starts_with("Heard") {
            heard("class");
        }
    }
}

/// A change of a property that announces nothing and that nobody inherits is told at once, and to all who hear it: the class of the object, the handlers of
/// the property, its effect on the layout, and those who listen to the object, also a handler and a listener that come while it is told. For one that
/// announces its changes the same is heard.
#[test]
fn a_change_told_at_once_reaches_all_who_hear_it() {
    fn announce(_: &FerroObject, _: bool) {}
    let plain = FerroProperty::register::<Hearing, f64>("HeardAtOnce", 0.0);
    let announced = FerroProperty::register_with::<Hearing, f64>("HeardAnnounced", StyledPropertyOptions::new(0.0).notifying(announce));
    for (property, more) in [(plain, 0), (announced, 1)] {
        Layoutable::affects_measure::<Hearing>(&[property.as_property()]);
        for is_effective in [false, true] {
            let element = instantiate(Hearing { base: Layoutable::construct() });
            element.set_value(property, 1.0);
            if is_effective {
                // A local value over one of a style is an effective value.
                element.set_value_with_priority(property, 100.0, BindingPriority::Style);
            }
            assert_eq!(element.values().get_effective_value(property.as_property()).is_some(), is_effective);
            let change = |value: f64| {
                element.measure(Size::new(10.0, 10.0));
                assert!(element.is_measure_valid());
                HEARD.take();
                let before = TOLD_WITH_WHAT_FOLLOWS.get();
                element.set_value(property, value);
                assert_eq!(TOLD_WITH_WHAT_FOLLOWS.get() - before, more, "{}", property.name());
                assert_eq!((element.is_measure_valid(), element.get_value(property)), (false, value), "{}", property.name());
                HEARD.take()
            };
            assert_eq!(change(2.0), ["class"]);
            let newcomers = Rc::new(RefCell::new(None));
            let (comes, weak) = (newcomers.clone(), element.downgrade());
            let first = property.as_property().changed().add_class_handler::<Hearing>(move |_, _| {
                heard("handler");
                if comes.borrow().is_none() {
                    let element = weak.upgrade().expect("it is told");
                    let handler = property.as_property().changed().add_class_handler::<Hearing>(|_, _| heard("second handler"));
                    *comes.borrow_mut() = Some((handler, element.property_changed_for(property.id(), |_| heard("listener"))));
                }
            });
            // The first listener of the object is there before those who listen to it are told. The handlers are those of the beginning.
            assert_eq!(change(3.0), ["class", "handler", "listener"], "{}, {is_effective}", property.name());
            assert_eq!(change(4.0), ["class", "handler", "second handler", "listener"], "{}, {is_effective}", property.name());
            drop((first, newcomers.take()));
            assert_eq!(change(5.0), ["class"]);
        }
    }
}
