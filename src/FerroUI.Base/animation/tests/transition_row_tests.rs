//! Transitions as rows of the table of their clock: they do what a transition that is applied for each change does.

use super::tick_tests::{growing, Frames, Ticks};
use super::*;
use crate::animation::easings::{CubicEaseIn, Easing, IEasing, LinearEasing, SharedEasing};
use crate::animation::transitions::DoubleTransition;
use crate::animation::{Transition, TransitionBase, TransitionBaseImpl, TransitionInstance, TransitionRow, TransitionSteps, TransitionTime, Transitions};
use crate::data::BindingPriority;
use crate::reactive::Observable;

/// Has a transition applied for every change: by itself, which makes a row for each, or as the reference does, an observable of the progress, one of the
/// values and a binding.
struct Applied {
    transition: Ref<DoubleTransition>,
    is_bound: bool,
}

impl ITransition for Applied {
    fn apply(&self, control: &Animatable, clock: Rc<dyn IClock>, old_value: &BoxedValue, new_value: &BoxedValue) -> Rc<dyn IDisposable> {
        let transition = &self.transition;
        if !self.is_bound {
            return transition.apply(control, clock, old_value, new_value);
        }
        let value = |value: &BoxedValue| {
            let value: &dyn AnyValue = &**value;
            *value.downcast_ref::<f64>().expect("a number")
        };
        let (from, to) = (value(old_value), value(new_value));
        let progress = TransitionInstance::new(clock, transition.delay(), transition.duration());
        let values = DoubleTransition::do_transition(transition, progress, from, to);
        control.bind(self.property().as_styled::<f64>().expect("a number"), values, BindingPriority::Animation)
    }

    fn property(&self) -> &'static FerroProperty {
        self.transition.property().expect("it has one")
    }

    fn set_property(&self, value: &'static FerroProperty) {
        self.transition.set_property(Some(value));
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Row,
    Applied,
    Bound,
}

impl Border {
    ferro_property!(pub fn limited_property() -> StyledProperty<f64> {
        FerroProperty::register_with::<Border, _>("Limited", StyledPropertyOptions::new(1.0).validate(|value| *value <= 0.5 || *value == 1.0))
    });
}

const ELEMENTS: usize = 3;

/// Elements with a transition of one kind, on a clock of their own, and all that is told of the property.
struct World {
    clock: Rc<Ticks>,
    root: Ref<TestRoot>,
    borders: Vec<Ref<Border>>,
    transition: Ref<DoubleTransition>,
    item: Rc<dyn ITransition>,
    all: Vec<Transitions>,
    property: &'static StyledProperty<f64>,
    below: Vec<Option<Rc<dyn IDisposable>>>,
    above: Vec<Option<Rc<dyn IDisposable>>>,
    told: Rc<RefCell<Vec<(usize, String)>>>,
}

impl World {
    fn new(way: Way, property: &'static StyledProperty<f64>) -> World {
        let (clock, root) = (Rc::new(Ticks::default()), TestRoot::new());
        let as_clock: Rc<dyn IClock> = clock.clone();
        root.set_clock(Some(as_clock));
        let transition = DoubleTransition::with_property(property.as_property(), seconds(1.0));
        let item: Rc<dyn ITransition> = match way {
            Way::Row => (&transition).into(),
            _ => Rc::new(Applied { transition: transition.clone(), is_bound: way == Way::Bound }),
        };
        let told: Rc<RefCell<Vec<(usize, String)>>> = Rc::default();
        let all: Vec<_> = (0..ELEMENTS).map(|_| Transitions::from_items([item.clone()])).collect();
        let borders: Vec<_> = (0..ELEMENTS).map(|_| Border::new()).collect();
        for (at, border) in borders.iter().enumerate() {
            root.set_child(border);
            border.set_transitions(Some(all[at].clone()));
            let tells = told.clone();
            drop(border.property_changed_for(property.id(), move |change| {
                tells.borrow_mut().push((at, format!("{:?} {:?}", change.get_new_value::<f64>(), change.priority())));
            }).detach());
        }
        let nothing = || (0..ELEMENTS).map(|_| None).collect::<Vec<_>>();
        World { clock, root, borders, transition, item, all, property, below: nothing(), above: nothing(), told }
    }

    fn runs(&self, at: usize) -> bool {
        self.borders[at].is_animating(self.property.as_property())
    }

    fn act(&mut self, what: u64, at: usize, value: f64, time: f64) {
        let (border, property) = (&self.borders[at], self.property);
        let instead = |place: &mut Option<Rc<dyn IDisposable>>, next: Option<Rc<dyn IDisposable>>| {
            if let Some(before) = std::mem::replace(place, next) {
                before.dispose();
            }
        };
        match what {
            0..=6 => self.clock.at(time),
            7..=9 => border.set_value(property, value),
            10 => border.clear_value(property),
            11 => instead(&mut self.below[at], border.set_value_with_priority(property, value, BindingPriority::Style)),
            12 => instead(&mut self.below[at], None),
            13 => instead(&mut self.above[at], border.set_value_with_priority(property, value, BindingPriority::Animation)),
            14 | 15 => instead(&mut self.above[at], None),
            16 => match border.get_visual_parent() {
                Some(_) => self.root.remove_child(border),
                None => self.root.set_child(border),
            },
            17 => self.transition.set_duration(seconds(value)),
            18 => self.transition.set_delay(seconds(0.5 * value)),
            19 if value > 0.4 => self.transition.set_easing(Easing::new(CubicEaseIn::new())),
            19 => self.transition.set_easing(Easing::default()),
            _ if self.all[at].count() > 0 => self.all[at].remove_at(0),
            _ => self.all[at].add(self.item.clone()),
        }
    }

    fn state(&self) -> String {
        let of = |border: &Ref<Border>| {
            let property = self.property;
            format!("{:?} over {:?}, {}; ", border.get_value(property), border.get_base_value(property), border.is_animating(property.as_property()))
        };
        self.borders.iter().map(of).collect::<String>() + if self.clock.all.has_observers() { "ticks" } else { "rests" }
    }
}

#[test]
fn a_row_does_what_a_binding_of_the_values_does() {
    start();
    for property in [Visual::opacity_property(), Layoutable::width_property(), Border::limited_property()] {
        let values = if property.id() == Layoutable::width_property().id() { [f64::NAN, 0.0, 10.0, 0.5] } else { [1.0, 0.0, 0.5, 0.25] };
        for seed in 0..60u64 {
            let mut worlds = [Way::Row, Way::Applied, Way::Bound].map(|way| (way, World::new(way, property)));
            let (mut chance, mut time) = (seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, 0.0);
            for step in 0..120 {
                chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
                let (what, at, value) = ((chance >> 32) % 21, (chance >> 40) as usize % ELEMENTS, values[(chance >> 48) as usize % 4]);
                let value = if (17..=19).contains(&what) { [0.0, 0.5, 1.0, 0.75][(chance >> 48) as usize % 4] } else { value };
                time += [0.0, 0.125, 0.25, 0.5][(chance >> 52) as usize % 4];
                // One that is replaced goes on where it is, so that the values in between are not told.
                let is_replaced = what > 6 && worlds[2].1.runs(at);
                let found = worlds.each_mut().map(|(_, world)| {
                    world.told.take();
                    world.act(what, at, value, time);
                    (world.state(), world.told.take())
                });
                let context = format!("{} {seed}, step {step}: {what} on {at}, {value} at {time}", property.name());
                assert_eq!(found[1], found[2], "applied, {context}");
                assert_eq!(found[0].0, found[2].0, "the row, {context}");
                if !is_replaced {
                    assert_eq!(found[0].1, found[2].1, "the row, {context}");
                }
            }
        }
    }
}

/// The history that the random one above found (`Width`, 55): the value goes that a transition from `NaN` runs to, while it waits for its delay. The base value
/// is looked for with the next value of the transition that is another one, and `NaN` again is none.
#[test]
fn a_transition_from_what_is_not_a_number_finds_that_its_base_value_went() {
    start();
    for way in [Way::Row, Way::Applied, Way::Bound] {
        let mut world = World::new(way, Layoutable::width_property());
        let mut after = |what: u64, value: f64, time: f64| {
            world.act(what, 0, value, time);
            world.state().split("; ").next().map(str::to_owned).expect("the first element")
        };
        after(18, 1.0, 0.0);
        assert_eq!(after(11, 0.5, 0.0), "NaN over Some(0.5), true", "{way:?} begins");
        assert_eq!(after(12, 0.0, 0.0), "NaN over Some(0.5), true", "{way:?}, the value goes");
        for time in [1.0, 1.25] {
            assert_eq!(after(0, 0.0, time), "NaN over Some(0.5), true", "{way:?} waits at {time}");
        }
        assert_eq!(after(0, 0.0, 1.75), "0.5 over None, true", "{way:?} has another value");
        // From there it goes back to the value of a width that is not set, which is a run of its own.
        let last = [2.5, 3.0, 5.0, 7.0].map(|time| after(0, 0.0, time));
        assert_eq!(last[3], "NaN over None, false", "{way:?} is over: {last:?}");
    }
}

/// Counts what a transition is asked for.
struct Asked {
    item: Rc<dyn ITransition>,
    applied: Cell<usize>,
    rows: Cell<usize>,
}

impl ITransition for Asked {
    fn apply(&self, control: &Animatable, clock: Rc<dyn IClock>, old_value: &BoxedValue, new_value: &BoxedValue) -> Rc<dyn IDisposable> {
        self.applied.set(self.applied.get() + 1);
        self.item.apply(control, clock, old_value, new_value)
    }

    fn new_row(&self) -> Option<Rc<TransitionRow>> {
        self.rows.set(self.rows.get() + 1);
        self.item.new_row()
    }

    fn time(&self) -> Option<TransitionTime> {
        self.item.time()
    }

    fn property(&self) -> &'static FerroProperty {
        self.item.property()
    }

    fn set_property(&self, value: &'static FerroProperty) {
        self.item.set_property(value);
    }
}

#[test]
fn all_runs_of_a_transition_are_one_row_and_all_that_start_in_a_frame_one_subscription() {
    let asked = Rc::new(Asked { item: opacity(1.0).into(), applied: Cell::new(0), rows: Cell::new(0) });
    let (clock, _root, borders) = elements::<50>(&Transitions::from_items([asked.clone() as Rc<dyn ITransition>]));
    assert_eq!(asked.rows.get(), 0, "an element that never changes has none");
    for turn in 0..6 {
        for border in &borders {
            border.set_opacity(f64::from(turn % 2) * 0.5);
        }
        let time = f64::from(turn);
        // Every other run is replaced while it goes on, the others end.
        clock.at(time);
        clock.at(time + if turn % 2 == 0 { 0.5 } else { 1.0 });
    }
    assert_eq!((asked.applied.get(), asked.rows.get()), (0, 50));
    assert_eq!(clock.subscribed.get(), 6);
    assert!(borders.iter().all(|border| border.opacity() == 0.5) && !clock.all.has_observers());
}

fn opacity(seconds_: f64) -> Ref<DoubleTransition> {
    DoubleTransition::with_property(Visual::opacity_property(), seconds(seconds_))
}

/// Elements in a tree with transitions, on a clock the test ticks.
fn elements<const N: usize>(transitions: &Transitions) -> (Rc<Ticks>, Ref<TestRoot>, [Ref<Border>; N]) {
    let (clock, root) = (Rc::new(Ticks::default()), TestRoot::new());
    let as_clock: Rc<dyn IClock> = clock.clone();
    root.set_clock(Some(as_clock));
    let borders = std::array::from_fn(|_| {
        let border = Border::new();
        border.set_transitions(Some(transitions.clone()));
        root.set_child(&border);
        border
    });
    (clock, root, borders)
}

fn tells(border: &Ref<Border>) -> Rc<RefCell<Vec<f64>>> {
    let told: Rc<RefCell<Vec<f64>>> = Rc::default();
    let tells = told.clone();
    drop(border.property_changed_for(Visual::opacity_property().id(), move |change| {
        if change.is_effective_value_change() {
            tells.borrow_mut().push(change.get_new_value::<f64>());
        }
    }).detach());
    told
}

#[test]
fn a_transition_waits_for_its_delay_and_goes_by_its_easing() {
    let transition = opacity(1.0);
    transition.set_delay(seconds(0.5));
    transition.set_easing(Easing::new(CubicEaseIn::new()));
    let (clock, _root, [border]) = elements(&Transitions::from_items([(&transition).into()]));
    border.set_opacity(0.0);
    assert_eq!(border.opacity(), 1.0, "the value of before is shown until the first tick");
    for (time, value) in [(3.0, 1.0), (3.25, 1.0), (3.5, 1.0), (4.0, 0.875), (4.5, 0.0)] {
        clock.at(time);
        assert_eq!(border.opacity(), value, "at {time}");
    }
    assert!(!border.is_animating(Visual::opacity_property()) && !clock.all.has_observers());
}

#[test]
fn a_transition_that_is_replaced_goes_on_from_the_value_shown_and_tells_none_in_between() {
    let (clock, _root, [border]) = elements(&Transitions::from_items([opacity(1.0).into()]));
    border.set_opacity(0.0);
    clock.at(0.0);
    clock.at(0.5);
    let told = tells(&border);
    border.set_opacity(1.0);
    assert_eq!((border.opacity(), border.get_base_value(Visual::opacity_property())), (0.5, Some(1.0)));
    assert!(told.borrow().is_empty(), "{told:?}");
    for time in [0.75, 1.25, 1.75] {
        clock.at(time);
    }
    assert_eq!(*told.borrow(), [0.75, 1.0]);
    assert!(!clock.all.has_observers());
}

#[test]
fn transitions_that_end_in_one_tick_end_in_the_order_they_began() {
    let (clock, _root, borders) = elements::<4>(&Transitions::from_items([opacity(1.0).into()]));
    let ended: Rc<RefCell<Vec<(usize, bool)>>> = Rc::default();
    for (at, border) in borders.iter().enumerate() {
        let (ends, of) = (ended.clone(), border.downgrade());
        drop(border.property_changed_for(Visual::opacity_property().id(), move |change| {
            if change.get_new_value::<f64>() == 0.0 {
                ends.borrow_mut().push((at, of.upgrade().is_some_and(|border| border.is_animating(Visual::opacity_property()))));
            }
        }).detach());
    }
    for at in [2, 0, 3, 1] {
        borders[at].set_opacity(0.0);
    }
    clock.at(0.0);
    clock.at(0.5);
    // One that begins again comes after those that go on.
    borders[2].set_opacity(1.0);
    borders[2].set_opacity(0.0);
    clock.at(0.5);
    ended.take();
    clock.at(2.0);
    let at_the_end: Vec<_> = ended.take().into_iter().filter(|(_, runs)| *runs).map(|(at, _)| at).collect();
    assert_eq!(at_the_end, [0, 3, 1, 2]);
    assert!(borders.iter().all(|border| border.opacity() == 0.0 && !border.is_animating(Visual::opacity_property())));
}

#[test]
fn one_transition_of_several_elements_has_a_run_for_each() {
    let transition = opacity(1.0);
    let item: Rc<dyn ITransition> = (&transition).into();
    let (clock, _root, [one, other]) = elements(&Transitions::from_items([item.clone()]));
    one.set_opacity(0.0);
    clock.at(0.0);
    clock.at(0.5);
    // What a transition is counts for a run that starts, not for one that goes on.
    transition.set_duration(seconds(2.0));
    other.set_opacity(0.0);
    clock.at(0.5);
    clock.at(1.0);
    assert_eq!((one.opacity(), other.opacity()), (0.0, 0.75));
    let of = |border: &Ref<Border>| border.try_get_transition_instance(&item).expect("it ran");
    assert!(!Rc::ptr_eq(&of(&one), &of(&other)));
}

#[test]
fn an_element_out_of_the_tree_has_no_transitions() {
    let (clock, root, [border]) = elements(&Transitions::from_items([opacity(1.0).into()]));
    border.set_opacity(0.0);
    clock.at(0.0);
    clock.at(0.5);
    root.remove_child(&border);
    assert_eq!(border.opacity(), 0.0, "the run ended");
    clock.at(0.6);
    assert!(!clock.all.has_observers());
    border.set_opacity(0.5);
    assert_eq!(border.opacity(), 0.5);
    root.set_child(&border);
    border.set_opacity(1.0);
    assert_eq!(border.opacity(), 0.5, "back in the tree it has them again");
}

#[test]
fn an_element_that_goes_takes_its_transition_from_the_clock() {
    let (clock, root, [border]) = elements(&Transitions::from_items([opacity(1.0).into()]));
    let known = border.downgrade();
    border.set_opacity(0.0);
    clock.at(0.0);
    root.remove_child(&border);
    drop(border);
    assert!(known.upgrade().is_none());
    clock.at(0.5);
    assert!(!clock.all.has_observers());

    // One that was never in a tree has transitions too.
    let border = Border::new();
    let as_clock: Rc<dyn IClock> = clock.clone();
    border.set_clock(Some(as_clock));
    border.enable_transitions();
    border.set_transitions(Some(Transitions::from_items([opacity(1.0).into()])));
    border.set_opacity(0.0);
    assert!(clock.all.has_observers());
    let known = border.downgrade();
    drop(border);
    assert!(known.upgrade().is_none());
    clock.at(0.75);
    assert!(!clock.all.has_observers());
}

/// A transition whose property changes. That of a class of the framework would be told to the whole process (`language_binding::transition_moved`), where
/// other tests run.
struct Moves {
    property: Cell<&'static StyledProperty<f64>>,
    time: Ref<DoubleTransition>,
}

impl ITransition for Moves {
    fn apply(&self, _: &Animatable, _: Rc<dyn IClock>, _: &BoxedValue, _: &BoxedValue) -> Rc<dyn IDisposable> {
        unreachable!("it is a row")
    }

    fn new_row(&self) -> Option<Rc<TransitionRow>> {
        Some(TransitionRow::new(self.property.get(), <DoubleTransition as Transition<f64>>::STEPS?))
    }

    fn time(&self) -> Option<TransitionTime> {
        Some(self.time.time())
    }

    fn property(&self) -> &'static FerroProperty {
        self.property.get().as_property()
    }

    fn set_property(&self, value: &'static FerroProperty) {
        self.property.set(value.as_styled().expect("a number"));
    }
}

#[test]
fn a_transition_given_another_property_leaves_the_one_it_had() {
    let transition: Rc<dyn ITransition> = Rc::new(Moves { property: Cell::new(Visual::opacity_property()), time: opacity(1.0) });
    let (clock, _root, [border]) = elements(&Transitions::from_items([transition.clone()]));
    border.set_width(10.0);
    border.set_opacity(0.0);
    clock.at(0.0);
    clock.at(0.5);
    transition.set_property(Layoutable::width_property().as_property());
    border.set_width(20.0);
    assert_eq!((border.opacity(), border.width()), (0.0, 10.0));
    clock.at(0.5);
    clock.at(1.0);
    assert_eq!((border.opacity(), border.width()), (0.0, 15.0));
}

#[test]
fn a_transition_that_begins_in_a_frame_has_its_first_tick_in_it() {
    let frames = Frames::new();
    let clock = frames.context.media_context_clock().clone();
    let root = TestRoot::new();
    let as_clock: Rc<dyn IClock> = clock.clone();
    root.set_clock(Some(as_clock));
    let [one, other] = [Border::new(), Border::new()];
    for border in [&one, &other] {
        border.set_transitions(Some(Transitions::from_items([opacity(1.0).into()])));
        root.set_child(border);
    }
    one.set_opacity(0.0);
    clock.pulse(seconds(1.0));
    clock.pulse(seconds(1.5));
    // What the layout of this frame does.
    other.set_opacity(0.0);
    assert!(clock.has_new_subscriptions());
    clock.pulse_new_subscriptions();
    clock.pulse(seconds(1.75));
    assert_eq!((one.opacity(), other.opacity()), (0.25, 0.75));
    clock.pulse(seconds(3.0));
    assert!(!clock.has_subscriptions());
}

/// A transition of an application, of a class that derives from one with a row.
#[repr(C)]
pub struct OwnTransition {
    base: DoubleTransition,
}

ferro_class!(OwnTransition: DoubleTransition);
#[crate::ferro_override]
impl FerroObjectImpl for OwnTransition {}

#[crate::ferro_override]
impl TransitionBaseImpl for OwnTransition {
    fn apply(this: &Self, control: &Animatable, _: Rc<dyn IClock>, _: &BoxedValue, new_value: &BoxedValue) -> Rc<dyn IDisposable> {
        let value: &dyn AnyValue = &**new_value;
        let value = value.downcast_ref::<f64>().expect("a number") / 2.0;
        let of: &TransitionBase = this;
        control.set_value_with_priority(of.property().and_then(FerroProperty::as_styled::<f64>).expect("it has one"), value, BindingPriority::Animation).expect("a value")
    }
}

#[test]
fn a_transition_of_an_application_is_applied_for_every_change() {
    let own = instantiate(OwnTransition { base: DoubleTransition::construct() });
    own.set_property(Some(Visual::opacity_property()));
    let (_clock, _root, [border]) = elements(&Transitions::from_items([own.into()]));
    border.set_opacity(0.5);
    assert_eq!(border.opacity(), 0.25);
    border.set_opacity(0.25);
    assert_eq!(border.opacity(), 0.125);
}

#[test]
fn a_transition_starts_another_one_and_ends_itself_in_a_tick() {
    let (clock, _root, [one, other]) = elements(&Transitions::from_items([opacity(1.0).into()]));
    let (starts, transitions) = (other.downgrade(), one.downgrade());
    drop(one.property_changed_for(Visual::opacity_property().id(), move |change| {
        if change.get_new_value::<f64>() == 0.5 {
            starts.upgrade().expect("it is there").set_opacity(0.0);
            transitions.upgrade().expect("it is there").set_transitions(None);
        }
    }).detach());
    one.set_opacity(0.0);
    clock.at(0.0);
    clock.at(0.5);
    assert_eq!((one.opacity(), other.opacity()), (0.0, 1.0));
    clock.at(0.75);
    clock.at(1.25);
    assert_eq!((one.opacity(), other.opacity()), (0.0, 0.5));
    clock.at(1.75);
    assert!(!clock.all.has_observers());
}

/// A value or a curve that ends the run it is asked for, or begins another one, as code of an application may.
#[test]
fn a_step_that_ends_its_run_or_begins_another_leaves_no_value_behind() {
    crate::ferro_thread_local! {
        static MEANWHILE: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    }
    fn is_called() {
        if let Some(meanwhile) = MEANWHILE.take() {
            meanwhile();
        }
    }
    fn between(progress: f64, from: &f64, to: &f64) -> f64 {
        is_called();
        from + (to - from) * progress
    }
    struct Curve;
    impl IEasing for Curve {
        fn ease(&self, progress: f64) -> f64 {
            is_called();
            progress
        }

        fn to_shared(&self) -> std::sync::Arc<SharedEasing> {
            LinearEasing::new().to_shared()
        }
    }
    struct Calls(Ref<DoubleTransition>);
    impl ITransition for Calls {
        fn apply(&self, _: &Animatable, _: Rc<dyn IClock>, _: &BoxedValue, _: &BoxedValue) -> Rc<dyn IDisposable> {
            unreachable!("it is a row")
        }

        fn new_row(&self) -> Option<Rc<TransitionRow>> {
            Some(TransitionRow::new(Visual::opacity_property(), |_, from, to| TransitionSteps::by(from, to, between)))
        }

        fn time(&self) -> Option<TransitionTime> {
            Some(self.0.time())
        }

        fn property(&self) -> &'static FerroProperty {
            Visual::opacity_property()
        }

        fn set_property(&self, _: &'static FerroProperty) {}
    }

    for calls_from_the_curve in [false, true] {
        let transition = opacity(1.0);
        if calls_from_the_curve {
            transition.set_easing(Easing::new(Curve));
        }
        let calls: Rc<dyn ITransition> = Rc::new(Calls(transition));
        let (clock, _root, [ends, begins]) = elements(&Transitions::from_items([calls]));
        ends.set_opacity(0.0);
        clock.at(0.0);
        let border = ends.clone();
        MEANWHILE.set(Some(Box::new(move || border.set_transitions(None))));
        clock.at(0.5);
        assert_eq!((ends.opacity(), ends.is_animating(Visual::opacity_property())), (0.0, false));
        clock.at(0.75);
        assert_eq!(ends.opacity(), 0.0);

        begins.set_opacity(0.0);
        clock.at(1.0);
        clock.at(1.5);
        let border = begins.clone();
        MEANWHILE.set(Some(Box::new(move || border.set_opacity(1.0))));
        clock.at(1.75);
        assert_eq!(begins.opacity(), 0.5, "the other run goes on from the value shown, called from the curve: {calls_from_the_curve}");
        clock.at(2.0);
        clock.at(2.5);
        assert_eq!(begins.opacity(), 0.75);
        clock.at(3.0);
        assert_eq!((begins.opacity(), begins.is_animating(Visual::opacity_property())), (1.0, false));

        // In the first step of a run, before the store has a value of it.
        let border = ends.clone();
        ends.set_transitions(begins.transitions());
        MEANWHILE.set(Some(Box::new(move || border.set_transitions(None))));
        ends.set_opacity(1.0);
        assert_eq!((ends.opacity(), ends.is_animating(Visual::opacity_property())), (1.0, false));
        let border = begins.clone();
        MEANWHILE.set(Some(Box::new(move || border.set_opacity(0.5))));
        begins.set_opacity(0.0);
        assert!(begins.is_animating(Visual::opacity_property()));
        assert_eq!(begins.get_base_value(Visual::opacity_property()), Some(0.5));
        clock.at(4.0);
        assert_eq!(begins.opacity(), 0.0, "from the base value it had, called from the curve: {calls_from_the_curve}");
        clock.at(4.5);
        assert_eq!(begins.opacity(), 0.25);
        clock.at(5.0);
        assert_eq!((begins.opacity(), begins.is_animating(Visual::opacity_property())), (0.5, false));
        clock.at(6.0);
        assert!(!clock.all.has_observers());
    }
}

/// Nothing but the clock has the table of what runs on it: a clock that never ticks again goes with its element, and what ran there with both.
#[test]
fn a_clock_that_never_ticks_again_goes_with_what_ran_on_it() {
    /// The curve of a run, which is there as long as the run.
    struct Held(Rc<()>);
    impl IEasing for Held {
        fn ease(&self, progress: f64) -> f64 {
            let _of_the_run = &self.0;
            progress
        }

        fn to_shared(&self) -> std::sync::Arc<SharedEasing> {
            LinearEasing::new().to_shared()
        }
    }

    start();
    for way in [Some(Way::Row), Some(Way::Applied), Some(Way::Bound), None] {
        for (ticks, ends) in [(false, false), (false, true), (true, false), (true, true)] {
            let held = Rc::new(());
            let run = Rc::downgrade(&held);
            let curve = Easing::new(Held(held));
            let (clock, border) = (Rc::new(Ticks::default()), Border::new());
            let as_clock: Rc<dyn IClock> = clock.clone();
            border.set_clock(Some(as_clock));
            let key_frames = match way {
                Some(way) => {
                    let transition = opacity(1.0);
                    transition.set_easing(curve);
                    let item: Rc<dyn ITransition> = match way {
                        Way::Row => (&transition).into(),
                        _ => Rc::new(Applied { transition, is_bound: way == Way::Bound }),
                    };
                    border.enable_transitions();
                    border.set_transitions(Some(Transitions::from_items([item])));
                    border.set_opacity(0.0);
                    None
                }
                None => {
                    let animation = growing();
                    animation.set_easing(curve);
                    Some(animation.apply(&border, None, Observable::return_(true), None, true))
                }
            };
            if ticks {
                clock.at(0.0);
                clock.at(0.25);
            }
            assert!(clock.all.has_observers(), "{way:?}");
            if ends {
                border.set_transitions(None);
                if let Some(run) = &key_frames {
                    run.dispose();
                }
            }
            let (left, element) = (Rc::downgrade(&clock), border.downgrade());
            drop((key_frames, border));
            assert!(element.upgrade().is_none(), "the element of {way:?}, after ticks: {ticks}, after its end: {ends}");
            drop(clock);
            assert_eq!((left.strong_count(), run.strong_count()), (0, 0), "the clock and the run of {way:?}, after ticks: {ticks}, after its end: {ends}");
        }
    }
}

/// A clock that comes to its end, or fails, ticks no more: what runs on it stands still.
#[test]
fn what_runs_on_a_clock_that_ends_stands_still() {
    for fails in [false, true] {
        let transition = opacity(1.0);
        let (clock, _root, [one, other]) = elements(&Transitions::from_items([(&transition).into()]));
        drop(growing().apply(&other, None, Observable::return_(true), None, true));
        one.set_opacity(0.0);
        clock.at(0.0);
        clock.at(0.25);
        if fails {
            clock.all.on_error(Rc::new(std::fmt::Error));
        } else {
            clock.all.on_completed();
        }
        assert_eq!((one.opacity(), other.width()), (0.75, 25.0));
        one.set_opacity(0.5);
        assert_eq!((one.opacity(), one.is_animating(Visual::opacity_property())), (0.75, true), "another run begins there and stands as well");
        one.set_transitions(None);
        assert_eq!((one.opacity(), one.is_animating(Visual::opacity_property())), (0.5, false));
    }
}

/// The rows of a clock are one subscriber, which comes anew with those that begin: one that subscribed to the clock itself before is told first from
/// then on, and sees the values of the tick before.
#[test]
fn who_subscribes_to_the_clock_itself_comes_before_the_rows_when_others_began_since() {
    struct Reads(Ref<Border>, Rc<RefCell<Vec<f64>>>);
    impl IObserver<SignedDuration> for Reads {
        fn on_next(&self, _: SignedDuration) {
            self.1.borrow_mut().push(self.0.opacity());
        }
        fn on_error(&self, _: crate::reactive::ObservableError) {}
        fn on_completed(&self) {}
    }

    let transition = opacity(1.0);
    let (clock, _root, [one, other]) = elements(&Transitions::from_items([(&transition).into()]));
    one.set_opacity(0.0);
    clock.at(0.0);
    let read: Rc<RefCell<Vec<f64>>> = Rc::default();
    drop(clock.subscribe(Rc::new(Reads(one.clone(), read.clone()))));
    clock.at(0.25);
    other.set_opacity(0.0);
    clock.at(0.5);
    clock.at(0.75);
    assert_eq!(*read.borrow(), [0.75, 0.75, 0.5]);
}
