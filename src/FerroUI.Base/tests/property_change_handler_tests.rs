//! The properties a class names for its `on_property_changed` (`PropertyChangeHandler`,
//! desktop-performance.md section 9.59).

use super::*;
use crate::animation::Animatable;
use crate::data::BindingPriority;
use crate::input::InputElement;
use crate::layout::Layoutable;
use crate::styling::ThemeVariant;
use crate::PropertyChangeHandler as Handler;
use crate::*;

const HANDLERS: [Handler; 6] = [
    Handler::Animatable,
    Handler::StyledElement,
    Handler::Visual,
    Handler::Layoutable,
    Handler::InputElement,
    Handler::Control,
];

fn handlers_of(property: &'static FerroProperty) -> Vec<Handler> {
    HANDLERS.into_iter().filter(|handler| property.has_change_handler(*handler)).collect()
}

test_class!(Class1: FerroObject);

impl Class1 {
    ferro_property!(pub fn foo_property() -> StyledProperty<String> {
        FerroProperty::register::<Class1, _>("Foo", s("foodefault"))
    });

    ferro_property!(pub fn bar_property() -> StyledProperty<String> {
        FerroProperty::register::<Class1, _>("Bar", s("bardefault"))
    });
}

test_class!(Class2: FerroObject);

impl Class2 {
    ferro_property!(pub fn foo_property() -> StyledProperty<String> {
        Class1::foo_property().add_owner::<Class2>()
    });
}

fn change_of<'a>(
    sender: &'a FerroObject,
    property: &'static FerroProperty,
    old_value: &'a String,
    new_value: &'a String,
) -> FerroPropertyChangedEventArgs<'a> {
    FerroPropertyChangedEventArgs::new(sender, property, Some(old_value), new_value, BindingPriority::LocalValue, true)
}

#[test]
fn a_class_names_the_properties_its_handler_reacts_to() {
    InputElement::TYPE.ensure_class_init();

    assert_eq!(handlers_of(Animatable::transitions_property().as_property()), [Handler::Animatable]);
    assert_eq!(handlers_of(StyledElement::theme_property().as_property()), [Handler::StyledElement]);
    assert_eq!(
        handlers_of(ThemeVariant::actual_theme_variant_property().as_property()),
        [Handler::StyledElement, Handler::Visual]
    );
    assert_eq!(
        handlers_of(Visual::is_visible_property().as_property()),
        [Handler::Visual, Handler::Layoutable, Handler::InputElement]
    );
    assert_eq!(handlers_of(Visual::shadow_property().as_property()), [Handler::Visual]);
    assert_eq!(handlers_of(Visual::flow_direction_property().as_property()), [Handler::Visual]);
    assert_eq!(handlers_of(InputElement::is_focused_property().as_property()), [Handler::InputElement]);
    assert_eq!(handlers_of(InputElement::is_pointer_over_property().as_property()), [Handler::InputElement]);
    assert_eq!(
        handlers_of(InputElement::is_keyboard_focus_within_property().as_property()),
        [Handler::InputElement]
    );

    // What changes with every arrange and every frame of an animation is named by none of
    // the classes of this crate: their handlers return before they compare.
    for property in [
        Visual::bounds_property().as_property(),
        Visual::opacity_property().as_property(),
        Layoutable::width_property().as_property(),
        Layoutable::margin_property().as_property(),
        StyledElement::data_context_property().as_property(),
    ] {
        assert!(handlers_of(property).is_empty(), "{}", property.name());
    }
}

/// The handlers are listed as their classes derive from each other, so that the bits up to one of them are those of its class and of the base classes.
#[test]
fn one_question_is_for_a_class_and_its_base_classes() {
    InputElement::TYPE.ensure_class_init();

    let classes = [Animatable::TYPE, StyledElement::TYPE, Visual::TYPE, Layoutable::TYPE, InputElement::TYPE];
    for (lower, upper) in classes.iter().zip(&classes[1..]) {
        let mut bases = std::iter::successors(upper.base_type(), |class| class.base_type());
        assert!(bases.any(|class| std::ptr::eq(class, *lower)), "{} derives from {}", upper.name(), lower.name());
    }

    let properties = [
        Animatable::transitions_property().as_property(),
        StyledElement::theme_property().as_property(),
        ThemeVariant::actual_theme_variant_property().as_property(),
        Visual::shadow_property().as_property(),
        Visual::is_visible_property().as_property(),
        InputElement::is_focused_property().as_property(),
        Visual::opacity_property().as_property(),
    ];
    for (last, handler) in HANDLERS.into_iter().enumerate() {
        for property in properties {
            // Not the transitions, the first of the list: they are looked for on their own.
            let any = HANDLERS[1..].iter().take(last).any(|handler| property.has_change_handler(*handler));
            assert_eq!(property.change_handlers() & handler.bits_up_to() != 0, any, "{handler:?} and {}", property.name());
        }
    }
}

#[test]
fn a_property_added_to_another_owner_is_named_with_the_property_it_was_added_from() {
    let source = Class1::foo_property().as_property();
    let added = Class2::foo_property().as_property();
    assert!(handlers_of(source).is_empty());
    assert!(handlers_of(added).is_empty());

    Handler::Control.reacts_to(&[added]);
    assert_eq!(handlers_of(source), [Handler::Control]);
    assert_eq!(handlers_of(added), [Handler::Control]);

    // Named twice, and from the other side.
    Handler::Control.reacts_to(&[source, added]);
    Handler::Layoutable.reacts_to(&[source]);
    assert_eq!(handlers_of(source), [Handler::Layoutable, Handler::Control]);
    assert_eq!(handlers_of(added), [Handler::Layoutable, Handler::Control]);

    assert!(handlers_of(Class1::bar_property().as_property()).is_empty());
}

#[test]
fn a_change_reaches_the_handlers_its_property_was_named_for() {
    let target = Class1::new();
    let sender: &FerroObject = &target;
    let (old_value, new_value) = (s("old"), s("new"));
    let named = Class1::foo_property().as_property();
    let other = Class1::bar_property().as_property();
    Handler::Control.reacts_to(&[named]);

    let change = change_of(sender, named, &old_value, &new_value);
    assert!(change.reaches(Handler::Control));
    assert!(change.is_for(Handler::Control, named));
    assert!(!change.is_for(Handler::Control, other));
    // A handler the property was not named for: a release build leaves it out, a debug build
    // runs its comparisons to check them against what its class named.
    assert_eq!(change.reaches(Handler::Visual), cfg!(debug_assertions));
    assert!(!change.is_for(Handler::Visual, other));

    let change = change_of(sender, other, &old_value, &new_value);
    assert_eq!(change.reaches(Handler::Control), cfg!(debug_assertions));
    assert!(!change.is_for(Handler::Control, named));
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "which its class did not name")]
fn a_handler_that_reacts_to_a_property_its_class_did_not_name_fails_in_a_debug_build() {
    let target = Class1::new();
    let sender: &FerroObject = &target;
    let (old_value, new_value) = (s("old"), s("new"));
    let other = Class1::bar_property().as_property();

    let change = change_of(sender, other, &old_value, &new_value);
    let _ = change.is_for(Handler::Control, other);
}

/// Forty classes, more than an object of the simplest application has and fewer than a large one changes a property on.
macro_rules! kinds {
    ($($name:ident)*) => {
        $(test_class!($name: Class1);)*

        fn one_of_each_kind() -> Vec<Ref<Class1>> {
            vec![$($name::new().upcast()),*]
        }
    };
}
kinds!(
    Kind0 Kind1 Kind2 Kind3 Kind4 Kind5 Kind6 Kind7 Kind8 Kind9 Kind10 Kind11 Kind12 Kind13 Kind14 Kind15 Kind16 Kind17 Kind18 Kind19
    Kind20 Kind21 Kind22 Kind23 Kind24 Kind25 Kind26 Kind27 Kind28 Kind29 Kind30 Kind31 Kind32 Kind33 Kind34 Kind35 Kind36 Kind37 Kind38 Kind39
);

#[test]
fn a_property_finds_its_handlers_once_for_each_class() {
    use crate::ferro_property::routes_made;
    use std::cell::RefCell;
    use std::rc::Rc;
    let all = one_of_each_kind();
    let told: Rc<RefCell<Vec<String>>> = Rc::default();
    let tells = told.clone();
    let of_all = Class1::bar_property().changed().add_class_handler::<Class1>(move |_, _| tells.borrow_mut().push(s("all")));
    let tells = told.clone();
    let _of_one = Class1::bar_property().changed().add_class_handler::<Kind7>(move |_, _| tells.borrow_mut().push(s("one")));
    let change = |value: &str| {
        let before = routes_made();
        for (number, item) in all.iter().enumerate() {
            item.set_value(Class1::bar_property(), s(value));
            assert_eq!(told.take().len(), 1 + usize::from(number == 7));
        }
        routes_made() - before
    };
    assert_eq!(change("first"), 40);
    assert_eq!(change("second"), 0);

    // Whoever goes takes all of them along.
    drop(of_all);
    let before = routes_made();
    for (number, item) in all.iter().enumerate() {
        item.set_value(Class1::bar_property(), s("third"));
        assert_eq!(told.take().len(), usize::from(number == 7));
    }
    assert_eq!(routes_made() - before, 40);
}

/// A thread has every property of the types it uses, and most of them never have a handler: there is room for handlers from the first one on, and what
/// the property answers is the same before it came and after it went.
#[test]
fn a_property_has_room_for_handlers_from_the_first_one_on() {
    use std::cell::RefCell;
    use std::rc::Rc;
    let property = FerroProperty::register::<Class1, _>("Unheard", 0);
    let observable = property.as_property().changed();
    let item = Class1::new();
    item.set_value(property, 1);
    assert!(!observable.has_observers() && !observable.has_room_for_handlers());

    let told: Rc<RefCell<Vec<(&str, i32)>>> = Rc::default();
    let tell = |who: &'static str| {
        let tells = told.clone();
        move |change: &FerroPropertyChangedEventArgs<'_>| tells.borrow_mut().push((who, change.get_new_value::<i32>()))
    };
    let first = observable.subscribe(tell("first"));
    assert!(observable.has_observers() && observable.has_room_for_handlers());
    let second = tell("second");
    let second = observable.add_class_handler::<Class1>(move |_, change| second(change));
    let other = tell("other");
    let other = observable.add_class_handler::<Class2>(move |_, change| other(change));
    item.set_value(property, 2);
    assert_eq!(told.take(), [("first", 2), ("second", 2)]);
    drop(first);
    item.set_value(property, 3);
    assert_eq!(told.take(), [("second", 3)]);
    drop((second, other));
    assert!(!observable.has_observers());
    item.set_value(property, 4);
    assert_eq!(told.take(), []);
    let _again = observable.subscribe(tell("again"));
    item.set_value(property, 5);
    assert_eq!(told.take(), [("again", 5)]);
    #[cfg(all(target_pointer_width = "64", not(feature = "language-binding")))]
    assert_eq!(std::mem::size_of::<PropertyChangedObservable>(), 16);
}

/// The handlers of a property may come and go while they are told: the last one that takes itself away is told to its end, and one that comes meanwhile
/// hears the next change.
#[test]
fn the_last_handler_may_take_itself_away_while_it_is_told() {
    use crate::reactive::Subscription;
    use std::cell::RefCell;
    use std::rc::Rc;
    let property = FerroProperty::register::<Class1, _>("LeftWhileTold", 0);
    let observable = property.as_property().changed();
    let told: Rc<RefCell<Vec<(&str, i32)>>> = Rc::default();
    let (itself, later): (Rc<RefCell<Option<Subscription>>>, Rc<RefCell<Option<Subscription>>>) = Default::default();
    let (tells, own, next) = (told.clone(), itself.clone(), later.clone());
    // It is released with the handler, which the call holds until it is over.
    let released = Rc::new(());
    let held = Rc::downgrade(&released);
    *itself.borrow_mut() = Some(observable.subscribe(move |change| {
        drop(own.take());
        assert!(!observable.has_observers());
        let heard = tells.clone();
        *next.borrow_mut() = Some(observable.subscribe(move |change| heard.borrow_mut().push(("later", change.get_new_value::<i32>()))));
        assert_eq!(Rc::strong_count(&released), 1);
        tells.borrow_mut().push(("itself", change.get_new_value::<i32>()));
    }));
    let item = Class1::new();
    item.set_value(property, 1);
    assert_eq!(told.take(), [("itself", 1)]);
    assert!(held.upgrade().is_none() && observable.has_observers());
    item.set_value(property, 2);
    assert_eq!(told.take(), [("later", 2)]);
    drop(later.take());
    item.set_value(property, 3);
    assert_eq!(told.take(), []);
}

/// What a binding of another language asks of a property has the same answer without a handler, and makes no room for any.
#[cfg(feature = "language-binding")]
#[test]
fn a_property_without_handlers_answers_a_binding_without_room_for_them() {
    let plain = FerroProperty::register::<Class1, _>("AskedPlain", 0).as_property();
    let inherited = FerroProperty::register_with::<Class1, _>("AskedInherited", StyledPropertyOptions::new(0).inherits(true)).as_property();
    let item = Class1::new();
    for property in [plain, inherited] {
        let (observable, class) = (property.changed(), Class1::TYPE);
        let answers = || {
            (
                observable.effects_on(class),
                observable.effects_on_class(class, property, |_| false),
                observable.settled_on_class(class, property, |_| false).map(|settled| (settled.effects, settled.unless.is_some(), settled.is_inherited)),
                observable.layers_on_class(class, property, |_| false).map(|layers| layers.len()),
                (observable.may_hear_inherited(class, property, |_| true), observable.may_hear_inherited(class, property, |_| false)),
                observable.hears_inherited(&item, property),
                observable.has_observers(),
            )
        };
        let without = answers();
        assert_eq!((without.0, without.6), (Some(0), false));
        assert_eq!(answers(), without, "the second time the answer is a kept one");
        assert!(!observable.has_room_for_handlers(), "{property}");
        // A handler that comes is part of the answers, and goes out of them again.
        let handler = observable.add_class_effect::<Class1>(2, |_, _| {});
        let with = answers();
        assert_eq!((with.0, with.4, with.5, with.6), (Some(2), (true, true), true, true));
        drop(handler);
        assert!(observable.has_room_for_handlers());
        assert_eq!(answers(), without, "{property}");
    }
}
