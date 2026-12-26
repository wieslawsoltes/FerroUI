//! What asks the render loop for a tick: an animation whose time stands still gets each tick there is, and needs none.

use super::*;
use crate::easings::LinearEasing;
use crate::reactive::IDisposable;
use crate::server::{IServerClockItem, ServerCompositionPropertySet, ServerCompositorAnimations};
use crate::{
    AsCompositionObject, CompositionPropertySet, Compositor, ICompositionObjectAnimations, ICompositorScheduler,
    StandaloneCompositorScheduler,
};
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
