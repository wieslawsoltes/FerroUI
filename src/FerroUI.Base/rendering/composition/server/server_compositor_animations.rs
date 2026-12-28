use super::{IServerClockItem, ServerObjectAnimations};
use crate::rendering::composition::animations::ClockPlace;
use crate::utilities::HandlerList;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

/// The scaling of the clock of the animations by the global playback rate
/// (WinUI `Compositor.GlobalPlaybackRate`): from the compositor time
/// `base_real` on, the animation time runs at `rate` from `base_scaled`
/// (seconds).
#[derive(Clone, Copy, Debug)]
struct AnimationTimeScale {
    rate: f64,
    base_real: Duration,
    base_scaled: f64,
}

/// The clock items and the dirty animated objects of a server compositor.
#[derive(Default)]
pub struct ServerCompositorAnimations {
    clock_items: HandlerList<dyn IServerClockItem>,
    /// How many of the clock items rest: they get each tick there is, and none is asked for on their behalf.
    resting: Cell<usize>,
    dirty_animated_object_queue: RefCell<VecDeque<Rc<ServerObjectAnimations>>>,
    /// Whether the last tick drew a scene. Where it did not, something may be animated that nobody sees.
    drew_scene: Cell<bool>,
    /// Whether an animation showed or hid a visual in this tick. One that rests because nobody sees it may have had its turn before.
    is_shown_or_hidden: Cell<bool>,
    /// `None` until the global playback rate is set: the animation time is
    /// the compositor time.
    time_scale: Cell<Option<AnimationTimeScale>>,
}

fn same_item(a: &Rc<dyn IServerClockItem>, b: &Rc<dyn IServerClockItem>) -> bool {
    std::ptr::addr_eq(Rc::as_ptr(a), Rc::as_ptr(b))
}

impl ServerCompositorAnimations {
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of an item that has no [`ClockPlace`].
    fn number_of(&self, item: &Rc<dyn IServerClockItem>) -> Option<u64> {
        self.clock_items.snapshot().iter().find(|(_, i)| same_item(i, item)).map(|(number, _)| *number)
    }

    pub fn add_to_clock(&self, item: Rc<dyn IServerClockItem>) {
        if self.number_of(&item).is_none() {
            self.clock_items.add(item);
        }
    }

    pub fn remove_from_clock(&self, item: &Rc<dyn IServerClockItem>) {
        if let Some(number) = self.number_of(item) {
            self.clock_items.remove(number);
        }
    }

    /// The animation of `place` is told every tick from the next one on.
    pub(crate) fn join_clock(&self, place: &ClockPlace, animation: Rc<dyn IServerClockItem>) {
        if place.number.get() == 0 {
            place.number.set(self.clock_items.add(animation));
        }
    }

    pub(crate) fn leave_clock(&self, place: &ClockPlace) {
        self.set_rests(place, false);
        let number = place.number.replace(0);
        if number != 0 {
            self.clock_items.remove(number);
        }
    }

    /// Whether the animation of `place` rests, which an animation that is not on the clock does not.
    pub(crate) fn set_rests(&self, place: &ClockPlace, rests: bool) {
        if place.number.get() == 0 || place.rests.replace(rests) == rests {
            return;
        }
        self.resting.set(if rests { self.resting.get() + 1 } else { self.resting.get() - 1 });
    }

    /// Whether an animation rests, and may have to be told that it is seen.
    pub(crate) fn has_resting(&self) -> bool {
        self.resting.get() != 0
    }

    /// The tick drew a scene, or did not: for the next one.
    pub(crate) fn scene_was_drawn(&self, drawn: bool) {
        self.drew_scene.set(drawn);
    }

    /// Whether the last tick drew no scene.
    pub(crate) fn drew_nothing(&self) -> bool {
        !self.drew_scene.get()
    }

    pub(crate) fn visibility_changed(&self) {
        self.is_shown_or_hidden.set(true);
    }

    pub fn process(&self) {
        self.is_shown_or_hidden.set(false);
        for (_, animation) in self.clock_items.snapshot().iter() {
            animation.on_tick();
        }

        loop {
            let Some(animation) = self.dirty_animated_object_queue.borrow_mut().pop_front() else { break };
            // It may be queued again by its own evaluation.
            animation.is_queued.set(false);
            animation.evaluate_animations();
        }
    }

    /// Whether the time changes a value by itself, or something changed after the animations of this tick.
    pub fn need_next_tick(&self) -> bool {
        let resting = self.resting.get();
        self.clock_items.len() > resting
            || resting != 0 && self.is_shown_or_hidden.get()
            || !self.dirty_animated_object_queue.borrow().is_empty()
    }

    /// The time of the animations at the compositor time `real`: the
    /// compositor time, scaled by the global playback rate from the moment
    /// the rate was set. Animations are started and evaluated at this time,
    /// so a rate of 0.5 runs every animation at half speed.
    pub fn animation_time(&self, real: Duration) -> Duration {
        let Some(scale) = self.time_scale.get() else { return real };
        let scaled = scale.base_scaled + (real.as_secs_f64() - scale.base_real.as_secs_f64()) * scale.rate;
        Duration::from_secs_f64(if scaled.is_finite() { scaled.max(0.0) } else { 0.0 })
    }

    /// The global playback rate (1 until it is set).
    pub fn global_playback_rate(&self) -> f64 {
        self.time_scale.get().map_or(1.0, |scale| scale.rate)
    }

    /// Sets the global playback rate from the compositor time `real_now` on:
    /// the animation time goes on from where it is at that moment.
    pub fn set_global_playback_rate(&self, rate: f64, real_now: Duration) {
        let rate = if rate.is_finite() { rate.max(0.0) } else { 1.0 };
        let base_scaled = self.animation_time(real_now).as_secs_f64();
        self.time_scale.set(Some(AnimationTimeScale { rate, base_real: real_now, base_scaled }));
    }

    pub fn add_dirty_animated_object(&self, obj: Rc<ServerObjectAnimations>) {
        if !obj.is_queued.replace(true) {
            self.dirty_animated_object_queue.borrow_mut().push_back(obj);
        }
    }
}
