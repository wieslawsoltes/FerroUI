//! What a tick of the clock costs, and what asks for one: runs that end, begin or stand still while the clock tells the others.

use super::*;
use crate::animation::{
    Animation, Clock, Cue, FillMode, IAnimationSetter, InterpolatingAnimator, IterationCount, KeyFrame, KeySpline, PlaybackBehavior, PlaybackDirection,
    TransitionInstance,
};
use crate::media::MediaContext;
use crate::reactive::ObservableError;
use crate::styling::{Setter, SetterValue};
use crate::threading::{
    CancellationToken, Dispatcher, DispatcherImplEvent, IDispatcherImpl, IDispatcherSignal, UnitTestDispatcherScope,
};

/// The platform of a dispatcher whose time the test sets.
struct SetTime {
    now: Cell<i64>,
    signaled: DispatcherImplEvent,
    timer: DispatcherImplEvent,
}

impl IDispatcherImpl for SetTime {
    fn current_thread_is_loop_thread(&self) -> bool {
        true
    }

    fn signal(&self) {}

    fn signal_handle(&self) -> std::sync::Arc<dyn IDispatcherSignal> {
        struct NoSignal;
        impl IDispatcherSignal for NoSignal {
            fn signal(&self) {}
        }
        std::sync::Arc::new(NoSignal)
    }

    fn signaled(&self) -> &DispatcherImplEvent {
        &self.signaled
    }

    fn timer(&self) -> &DispatcherImplEvent {
        &self.timer
    }

    fn now(&self) -> i64 {
        self.now.get()
    }

    fn update_timer(&self, _due_time_in_ms: Option<i64>) {}
}

/// A media context whose clock is the global one, on a time the test sets.
pub(super) struct Frames {
    pub(super) context: Rc<MediaContext>,
    platform: Rc<SetTime>,
    locator: Rc<dyn IDisposable>,
    _dispatcher: UnitTestDispatcherScope,
}

impl Frames {
    pub(super) fn new() -> Frames {
        let dispatcher = Dispatcher::unit_test_scope();
        let locator = FerroLocator::enter_scope();
        let platform =
            Rc::new(SetTime { now: Cell::new(0), signaled: DispatcherImplEvent::new(), timer: DispatcherImplEvent::new() });
        Dispatcher::new(Some(platform.clone()));
        let context = MediaContext::instance();
        FerroLocator::current_mutable().bind::<dyn IGlobalClock>().to_constant(context.clock());
        Frames { context, platform, locator, _dispatcher: dispatcher }
    }

    /// Lets the time go to `until` (in milliseconds) as the loop of a platform does; how often the thread woke up for it.
    fn go_to(&self, until: i64) -> usize {
        let ui = Dispatcher::ui_thread();
        ui.run_jobs(None);
        let mut turns = 0;
        while let Some(due) = Self::due().filter(|due| *due <= until) {
            self.platform.now.set(due.max(self.platform.now.get()));
            self.platform.timer.raise();
            ui.run_jobs(None);
            turns += 1;
        }
        self.platform.now.set(until);
        turns
    }

    fn due() -> Option<i64> {
        Dispatcher::snapshot_timers_for_unit_tests().iter().map(|timer| timer.due_time_in_ms()).min()
    }

    /// Whether nothing brings another frame.
    fn is_at_rest(&self) -> bool {
        !self.context.is_render_scheduled() && !self.context.media_context_clock().has_subscriptions() && Self::due().is_none()
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        self.locator.dispose();
    }
}

/// The width from 0 to 1000 in ten seconds: 0.1 in a millisecond.
pub(super) fn growing() -> Ref<Animation> {
    let animation = Animation::new();
    animation.set_duration(seconds(10.0));
    animation.set_playback_behavior(PlaybackBehavior::OnlyIfVisible);
    animation.children().add(KeyFrame::with_cue(Cue::new(0.0), [Setter::new(Layoutable::width_property(), 0.0) as _]));
    animation.children().add(KeyFrame::with_cue(Cue::new(1.0), [Setter::new(Layoutable::width_property(), 1000.0) as _]));
    animation
}

/// One frame of the clock is at most this wide.
const FRAME: f64 = 1.6;

#[test]
fn an_animation_that_is_not_visible_asks_for_no_frames_and_goes_on_where_it_was() {
    // With another animation the frames go on, as they do for every animation that is visible: both must show the same then.
    let widths = [false, true].map(|has_company| {
        let frames = Frames::new();
        let (border, other) = (Border::new(), Border::new());
        let _root = TestRoot::with_child(&border);
        let company = has_company.then(|| {
            let longer = growing();
            longer.set_duration(seconds(100.0));
            longer.run_async(&other, CancellationToken::none())
        });
        drop(growing().run_async(&border, CancellationToken::none()));
        assert!(frames.go_to(1000) >= 60, "a visible animation has its frames");
        let width = border.width();
        assert_close(width, 100.0, FRAME);

        border.set_is_visible(false);
        frames.go_to(1100);
        let turns = frames.go_to(11_000);
        if has_company {
            assert!(turns >= 600, "the frames of the other one go on: {turns}");
        } else {
            assert_eq!(turns, 0, "nobody needs a frame");
            assert!(frames.is_at_rest());
        }
        assert_eq!(border.width(), width, "the time stands still");

        border.set_is_visible(true);
        frames.go_to(11_000);
        assert_close(border.width(), width, 2.0 * FRAME);
        assert!(frames.go_to(12_000) >= 60, "the frames are back");
        drop(company);
        border.width() - width
    });
    // Ten seconds passed meanwhile and count in neither: one more second does, and at most a frame more.
    assert_close(widths[1], 100.0, 2.0 * FRAME);
    assert_close(widths[0], widths[1], FRAME);
}

#[test]
fn an_animation_that_starts_while_it_is_not_visible_begins_when_it_is_shown() {
    let frames = Frames::new();
    let border = Border::new();
    let _root = TestRoot::with_child(&border);
    border.set_is_visible(false);
    drop(growing().run_async(&border, CancellationToken::none()));
    frames.go_to(100);
    assert_eq!(frames.go_to(5000), 0);
    assert!(frames.is_at_rest());

    border.set_is_visible(true);
    frames.go_to(6000);
    assert_close(border.width(), 100.0, 2.0 * FRAME);
}

#[test]
fn an_animation_that_ends_while_it_is_not_visible_leaves_the_frames_to_the_others() {
    let frames = Frames::new();
    let (border, other) = (Border::new(), Border::new());
    let _root = TestRoot::with_child(&border);
    let source = CancellationToken::new();
    drop(growing().run_async(&border, source.clone()));
    frames.go_to(500);
    border.set_is_visible(false);
    frames.go_to(600);
    source.cancel();
    assert!(border.width().is_nan(), "it is gone");
    frames.go_to(700);
    assert!(frames.is_at_rest());

    // It is not counted as one that rests any more: the next one has its frames.
    drop(growing().run_async(&other, CancellationToken::none()));
    assert!(frames.go_to(1700) >= 60);
    assert_close(other.width(), 100.0, FRAME);
}

#[test]
fn frames_are_asked_for_as_long_as_one_of_all_that_runs_needs_them() {
    use crate::animation::{transitions::DoubleTransition, Transitions};
    let frames = Frames::new();
    let [hidden, other, moving] = [Border::new(), Border::new(), Border::new()];
    let root = TestRoot::new();
    for border in [&hidden, &other, &moving] {
        root.set_child(border);
    }
    for border in [&hidden, &other] {
        drop(growing().run_async(border, CancellationToken::none()));
    }
    hidden.set_is_visible(false);
    assert!(frames.go_to(1000) >= 50, "for the other one");
    other.set_is_visible(false);
    let width = other.width();
    frames.go_to(1100);
    assert_eq!(frames.go_to(3000), 0, "both rest");

    // What comes gets its frames, and leaves those that rest without any.
    moving.set_transitions(Some(Transitions::from_items([DoubleTransition::with_property(Visual::opacity_property(), seconds(1.0)).into()])));
    moving.set_opacity(0.0);
    assert!(frames.go_to(3500) >= 25);
    assert_close(moving.opacity(), 0.5, 0.05);
    frames.go_to(4200);
    assert_eq!(moving.opacity(), 0.0);
    assert_eq!(frames.go_to(6000), 0);
    root.remove_child(&hidden);
    frames.go_to(6100);
    assert_eq!(frames.go_to(7000), 0);

    assert_eq!(other.width(), width);
    other.set_is_visible(true);
    assert!(frames.go_to(8000) >= 50);
    assert_close(other.width(), width + 100.0, 2.0 * FRAME);
    root.remove_child(&other);
    frames.go_to(8100);
    assert!(frames.is_at_rest());
}

#[test]
fn a_paused_clock_asks_its_parent_for_no_frames() {
    let frames = Frames::new();
    let border = Border::new();
    let clock = Clock::new();
    drop(growing().run_async_with_clock(&border, Some(clock.clone()), CancellationToken::none()));
    frames.go_to(1000);
    let width = border.width();
    clock.set_play_state(PlayState::Pause);
    clock.set_play_state(PlayState::Pause);
    frames.go_to(1100);
    assert_eq!(frames.go_to(5000), 0);
    clock.set_play_state(PlayState::Run);
    clock.set_play_state(PlayState::Run);
    assert!(frames.go_to(6000) >= 60);
    assert_close(border.width(), width + 100.0, 2.0 * FRAME);

    // A clock that stopped is not counted, whatever is said to it afterwards.
    clock.set_play_state(PlayState::Pause);
    clock.set_play_state(PlayState::Stop);
    frames.go_to(6100);
    assert!(frames.is_at_rest());
    clock.set_play_state(PlayState::Pause);
    let shown = Border::new();
    drop(growing().run_async(&shown, CancellationToken::none()));
    assert!(frames.go_to(7100) >= 60);
}

/// A clock that tells all its subscribers the time the test gives.
#[derive(Default)]
pub(super) struct Ticks {
    pub(super) all: crate::reactive::LightweightSubject<SignedDuration>,
    /// How often somebody subscribed.
    pub(super) subscribed: Cell<usize>,
    state: Cell<PlayState>,
}

impl Ticks {
    pub(super) fn at(&self, time: f64) {
        self.all.on_next(seconds(time));
    }
}

impl IObservable<SignedDuration> for Ticks {
    fn subscribe(&self, observer: Rc<dyn IObserver<SignedDuration>>) -> Rc<dyn IDisposable> {
        self.subscribed.set(self.subscribed.get() + 1);
        self.all.subscribe(observer)
    }
}

impl IClock for Ticks {
    fn play_state(&self) -> PlayState {
        self.state.get()
    }

    fn set_play_state(&self, value: PlayState) {
        self.state.set(value)
    }
}

fn run_on(clock: &Rc<Ticks>, border: &Ref<Border>, token: CancellationToken) {
    drop(growing().run_async_with_clock(border, Some(clock.clone()), token));
}

#[test]
fn a_run_leaves_the_clock_when_it_ends_and_not_a_tick_later() {
    let clock = Rc::new(Ticks::default());
    let border = Border::new();
    run_on(&clock, &border, CancellationToken::none());
    clock.at(0.0);
    clock.at(5.0);
    assert_eq!(border.width(), 500.0);
    assert!(clock.all.has_observers());
    clock.at(10.0);
    assert!(!clock.all.has_observers());
}

#[test]
fn a_run_that_another_one_ends_gets_no_tick() {
    let clock = Rc::new(Ticks::default());
    let (one, other) = (Border::new(), Border::new());
    let source = CancellationToken::new();
    let ends = source.clone();
    let subscription = one.property_changed_for(Layoutable::width_property().id(), move |change| {
        if change.get_new_value::<f64>() >= 200.0 {
            ends.cancel();
        }
    });
    run_on(&clock, &one, CancellationToken::none());
    run_on(&clock, &other, source);
    clock.at(0.0);
    clock.at(1.0);
    assert_eq!((one.width(), other.width()), (100.0, 100.0));
    clock.at(2.0);
    assert_eq!(one.width(), 200.0);
    assert!(other.width().is_nan());
    clock.at(3.0);
    assert_eq!(one.width(), 300.0);
    assert!(other.width().is_nan());
    drop(subscription);
}

#[test]
fn a_value_set_below_a_run_is_there_when_it_ends() {
    for fill in [FillMode::None, FillMode::Forward] {
        let clock = Rc::new(Ticks::default());
        let border = Border::new();
        border.set_width(7.0);
        let animation = growing();
        animation.set_fill_mode(fill);
        drop(animation.run_async_with_clock(&border, Some(clock.clone()), CancellationToken::none()));
        clock.at(0.0);
        clock.at(1.0);
        border.set_width(8.0);
        assert_eq!((border.width(), border.get_base_value(Layoutable::width_property())), (100.0, Some(8.0)));
        clock.at(2.0);
        assert_eq!((border.width(), border.get_base_value(Layoutable::width_property())), (200.0, Some(8.0)));
        clock.at(20.0);
        assert_eq!(border.width(), if fill == FillMode::None { 8.0 } else { 1000.0 });
    }
}

impl Border {
    ferro_property!(pub fn mark_property() -> StyledProperty<i32> {
        FerroProperty::register_with::<Border, _>("Mark", StyledPropertyOptions::new(0).inherits(true))
    });
}

#[test]
fn a_run_hears_the_property_it_animates_alone() {
    let clock = Rc::new(Ticks::default());
    let border = Border::new();
    let mark = Border::mark_property().as_property();
    assert!(!border.hears_inherited(mark));
    run_on(&clock, &border, CancellationToken::none());
    clock.at(0.0);
    assert!(!border.hears_inherited(mark), "each change of an ancestor would be raised on the element");
    clock.at(10.0);

    // Without a value at the start it goes from the one the property has without it, also from one that came later.
    let animation = Animation::new();
    animation.set_duration(seconds(10.0));
    animation.children().add(KeyFrame::with_cue(Cue::new(1.0), [Setter::new(Layoutable::width_property(), 100.0) as _]));
    border.set_width(20.0);
    drop(animation.run_async_with_clock(&border, Some(clock.clone()), CancellationToken::none()));
    border.set_width(40.0);
    clock.at(20.0);
    clock.at(25.0);
    assert_eq!(border.width(), 70.0);
    clock.at(30.0);
    assert_eq!(border.width(), 40.0);
}

/// An observer of the clock that writes its number and the time down, and does something once.
struct Observer {
    number: u32,
    told: Rc<RefCell<Vec<(u32, SignedDuration)>>>,
    once: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl IObserver<SignedDuration> for Observer {
    fn on_next(&self, value: SignedDuration) {
        self.told.borrow_mut().push((self.number, value));
        let once = self.once.borrow_mut().take();
        if let Some(once) = once {
            once();
        }
    }
}

#[test]
fn a_pulse_is_for_the_observers_that_were_there_when_it_began() {
    let frames = Frames::new();
    let clock = frames.context.media_context_clock().clone();
    let told: Rc<RefCell<Vec<(u32, SignedDuration)>>> = Rc::default();
    let observer = |number: u32| Rc::new(Observer { number, told: told.clone(), once: RefCell::new(None) });
    let first = observer(0);
    let kept = clock.subscribe(first.clone());
    let mut others: Vec<_> = (1..100).map(|number| (observer(number), Disposable::empty())).collect();
    for (observer, subscription) in &mut others {
        *subscription = clock.subscribe(observer.clone());
    }
    let last = others.last().expect("there are some").0.clone();
    let late: Rc<RefCell<Option<Rc<dyn IDisposable>>>> = Rc::default();
    let (comes, place, starts) = (observer(200), late.clone(), clock.clone());
    clock.pulse(SignedDuration::ZERO);
    assert_eq!(told.take().len(), 100);
    let counted = Rc::new(Cell::new(0));
    let (counts, of) = (counted.clone(), last.clone());
    *first.once.borrow_mut() = Some(Box::new(move || {
        counts.set(Rc::strong_count(&of));
        others.drain(..98).for_each(|(_, subscription)| subscription.dispose());
        *place.borrow_mut() = Some(starts.subscribe(comes));
    }));

    let held = Rc::strong_count(&last);
    let numbers = |told: Vec<(u32, SignedDuration)>| told.into_iter().map(|(number, _)| number).collect::<Vec<_>>();
    clock.pulse(seconds(1.0));
    assert_eq!(numbers(told.take()), (0..100).collect::<Vec<_>>(), "those that left get this pulse");
    assert_eq!(counted.get(), held, "a pulse makes no copy of the list");
    // The one that came gets the time of this pulse apart from it.
    assert!(clock.has_new_subscriptions());
    clock.pulse_new_subscriptions();
    assert_eq!(told.take(), [(200, seconds(1.0))]);
    assert!(!clock.has_new_subscriptions());
    clock.pulse(seconds(2.0));
    assert_eq!(told.take(), [(0, seconds(2.0)), (99, seconds(2.0)), (200, seconds(2.0))]);

    kept.dispose();
    kept.dispose();
    late.take().expect("it came").dispose();
    clock.pulse(seconds(3.0));
    assert_eq!(numbers(told.take()), [99]);
}

struct Hears(Box<dyn Fn(f64)>, Rc<Cell<u32>>);

impl IObserver<f64> for Hears {
    fn on_next(&self, value: f64) {
        (self.0)(value)
    }

    fn on_error(&self, _error: ObservableError) {}

    fn on_completed(&self) {
        self.1.set(self.1.get() + 1);
    }
}

#[test]
fn transitions_that_end_begin_or_are_disposed_of_in_a_tick() {
    let clock = Rc::new(Ticks::default());
    let as_clock: Rc<dyn IClock> = clock.clone();
    let make = |seconds: f64| TransitionInstance::new(as_clock.clone(), SignedDuration::ZERO, super::seconds(seconds));
    let told: Rc<RefCell<Vec<(usize, f64)>>> = Rc::default();
    let ended = Rc::new(Cell::new(0));
    let hears = |of: usize| {
        let (told, ended) = (told.clone(), ended.clone());
        Rc::new(Hears(Box::new(move |value| told.borrow_mut().push((of, value))), ended))
    };

    // One that is disposed of by the first, one that the first begins, and many that end together.
    let disposed: Rc<RefCell<Rc<dyn IDisposable>>> = Rc::new(RefCell::new(Disposable::empty()));
    let (disposes, begins, late) = (disposed.clone(), make(4.0), hears(9));
    let (tells, ends) = (told.clone(), ended.clone());
    let first = Rc::new(Hears(
        Box::new(move |value| {
            tells.borrow_mut().push((0, value));
            if value == 0.5 {
                disposes.replace(Disposable::empty()).dispose();
                drop(begins.subscribe(late.clone()));
            }
        }),
        ends,
    ));
    drop(make(2.0).subscribe(first));
    *disposed.borrow_mut() = make(2.0).subscribe(hears(1));
    drop(make(2.0).subscribe(hears(2)));
    for _ in 0..200 {
        drop(make(1.0).subscribe(Rc::new(Hears(Box::new(|_| ()), ended.clone()))));
    }
    drop(make(3.0).subscribe(hears(3)));
    assert_eq!(told.take(), [(0, 0.0), (1, 0.0), (2, 0.0), (3, 0.0)]);

    clock.at(10.0);
    assert_eq!(told.take(), [(0, 0.0), (1, 0.0), (2, 0.0), (3, 0.0)]);
    clock.at(11.0);
    let third = 1.0 / 3.0;
    assert_eq!(told.take(), [(0, 0.5), (9, 0.0), (2, 0.5), (3, third)], "one is gone, one begins with the next tick");
    assert_eq!(ended.get(), 200);
    clock.at(12.0);
    assert_eq!(told.take(), [(0, 1.0), (2, 1.0), (3, 2.0 * third), (9, 0.0)]);
    clock.at(13.0);
    assert_eq!(told.take(), [(3, 1.0), (9, 0.25)]);
    assert!(clock.all.has_observers());
    clock.at(16.0);
    assert_eq!(told.take(), [(9, 1.0)]);
    assert_eq!(ended.get(), 204);
    assert!(!clock.all.has_observers(), "the clock is left in the tick in which the last one ends");

    // The same clock again, after its rows are gone.
    let last = make(2.0).subscribe(hears(4));
    clock.at(20.0);
    clock.at(21.0);
    assert_eq!(told.take(), [(4, 0.0), (4, 0.0), (4, 0.5)]);

    // One that is disposed of between two ticks leaves the clock with the next one, or to the one that begins before it.
    last.dispose();
    assert!(clock.all.has_observers());
    let last = make(2.0).subscribe(hears(5));
    clock.at(22.0);
    clock.at(23.0);
    assert_eq!(told.take(), [(5, 0.0), (5, 0.0), (5, 0.5)]);
    last.dispose();
    clock.at(24.0);
    assert!(!clock.all.has_observers());
    assert!(told.take().is_empty());
}

/// Goes to the other value at once.
struct Jumps;

impl InterpolatingAnimator for Jumps {
    type Value = f64;

    fn interpolate(&self, _progress: f64, _old_value: &f64, new_value: &f64) -> f64 {
        *new_value
    }
}

/// Its key frames are read once for all elements, and again when something of them is another: it does what a new one like it does.
#[test]
fn an_animation_that_has_changed_does_what_a_new_one_does() {
    fn last(animation: &Animation) -> (Ref<KeyFrame>, Rc<dyn IAnimationSetter>) {
        let frame = animation.children().get(animation.children().count() - 1);
        let setter = frame.setters().get(0);
        (frame, setter)
    }
    type Change = fn(&Animation);
    let changes: [(&str, Change); 10] = [
        ("nothing", |_| {}),
        ("the duration", |animation| animation.set_duration(seconds(20.0))),
        ("the fill mode", |animation| animation.set_fill_mode(FillMode::Both)),
        ("a value", |animation| last(animation).1.set_value(Some(SetterValue::Value(Rc::new(500.0_f64))))),
        ("a property", |animation| last(animation).1.set_property(Some(Layoutable::height_property()))),
        ("a curve", |animation| last(animation).0.set_key_spline(Some(KeySpline::with_points(1.0, 0.0, 1.0, 0.0)))),
        ("a setter more", |animation| last(animation).0.setters().add(Setter::new(Layoutable::height_property(), 80.0) as _)),
        ("a frame less", |animation| animation.children().remove_at(1)),
        ("a frame more", |animation| {
            animation.children().add(KeyFrame::with_cue(Cue::new(0.5), [Setter::new(Layoutable::width_property(), 40.0) as _]));
        }),
        ("an animator", |animation| Animation::set_animator(&last(animation).1, Rc::new(Jumps))),
    ];
    let mut found = Vec::new();
    for (name, change) in changes {
        let clock = Rc::new(Ticks::default());
        let [before, shared, after, alone] = [Border::new(), Border::new(), Border::new(), Border::new()];
        for border in [&before, &shared, &after, &alone] {
            border.set_width(10.0);
            border.set_height(20.0);
        }
        let start = |animation: &Ref<Animation>, border: &Ref<Border>| {
            drop(animation.run_async_with_clock(border, Some(clock.clone()), CancellationToken::none()));
        };
        let (animation, new) = (growing(), growing());
        for border in [&before, &shared] {
            start(&animation, border);
        }
        change(&animation);
        change(&new);
        start(&animation, &after);
        start(&new, &alone);
        clock.at(0.0);
        for time in [2.0, 5.0, 7.0] {
            clock.at(time);
            assert_eq!((after.width(), after.height()), (alone.width(), alone.height()), "{name} at {time}");
            assert_eq!(before.width(), shared.width(), "{name} at {time}");
        }
        found.push((after.width(), after.height()));
        // One that runs has the values it started with.
        if name != "the duration" {
            assert_eq!(before.width(), 700.0, "{name}");
        }
    }
    found.dedup();
    assert!(found.len() >= 9, "the changes count: {found:?}");
}

/// A run reads the properties of its animation again when one has changed, and goes on with what that is now.
#[test]
fn a_run_goes_on_with_what_its_animation_is_now() {
    use crate::animation::easings::{Easing, IEasing, LinearEasing, SharedEasing};
    struct AlwaysHalf;
    impl IEasing for AlwaysHalf {
        fn ease(&self, _: f64) -> f64 {
            0.5
        }

        fn to_shared(&self) -> std::sync::Arc<SharedEasing> {
            LinearEasing::new().to_shared()
        }
    }
    type Change = fn(&Animation);
    // What changes after two seconds, and the width at a time after that. It grows by 100 in a second.
    let changes: [(&str, Change, f64, f64); 9] = [
        ("nothing", |_| {}, 4.0, 400.0),
        ("the duration", |animation| animation.set_duration(seconds(20.0)), 4.0, 200.0),
        ("the speed", |animation| animation.set_speed_ratio(2.0), 4.0, 600.0),
        ("the direction", |animation| animation.set_playback_direction(PlaybackDirection::Reverse), 3.0, 100.0),
        ("the delay", |animation| animation.set_delay(seconds(1.0)), 4.0, 300.0),
        ("the curve", |animation| animation.set_easing(Easing::new(AlwaysHalf)), 4.0, 500.0),
        ("the iterations", |animation| animation.set_iteration_count(IterationCount::new(2)), 12.0, 200.0),
        ("the end", |animation| animation.set_fill_mode(FillMode::Forward), 12.0, 1000.0),
        (
            "the time between iterations",
            |animation| {
                animation.set_iteration_count(IterationCount::new(2));
                animation.set_delay_between_iterations(seconds(1.0));
            },
            12.0,
            100.0,
        ),
    ];
    for (name, change, time, expected) in changes {
        let clock = Rc::new(Ticks::default());
        let (border, animation) = (Border::new(), growing());
        drop(animation.run_async_with_clock(&border, Some(clock.clone()), CancellationToken::none()));
        for at in [0.0, 1.0, 2.0] {
            clock.at(at);
        }
        assert_eq!(border.width(), 200.0, "{name}");
        change(&animation);
        clock.at(time);
        assert!((border.width() - expected).abs() < 1e-6, "{name}: {} at {time}, not {expected}", border.width());
    }
}
