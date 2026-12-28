//! What asks the render loop for a tick: an animation whose time stands still gets each tick there is, and needs none.

use super::*;
use crate::easings::LinearEasing;
use crate::reactive::IDisposable;
use crate::server::{
    IServerClockItem, ServerCompositionPropertySet, ServerCompositionVisual, ServerCompositorAnimations,
};
use crate::{
    AsCompositionObject, CompositionBatchTypes, CompositionPropertySet, CompositionVisual, Compositor,
    ICompositionObjectAnimations, ICompositorScheduler, StandaloneCompositorScheduler,
};
use ferroui_platform_core::PlaybackDirection;
use ferroui_rendering_contracts::rendering::testing::{ManualRenderLoop, MockPlatformRenderInterface};
use crate::threading::{Dispatcher, UnitTestDispatcherScope};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

const FRAME: Duration = Duration::from_millis(16);

/// A compositor on a time the test sets.
struct Fixture {
    compositor: Rc<Compositor>,
    render_loop: Arc<ManualRenderLoop>,
    now: Rc<Cell<Duration>>,
    _scheduler: Rc<dyn ICompositorScheduler>,
    _dispatcher: UnitTestDispatcherScope,
    _locator: Rc<dyn IDisposable>,
}

impl Fixture {
    fn new() -> Fixture {
        let dispatcher = Dispatcher::unit_test_scope();
        let (locator, _) = MockPlatformRenderInterface::install();
        let render_loop = ManualRenderLoop::new();
        let now = Rc::new(Cell::new(Duration::ZERO));
        let clock = now.clone();
        let scheduler: Rc<dyn ICompositorScheduler> =
            Rc::new(StandaloneCompositorScheduler::new(Dispatcher::ui_thread()));
        let compositor = Compositor::with_scheduler(
            render_loop.clone(),
            None,
            true,
            &scheduler,
            Dispatcher::ui_thread(),
            None,
            Some(Rc::new(move || clock.get())),
        );
        Fixture {
            compositor,
            render_loop,
            now,
            _scheduler: scheduler,
            _dispatcher: dispatcher,
            _locator: locator,
        }
    }

    /// Commits what changed and goes on by a frame.
    fn frame(&self) {
        Dispatcher::ui_thread().run_jobs(None);
        self.tick();
    }

    fn tick(&self) {
        self.now.set(self.now.get() + FRAME);
        self.render_loop.tick();
        Dispatcher::ui_thread().run_jobs(None);
    }

    fn needs_tick(&self) -> bool {
        self.compositor.server().animations().need_next_tick()
    }

    /// Lets the time pass as a render loop does, with ticks while the animations need one; how many there were.
    fn pass(&self, time: Duration) -> usize {
        let end = self.now.get() + time;
        let mut ticks = 0;
        while self.needs_tick() && self.now.get() + FRAME <= end {
            self.tick();
            ticks += 1;
        }
        self.now.set(end);
        ticks
    }

    fn set_with(&self, name: &str, value: f32) -> Rc<CompositionPropertySet> {
        let set = self.compositor.create_property_set();
        set.insert_scalar(name, value);
        set
    }

    /// To 1 in `seconds`, evenly.
    fn animation(&self, seconds: u64) -> Rc<ScalarKeyFrameAnimation> {
        let animation = self.compositor.create_scalar_key_frame_animation();
        animation.insert_key_frame_with_easing(1.0, 1.0, Rc::new(LinearEasing::new()));
        animation.set_duration(Duration::from_secs(seconds));
        animation
    }

    fn scalar(&self, set: &CompositionPropertySet, name: &str) -> f32 {
        let id = set.as_composition_object().server().expect("a live property set");
        let set = self.compositor.server().get::<ServerCompositionPropertySet>(id).expect("it was committed");
        set.get_value(name).cast_or_default::<f32>()
    }
}

#[track_caller]
fn assert_near(actual: f32, expected: f32, tolerance: f32) {
    assert!((actual - expected).abs() <= tolerance, "expected {expected} ± {tolerance}, got {actual}");
}

#[test]
fn a_paused_animation_needs_no_ticks_and_goes_on_where_it_was() {
    // With another animation the ticks go on: both must show the same then.
    let values = [false, true].map(|has_company| {
        let fixture = Fixture::new();
        let set = fixture.set_with("A", 0.0);
        let company = fixture.set_with("B", 0.0);
        if has_company {
            company.start_animation("B", &*fixture.animation(1000));
        }
        let controller = fixture.compositor.create_animation_controller();
        set.start_animation_with_controller("A", &*fixture.animation(100), &controller);
        fixture.frame();
        assert!(fixture.pass(Duration::from_secs(10)) >= 600, "a running animation has its ticks");
        assert_near(fixture.scalar(&set, "A"), 0.1, 0.001);

        controller.pause();
        fixture.frame();
        let stood = fixture.scalar(&set, "A");
        let ticks = fixture.pass(Duration::from_secs(10));
        if has_company {
            assert!(ticks >= 600, "the ticks of the other one go on: {ticks}");
        } else {
            assert_eq!(ticks, 0, "nobody needs a tick");
            // Neither does the compositor, once the ticks that follow every batch are over.
            let server = fixture.compositor.server();
            assert!((0..20).map(|_| server.render()).any(|needs_tick| !needs_tick));
            assert!(!server.render());
        }
        assert_eq!(fixture.scalar(&set, "A"), stood);

        controller.resume();
        fixture.frame();
        assert_near(fixture.scalar(&set, "A"), stood, 0.0002);
        assert!(fixture.pass(Duration::from_secs(10)) >= 600, "the ticks are back");
        fixture.scalar(&set, "A") - stood
    });
    assert_near(values[1], 0.1, 0.0004);
    assert_near(values[0], values[1], 0.0002);
}

#[test]
fn an_animation_that_is_moved_by_its_progress_needs_only_the_ticks_of_what_moves_it() {
    let fixture = Fixture::new();
    let set = fixture.set_with("A", 0.0);
    let source = fixture.set_with("P", 0.4);
    let controller = fixture.compositor.create_animation_controller();
    controller.pause();
    controller.set_progress(0.25);
    set.start_animation_with_controller("A", &*fixture.animation(1), &controller);
    fixture.frame();
    assert_eq!(fixture.scalar(&set, "A"), 0.25);
    assert!(!fixture.needs_tick());
    controller.set_progress(0.75);
    fixture.frame();
    assert_eq!(fixture.scalar(&set, "A"), 0.75);
    assert!(!fixture.needs_tick());

    // Linked to the value of another set, as to the offset of a scroller.
    let scrub = fixture.compositor.create_expression_animation_with("source.P");
    scrub.set_reference_parameter("source", source.clone());
    controller.start_animation("Progress", &*scrub);
    fixture.frame();
    assert_near(fixture.scalar(&set, "A"), 0.4, 1e-6);
    for step in 1..10 {
        assert!(!fixture.needs_tick());
        let progress = step as f32 / 10.0;
        source.insert_scalar("P", progress);
        fixture.frame();
        assert_near(fixture.scalar(&set, "A"), progress, 1e-6);
    }

    // Moved by an animation of the progress: it needs ticks until that ends.
    let moves = fixture.animation(2);
    controller.start_animation("Progress", &*moves);
    fixture.frame();
    let ticks = fixture.pass(Duration::from_secs(10));
    assert!((120..=130).contains(&ticks), "{ticks}");
    assert_eq!(fixture.scalar(&set, "A"), 1.0);
    assert!(!fixture.needs_tick());
}

#[test]
fn an_animation_at_a_rate_of_zero_or_back_at_its_start_needs_no_ticks() {
    let fixture = Fixture::new();
    let set = fixture.set_with("A", 0.0);
    let controller = fixture.compositor.create_animation_controller();
    set.start_animation_with_controller("A", &*fixture.animation(10), &controller);
    fixture.frame();
    fixture.pass(Duration::from_secs(5));
    controller.set_playback_rate(0.0);
    fixture.frame();
    assert_eq!(fixture.pass(Duration::from_secs(60)), 0);
    assert_near(fixture.scalar(&set, "A"), 0.5, 0.004);

    controller.set_playback_rate(-1.0);
    fixture.frame();
    let ticks = fixture.pass(Duration::from_secs(60));
    assert!((305..=320).contains(&ticks), "{ticks}");
    assert_eq!(fixture.scalar(&set, "A"), 0.0);

    controller.set_playback_rate(1.0);
    fixture.frame();
    let ticks = fixture.pass(Duration::from_secs(60));
    assert!((620..=632).contains(&ticks), "{ticks}");
    assert_eq!(fixture.scalar(&set, "A"), 1.0);
    assert!(!fixture.needs_tick(), "it ended");
}

#[test]
fn a_controller_that_comes_later_pauses_and_moves_the_animation() {
    let fixture = Fixture::new();
    let set = fixture.set_with("A", 0.0);
    set.start_animation("A", &*fixture.animation(10));
    fixture.frame();
    let controller = set.try_get_animation_controller("A").expect("it runs");
    controller.pause();
    controller.set_progress(0.5);
    fixture.frame();
    assert!(fixture.pass(Duration::from_secs(5)) <= 2);
    assert_eq!(fixture.scalar(&set, "A"), 0.5);
}

#[test]
fn an_animation_that_goes_away_while_it_is_paused_leaves_the_ticks_to_the_others() {
    let fixture = Fixture::new();
    let controller = fixture.compositor.create_animation_controller();
    controller.pause();
    let sets = [(); 3].map(|_| {
        let set = fixture.set_with("A", 0.0);
        set.start_animation_with_controller("A", &*fixture.animation(10), &controller);
        set
    });
    fixture.frame();
    assert!(!fixture.needs_tick());
    // Stopped, replaced by another one, and with its object.
    let [stopped, replaced, disposed] = &sets;
    stopped.stop_animation("A");
    replaced.start_animation("A", &*fixture.animation(1));
    disposed.as_composition_object().dispose();
    fixture.frame();
    assert!(fixture.needs_tick(), "the new one runs");
    assert!((60..=64).contains(&fixture.pass(Duration::from_secs(5))));
    assert_eq!(fixture.scalar(replaced, "A"), 1.0);
    assert!(!fixture.needs_tick());
}

#[test]
fn what_an_animation_moves_is_moved_in_the_same_tick() {
    let fixture = Fixture::new();
    // The one that reads the others is first in the queue, and is queued again by each of them.
    let (sum, twice, moved) = (fixture.set_with("A", 0.0), fixture.set_with("A", 0.0), fixture.set_with("A", 0.0));
    let adds = fixture.compositor.create_expression_animation_with("moved.A + twice.A");
    adds.set_reference_parameter("moved", moved.clone());
    adds.set_reference_parameter("twice", twice.clone());
    sum.start_animation("A", &*adds);
    let doubles = fixture.compositor.create_expression_animation_with("moved.A * 2");
    doubles.set_reference_parameter("moved", moved.clone());
    twice.start_animation("A", &*doubles);
    let many: Vec<_> = (0..200).map(|_| fixture.set_with("A", 0.0)).collect();
    many.iter().for_each(|set| set.start_animation("A", &*fixture.animation(1)));
    moved.start_animation("A", &*fixture.animation(2));
    fixture.frame();
    for _ in 0..150 {
        let value = fixture.scalar(&moved, "A");
        assert_near(fixture.scalar(&twice, "A"), value * 2.0, 1e-5);
        assert_near(fixture.scalar(&sum, "A"), value * 3.0, 1e-5);
        many.iter().for_each(|set| assert_near(fixture.scalar(set, "A"), (value * 2.0).min(1.0), 0.0001));
        fixture.tick();
    }
    assert_eq!(fixture.scalar(&sum, "A"), 3.0);
    assert!(!fixture.needs_tick(), "all have ended, and what follows them needs no ticks");

    // Values that are set go the same way.
    moved.insert_scalar("A", 0.5);
    fixture.frame();
    assert_eq!((fixture.scalar(&twice, "A"), fixture.scalar(&sum, "A")), (1.0, 1.5));
}

/// A visual that turns from 0 to 1 in a hundred seconds, again and again, with two above it. Its animation is on the clock.
struct Turning {
    /// The one that turns, the one above it, and the one above that.
    visuals: [Rc<CompositionVisual>; 3],
    started: Duration,
    fixture: Fixture,
}

impl Turning {
    /// Each of the visuals that may be hidden, by its opacity or its visibility.
    const HIDDEN: [(usize, bool); 6] = [(0, true), (0, false), (1, true), (1, false), (2, true), (2, false)];

    fn new() -> Turning {
        let fixture = Fixture::new();
        let visuals = [(); 3].map(|_| fixture.compositor.create_container_visual());
        visuals[2].children().insert_at_top(visuals[1].clone());
        visuals[1].children().insert_at_top(visuals[0].clone());
        fixture.frame();
        visuals.iter().for_each(|visual| fixture.visual(visual).activate());
        let turns = fixture.animation(100);
        turns.set_iteration_behavior(AnimationIterationBehavior::Forever);
        visuals[0].start_animation("RotationAngle", &*turns);
        let started = fixture.now.get();
        fixture.frame();
        Turning { visuals, started, fixture }
    }

    /// The one that turns needs no ticks while one of the three is hidden or one of the two above it transparent. Its own opacity does not
    /// count: another animation of the same visual may change it.
    fn rests((who, by_opacity): (usize, bool)) -> bool {
        who != 0 || !by_opacity
    }

    fn show(&self, (who, by_opacity): (usize, bool), is_shown: bool) {
        show(&self.visuals[who], by_opacity, is_shown);
        self.fixture.frame();
    }

    /// The last tick gave the one that turns the place of its time.
    #[track_caller]
    fn assert_turned(&self) {
        let rounds = (self.fixture.now.get() - self.started).as_secs_f64() / 100.0;
        assert_near(self.fixture.visual(&self.visuals[0]).rotation_angle(), rounds.fract() as f32, 0.0004);
    }
}

impl Fixture {
    fn visual(&self, visual: &CompositionVisual) -> Rc<ServerCompositionVisual> {
        self.compositor.server().get::<ServerCompositionVisual>(visual.server()).expect("it was committed")
    }
}

fn show(visual: &CompositionVisual, by_opacity: bool, is_shown: bool) {
    if by_opacity {
        visual.set_opacity(if is_shown { 1.0 } else { 0.0 });
    } else {
        visual.set_visible(is_shown);
    }
}

#[test]
fn what_shows_an_element_goes_on_by_itself_and_wakes_what_rests_below_it() {
    let seconds = Duration::from_secs_f64;
    for hidden in Turning::HIDDEN {
        for is_endless in [false, true] {
            let case = format!("{hidden:?} {is_endless}");
            let turning = Turning::new();
            let fixture = &turning.fixture;
            turning.show(hidden, false);
            let ticks = fixture.pass(seconds(10.0));
            assert!(if Turning::rests(hidden) { ticks <= 2 } else { ticks >= 600 }, "{case}: {ticks}");

            // Two seconds: hidden in the first one, seen in the second one. Without an end it goes back the same way, and again.
            let (who, by_opacity) = hidden;
            let visual = &turning.visuals[who];
            let shows = fixture.compositor.create_scalar_key_frame_animation();
            let is_shown = fixture.compositor.create_boolean_key_frame_animation();
            for (key, value) in [(0.5, false), (0.6, true), (1.0, true)] {
                shows.insert_key_frame(key, f32::from(u8::from(value)));
                is_shown.insert_key_frame(key, value);
            }
            for animation in [&**shows, &**is_shown] {
                animation.set_duration(seconds(2.0));
                animation.set_direction(PlaybackDirection::Alternate);
                if is_endless {
                    animation.set_iteration_behavior(AnimationIterationBehavior::Forever);
                }
            }
            if by_opacity {
                visual.start_animation("Opacity", &*shows);
            } else {
                visual.start_animation("Visible", &*is_shown);
            }
            fixture.frame();
            let visual = fixture.visual(visual);
            let steps = [(0.8, false), (1.6, true), (2.0, !is_endless), (1.2, true), (9.0, true)];
            for (time, is_seen) in steps {
                let ticks = fixture.pass(seconds(time));
                assert!(ticks as f64 >= time / 0.016 - 2.0, "{case}: {ticks} ticks in {time} s");
                assert_eq!(visual.visible() && visual.opacity() > 0.5, is_seen, "{case}: {time}");
                turning.assert_turned();
            }
        }
    }
}

#[test]
fn an_element_that_is_seen_again_shows_the_time_that_has_passed() {
    for hidden in Turning::HIDDEN {
        let turning = Turning::new();
        let fixture = &turning.fixture;
        // In the third time the turning one has begun again.
        for time in [10, 30, 70] {
            assert!(fixture.pass(Duration::from_secs(5)) >= 300, "it is seen");
            turning.show(hidden, false);
            let ticks = fixture.pass(Duration::from_secs(time));
            assert!(!Turning::rests(hidden) || ticks <= 2, "{hidden:?}: {ticks}");
            // At once, in the tick that shows it.
            turning.show(hidden, true);
            turning.assert_turned();
        }
    }
}

/// The same for an animation of the opacity or of the visibility: another visual hides what it changes.
#[test]
fn what_fades_or_blinks_below_something_hidden_rests() {
    for hidden in Turning::HIDDEN {
        for by_opacity in [true, false] {
            if hidden.0 == 0 && hidden.1 == by_opacity || hidden == (0, true) {
                // What is hidden is what the animation changes, or a visual that is seen as far as this goes.
                continue;
            }
            let case = format!("{hidden:?} {by_opacity}");
            let turning = Turning::new();
            let fixture = &turning.fixture;
            let fades = fixture.compositor.create_scalar_key_frame_animation();
            let blinks = fixture.compositor.create_boolean_key_frame_animation();
            for (key, value) in [(0.5, false), (1.0, true)] {
                fades.insert_key_frame(key, f32::from(u8::from(value)));
                blinks.insert_key_frame(key, value);
            }
            for animation in [&**fades, &**blinks] {
                animation.set_duration(Duration::from_secs(1));
                animation.set_iteration_behavior(AnimationIterationBehavior::Forever);
            }
            if by_opacity {
                turning.visuals[0].start_animation("Opacity", &*fades);
            } else {
                turning.visuals[0].start_animation("Visible", &*blinks);
            }
            fixture.frame();
            for _ in 0..2 {
                assert!(fixture.pass(Duration::from_secs(5)) >= 300, "{case}: it is seen");
                turning.show(hidden, false);
                let ticks = fixture.pass(Duration::from_secs(10));
                assert!(ticks <= 2, "{case}: {ticks}");
                turning.show(hidden, true);
                turning.assert_turned();
            }
        }
    }
}

#[test]
fn an_animation_with_an_end_ends_on_time_where_nobody_sees_it() {
    for hidden in Turning::HIDDEN {
        for count in [1, 3] {
            let case = format!("{hidden:?} {count}");
            let turning = Turning::new();
            let fixture = &turning.fixture;
            // Beside the one that turns.
            let ends = fixture.compositor.create_container_visual();
            turning.visuals[1].children().insert_at_top(ends.clone());
            fixture.frame();
            let server = fixture.visual(&ends);
            server.activate();
            if hidden.0 == 0 {
                show(&ends, hidden.1, false);
            }
            turning.show(hidden, false);
            fixture.pass(Duration::from_secs(10));

            let batch = fixture.compositor.create_scoped_batch(CompositionBatchTypes::ANIMATION);
            let animation = fixture.animation(2);
            animation.set_iteration_count(count);
            ends.start_animation("RotationAngle", &*animation);
            batch.end();
            let completed = Rc::new(Cell::new(0));
            let told = completed.clone();
            let _subscription = batch.completed(move |_| told.set(told.get() + 1)).detach();
            fixture.frame();
            let time = Duration::from_secs(2 * count as u64);
            fixture.pass(time - Duration::from_millis(100));
            assert_near(server.rotation_angle(), 0.955, 0.02);
            assert_eq!(completed.get(), 0, "{case}: it runs");
            let ticks = fixture.pass(Duration::from_millis(200));
            assert!(ticks >= 5, "{case}: {ticks}");
            assert_eq!((server.rotation_angle(), completed.get()), (1.0, 1), "{case}: it ended while it was hidden");
            let ticks = fixture.pass(Duration::from_secs(10));
            assert!(!Turning::rests(hidden) || ticks <= 2, "{case}: {ticks}");

            turning.show(hidden, true);
            fixture.pass(Duration::from_secs(1));
            assert_eq!((server.rotation_angle(), completed.get()), (1.0, 1), "{case}");
        }
    }
}

/// An item of the clock that writes its number down, and does something once.
struct Item {
    number: u32,
    told: Rc<RefCell<Vec<u32>>>,
    once: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl IServerClockItem for Item {
    fn on_tick(&self) {
        self.told.borrow_mut().push(self.number);
        let once = self.once.borrow_mut().take();
        if let Some(once) = once {
            once();
        }
    }
}

#[test]
fn a_tick_is_for_the_items_that_were_there_when_it_began() {
    let animations = Rc::new(ServerCompositorAnimations::new());
    let told = Rc::new(RefCell::new(Vec::new()));
    let item = |number: u32| -> Rc<Item> { Rc::new(Item { number, told: told.clone(), once: RefCell::new(None) }) };
    let items: Vec<Rc<dyn IServerClockItem>> = (1..100).map(|number| item(number) as Rc<dyn IServerClockItem>).collect();
    let late: Rc<dyn IServerClockItem> = item(200);
    let first = item(0);
    animations.add_to_clock(first.clone());
    items.iter().for_each(|item| animations.add_to_clock(item.clone()));
    // Again: it keeps its one place.
    animations.add_to_clock(items[0].clone());

    let (weak, gone, comes): (Weak<_>, Vec<_>, _) =
        (Rc::downgrade(&animations), items[..98].to_vec(), late.clone());
    *first.once.borrow_mut() = Some(Box::new(move || {
        let animations = weak.upgrade().expect("it ticks");
        gone.iter().for_each(|item| animations.remove_from_clock(item));
        animations.add_to_clock(comes);
    }));
    animations.process();
    assert_eq!(told.take(), (0..100).collect::<Vec<_>>(), "those that left get this tick, the one that came does not");
    animations.process();
    assert_eq!(told.take(), [0, 99, 200]);

    let first: Rc<dyn IServerClockItem> = first;
    animations.remove_from_clock(&items[98]);
    animations.remove_from_clock(&items[98]);
    animations.remove_from_clock(&first);
    assert!(animations.need_next_tick());
    animations.process();
    assert_eq!(told.take(), [200]);
    animations.remove_from_clock(&late);
    assert!(!animations.need_next_tick());
}
