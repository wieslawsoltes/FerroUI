use crate::data::BindingPriority;
use crate::layout::Layoutable;
use crate::property_store::{TransitionRun, ValueStore};
use crate::{FerroObject, Ref, StyledProperty, Upcast};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// An element with transitions, and what it is told.
struct Animated {
    element: Ref<Layoutable>,
    told: Rc<RefCell<Vec<String>>>,
}

impl Animated {
    fn new() -> Self {
        let (element, told) = (Layoutable::new(), Rc::<RefCell<Vec<String>>>::default());
        let log = told.clone();
        element
            .property_changed(move |change| {
                log.borrow_mut().push(format!("{} {} {:?}", change.property().name(), change.get_new_value::<f64>(), change.priority()));
            })
            .detach();
        Self { element, told }
    }

    fn object(&self) -> &FerroObject {
        (*self.element).upcast()
    }

    fn store(&self) -> &ValueStore {
        self.object().values()
    }

    fn was_told(&self, told: &[&str]) {
        assert_eq!(self.told.take(), told);
    }
}

fn width() -> &'static StyledProperty<f64> {
    Layoutable::min_width_property()
}

fn height() -> &'static StyledProperty<f64> {
    Layoutable::min_height_property()
}

/// A run begins, goes on and ends with the value of its property alone: nothing looks for what gives the property its values, and the store keeps the entry.
#[test]
fn a_transition_that_runs_again_moves_nothing_in_the_store() {
    let of = Animated::new();
    of.element.set_min_width(1.0);
    of.was_told(&["MinWidth 1 LocalValue"]);
    let transition = TransitionRun::new(width());
    ValueStore::take_looks();
    for _ in 0..2 {
        transition.begins(of.object(), 5.0);
        assert!(of.store().is_animating(width().as_property()));
        transition.goes_on(of.object(), 6.0);
        assert_eq!((of.element.min_width(), of.element.get_base_value(width())), (6.0, Some(1.0)));
        assert_eq!(of.store().frames().len(), 1);
        transition.ends(of.object());
        assert!(!of.store().is_animating(width().as_property()));
        assert_eq!((of.element.min_width(), of.store().get_priority(width().as_property())), (1.0, BindingPriority::LocalValue));
        of.was_told(&["MinWidth 5 Animation", "MinWidth 6 Animation", "MinWidth 1 LocalValue"]);
        // A transition at rest counts as absent.
        assert_eq!(of.store().frames().len(), 0);
    }
    assert_eq!(ValueStore::take_looks(), 0);
    // A local value has a slot of its own beside it.
    of.element.set_min_height(3.0);
    assert!(of.store().has_inline_slot(height().as_property()));
}

/// The base value changes under a transition, and is the value when that ends.
#[test]
fn a_transition_ends_with_the_base_value_of_then() {
    let of = Animated::new();
    let below = of.element.set_value_with_priority(width(), 2.0, BindingPriority::Style).expect("a value that can end");
    let transition = TransitionRun::new(width());
    transition.begins(of.object(), 5.0);
    let base = || of.element.get_base_value(width());
    of.element.set_min_width(3.0);
    assert_eq!(base(), Some(3.0));
    of.store().clear_local_value(of.object(), width().as_property());
    assert_eq!(base(), Some(2.0));
    let other = of.element.set_value_with_priority(width(), 4.0, BindingPriority::StyleTrigger).expect("a value that can end");
    assert_eq!(base(), Some(4.0));
    transition.ends(of.object());
    of.was_told(&["MinWidth 2 Style", "MinWidth 5 Animation", "MinWidth 4 StyleTrigger"]);
    // The base value goes, which nobody hears: the end of the transition finds what is there then, and so does its next value.
    transition.begins(of.object(), 5.0);
    other.dispose();
    transition.ends(of.object());
    of.was_told(&["MinWidth 5 Animation", "MinWidth 2 Style"]);
    transition.begins(of.object(), 5.0);
    below.dispose();
    transition.goes_on(of.object(), 6.0);
    assert_eq!(base(), None);
    transition.ends(of.object());
    of.was_told(&["MinWidth 5 Animation", "MinWidth 6 Animation", "MinWidth 0 Unset"]);
    // Without a base value the property has its default again.
    let transition = TransitionRun::new(height());
    for _ in 0..2 {
        transition.begins(of.object(), 5.0);
        transition.ends(of.object());
        of.was_told(&["MinHeight 5 Animation", "MinHeight 0 Unset"]);
        assert!(!of.element.is_set(height().as_property()));
    }
}

/// Of several animations of a property the one that begins last gives it its value, also where its entry was in the store before that of another one.
#[test]
fn the_animation_that_begins_last_gives_the_value() {
    let of = Animated::new();
    let (first, second) = (TransitionRun::new(width()), TransitionRun::new(width()));
    first.begins(of.object(), 1.0);
    let other = of.element.set_value_with_priority(width(), 2.0, BindingPriority::Animation).expect("a value that can end");
    second.begins(of.object(), 3.0);
    of.was_told(&["MinWidth 1 Animation", "MinWidth 2 Animation", "MinWidth 3 Animation"]);
    // Under another one nobody hears that it ends.
    first.ends(of.object());
    of.was_told(&[]);
    first.begins(of.object(), 4.0);
    first.ends(of.object());
    second.ends(of.object());
    other.dispose();
    of.was_told(&["MinWidth 4 Animation", "MinWidth 3 Animation", "MinWidth 2 Animation", "MinWidth 0 Unset"]);
    // Two transitions of one property that begin one after the other keep their places from then on.
    of.element.set_min_width(9.0);
    of.was_told(&["MinWidth 9 LocalValue"]);
    let mut places = Vec::new();
    for _ in 0..3 {
        first.begins(of.object(), 5.0);
        second.begins(of.object(), 6.0);
        first.ends(of.object());
        second.ends(of.object());
        of.was_told(&["MinWidth 5 Animation", "MinWidth 6 Animation", "MinWidth 9 LocalValue"]);
        places.push(of.store().rare().frames.borrow().iter().map(|frame| std::rc::Rc::as_ptr(frame).cast::<()>()).collect::<Vec<_>>());
    }
    assert_eq!(places[1], places[2]);
}

/// A handler of the end of a transition begins it again, and one of its value ends it or takes it away.
#[test]
fn a_transition_begins_and_ends_while_a_change_of_it_is_told() {
    let of = Rc::new(Animated::new());
    of.element.set_min_width(1.0);
    let transition = TransitionRun::new(width());
    let next = Rc::new(Cell::new(0));
    let (weak, again, step) = (Rc::downgrade(&of), transition.clone(), next.clone());
    of.element
        .property_changed_for(width().as_property().id(), move |change| {
            let Some(of) = weak.upgrade() else { return };
            match (step.replace(0), change.get_new_value::<f64>()) {
                (1, _) => again.begins(of.object(), 7.0),
                (2, _) => again.ends(of.object()),
                (3, _) => of.store().remove_transition(of.object(), &again.entry()),
                _ => {}
            }
        })
        .detach();
    transition.begins(of.object(), 5.0);
    next.set(1);
    transition.ends(of.object());
    assert_eq!(of.element.min_width(), 7.0);
    next.set(2);
    transition.goes_on(of.object(), 8.0);
    assert_eq!(of.element.min_width(), 1.0);
    next.set(3);
    transition.begins(of.object(), 6.0);
    assert_eq!((of.element.min_width(), of.store().frames().len()), (1.0, 0));
    transition.begins(of.object(), 4.0);
    assert_eq!(of.element.min_width(), 4.0);
    // It goes while it runs.
    of.store().remove_transition(of.object(), &transition.entry());
    assert_eq!((of.element.min_width(), of.store().is_animating(width().as_property())), (1.0, false));
}
