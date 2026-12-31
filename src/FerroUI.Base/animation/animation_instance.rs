use crate::animation::animators::{interpolate_erased, ErasedAnimator};
use crate::animation::clock_rows::{ClockRow, RowPlace, Tick};
use crate::animation::dispose_animation_instance_subject::DisposeAnimationInstanceSubject;
use crate::animation::easings::Easing;
use crate::animation::{
    Animatable, Animation, ClockTime, FillMode, IClock, IterationType, PlayState, PlaybackDirection,
    SignedDuration,
};
use crate::data::BindingPriority;
use crate::property_store::AnimValue;
use crate::reactive::{
    IDisposable, IObservable, IObserver, ObservableError, SingleSubscriberObservableBase, Subscription,
};
use crate::{BoxedValue, Ref, Visual, WeakRef};
use ferroui_system::cell::RefCell;
use std::cell::Cell;
use std::fmt;
use std::rc::{Rc, Weak};

const PRECISION_IN_TICKS: i64 = 10_000;

/// An error that ends a running animation: an animation setting that is
/// invalid at the time of a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnimationError(pub String);

impl fmt::Display for AnimationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for AnimationError {}

/// The settings of `animation` that a new instance refuses (#567): the error of the first
/// negative speed ratio, delay, duration or delay between iterations, or of an iteration count
/// above `i64::MAX`, in the order an instance reads them, with its message.
pub(crate) fn validate_timing(animation: &Animation) -> Result<(), AnimationError> {
    check_speed_ratio(animation.speed_ratio())?;
    check_delay(animation.delay())?;
    check_duration(animation.duration())?;
    check_delay_between_iterations(animation.delay_between_iterations())?;
    let iteration_count = animation.iteration_count();
    if iteration_count.repeat_type() == IterationType::Many {
        check_iteration_count(iteration_count.value())?;
    }
    Ok(())
}

fn check_speed_ratio(value: f64) -> Result<(), AnimationError> {
    if value < 0.0 {
        return Err(AnimationError("SpeedRatio value cannot be negative.".to_string()));
    }
    Ok(())
}

fn check_delay(value: SignedDuration) -> Result<(), AnimationError> {
    if value < SignedDuration::ZERO {
        return Err(AnimationError("Delay value cannot be negative.".to_string()));
    }
    Ok(())
}

fn check_duration(value: SignedDuration) -> Result<(), AnimationError> {
    if value < SignedDuration::ZERO {
        return Err(AnimationError("Duration value cannot be negative.".to_string()));
    }
    Ok(())
}

fn check_delay_between_iterations(value: SignedDuration) -> Result<(), AnimationError> {
    if value < SignedDuration::ZERO {
        return Err(AnimationError("DelayBetweenIterations value cannot be negative.".to_string()));
    }
    Ok(())
}

fn check_iteration_count(value: u64) -> Result<(), AnimationError> {
    if value > i64::MAX as u64 {
        return Err(AnimationError("IterationCount value cannot be larger than long.MaxValue.".to_string()));
    }
    Ok(())
}

/// Handles interpolation and time-related functions for keyframe
/// animations: one run of one animator of an animation on one control. It
/// is the observable that is bound to the animated property.
///
/// Compiled once for all value types (driven by [`ErasedAnimator`]).
pub(crate) struct AnimationInstance {
    this: Weak<AnimationInstance>,
    core: SingleSubscriberObservableBase<AnimValue>,
    animator: Rc<dyn ErasedAnimator>,
    animation: Ref<Animation>,
    // Weak: the control's value store owns the binding that owns this
    // instance.
    target_control: WeakRef<Animatable>,
    visual_target: Option<WeakRef<Visual>>,
    restart_on_reattach: Option<Weak<DisposeAnimationInstanceSubject>>,
    on_complete_action: Option<Rc<dyn Fn()>>,
    /// The run is a row of the table of its clock, as long as it goes on.
    place: RowPlace,
    property_changed_sub: RefCell<Option<Subscription>>,
    visibility_changed_sub: RefCell<Option<Subscription>>,
    detached_sub: RefCell<Option<Subscription>>,
    base_clock: Rc<dyn IClock>,
    /// The time of the run, which starts with the first tick and stands still while the run is paused.
    time: ClockTime,
    /// How often the animation had changed when the run read its properties ([`Animation::changes`]).
    read_at: Cell<Option<u64>>,
    ease_func: RefCell<Easing>,
    neutral_value: RefCell<Option<BoxedValue>>,
    fill_mode: Cell<FillMode>,
    is_first_frame: Cell<bool>,
    scoped_fill_complete: Cell<bool>,
    is_in_first_initial_delay: Cell<bool>,
    /// What the last tick gave, kept only for a run that fills with it.
    last_interp_value: RefCell<Option<AnimValue>>,
    initial_kf_value: RefCell<Option<AnimValue>>,
    iteration_count: Cell<Option<i64>>,
    initial_delay: Cell<SignedDuration>,
    iteration_delay: Cell<SignedDuration>,
    duration: Cell<SignedDuration>,
    time_prev: Cell<SignedDuration>,
    anim_time_prev: Cell<f64>,
    playback_direction: Cell<PlaybackDirection>,
    playback_direction_prev: Cell<PlaybackDirection>,
    speed_ratio: Cell<f64>,
    speed_ratio_prev: Cell<f64>,
    time_moves_backwards: Cell<bool>,
    time_of_last_change: Cell<SignedDuration>,
    anim_time_of_last_change: Cell<f64>,
    should_pause_on_invisible: bool,
}

/// Holds the instance strongly: a running animation stays alive until it
/// completes or is disposed, whether or not its subscription is kept.
struct RunRow(Rc<AnimationInstance>);

impl ClockRow for RunRow {
    fn tick(&self, tick: &Tick) {
        if self.0.place.is_ticked_by(tick) {
            self.0.tick(tick.time);
        }
    }
}

impl AnimationInstance {
    /// Creates the instance. Panics when a setting of the animation is
    /// invalid.
    pub(crate) fn new(
        animation: Ref<Animation>,
        control: &Ref<Animatable>,
        animator: Rc<dyn ErasedAnimator>,
        base_clock: Rc<dyn IClock>,
        on_complete: Option<Rc<dyn Fn()>>,
        should_pause_on_invisible: bool,
        visual_target: Option<&Ref<Visual>>,
        restart_on_reattach: Option<Weak<DisposeAnimationInstanceSubject>>,
    ) -> Rc<Self> {
        let ease_func = animation.easing();
        let instance = Rc::new_cyclic(|this| Self {
            this: this.clone(),
            core: SingleSubscriberObservableBase::new(),
            animator,
            animation,
            target_control: control.downgrade(),
            visual_target: visual_target.map(Ref::downgrade),
            restart_on_reattach,
            on_complete_action: on_complete,
            place: RowPlace::default(),
            property_changed_sub: RefCell::new(None),
            visibility_changed_sub: RefCell::new(None),
            detached_sub: RefCell::new(None),
            base_clock,
            time: ClockTime::default(),
            read_at: Cell::new(None),
            ease_func: RefCell::new(ease_func),
            neutral_value: RefCell::new(None),
            fill_mode: Cell::new(FillMode::None),
            is_first_frame: Cell::new(true),
            scoped_fill_complete: Cell::new(false),
            is_in_first_initial_delay: Cell::new(true),
            last_interp_value: RefCell::new(None),
            initial_kf_value: RefCell::new(None),
            iteration_count: Cell::new(None),
            initial_delay: Cell::new(SignedDuration::ZERO),
            iteration_delay: Cell::new(SignedDuration::ZERO),
            duration: Cell::new(SignedDuration::ZERO),
            time_prev: Cell::new(SignedDuration::ZERO),
            anim_time_prev: Cell::new(0.0),
            playback_direction: Cell::new(PlaybackDirection::Normal),
            playback_direction_prev: Cell::new(PlaybackDirection::Normal),
            speed_ratio: Cell::new(1.0),
            speed_ratio_prev: Cell::new(1.0),
            time_moves_backwards: Cell::new(false),
            time_of_last_change: Cell::new(SignedDuration::ZERO),
            anim_time_of_last_change: Cell::new(0.0),
            should_pause_on_invisible,
        });
        if let Err(error) = instance.fetch_properties() {
            panic!("{error}");
        }
        instance
    }

    #[inline]
    fn anim_value_or_default(&self, cell: &RefCell<Option<AnimValue>>) -> AnimValue {
        let value = cell.borrow().clone();
        value.unwrap_or_else(|| self.animator.default_value_anim())
    }

    #[cold]
    #[optimize(size)]
    fn boxed_value_or_default(&self, cell: &RefCell<Option<BoxedValue>>) -> BoxedValue {
        let value = cell.borrow().clone();
        value.unwrap_or_else(|| self.animator.default_value_anim().into_boxed())
    }

    fn fetch_properties(&self) -> Result<(), AnimationError> {
        let animation = &self.animation;
        self.speed_ratio_prev.set(self.speed_ratio.get());
        self.playback_direction_prev.set(self.playback_direction.get());
        let changes = animation.changes();
        if self.read_at.replace(Some(changes)) == Some(changes) {
            return Ok(());
        }

        animation.update_easing(&self.ease_func);
        self.speed_ratio.set(animation.speed_ratio());
        check_speed_ratio(self.speed_ratio.get())?;

        self.initial_delay.set(animation.delay());
        check_delay(self.initial_delay.get())?;

        self.duration.set(animation.duration());
        check_duration(self.duration.get())?;

        self.iteration_delay
            .set(animation.delay_between_iterations());
        check_delay_between_iterations(self.iteration_delay.get())?;

        let iteration_count = animation.iteration_count();
        if iteration_count.repeat_type() == IterationType::Many {
            check_iteration_count(iteration_count.value())?;
            self.iteration_count
                .set(Some(iteration_count.value() as i64));
        } else {
            self.iteration_count.set(None);
        }

        self.playback_direction.set(animation.playback_direction());
        self.fill_mode.set(animation.fill_mode());
        Ok(())
    }

    fn unsubscribed(&self) {
        // Guard against reentrancy: `do_complete` can trigger `unsubscribed`
        // via the completion action's disposal chain, and then the completion
        // itself calls it again.
        if self.place.number() == 0 {
            return;
        }
        self.place.leave();

        // Animation may have been stopped before it has finished.
        if self.can_apply_final_fill() && !self.animation.keeps_fill_at_animation_priority() {
            let value = self.anim_value_or_default(&self.last_interp_value);
            self.apply_final_fill(&value);
        }

        let property_changed_sub = self.property_changed_sub.borrow_mut().take();
        if let Some(subscription) = property_changed_sub {
            subscription.dispose();
        }
        self.time.set_play_state(PlayState::Stop);

        let visibility_changed_sub = self.visibility_changed_sub.borrow_mut().take();
        if let Some(subscription) = visibility_changed_sub {
            subscription.dispose();
        }
        let detached_sub = self.detached_sub.borrow_mut().take();
        if let Some(subscription) = detached_sub {
            subscription.dispose();
        }
    }

    fn subscribed(&self) {
        let Some(this) = self.this.upgrade() else {
            return;
        };
        self.time.begin();
        self.place.begin(Rc::new(RunRow(this)), &self.base_clock);

        if let Some(visual) = self.visual_target.as_ref().and_then(WeakRef::upgrade) {
            if self.should_pause_on_invisible {
                let weak_run = self.this.clone();
                let weak_visual = visual.downgrade();
                let subscription = visual.is_effectively_visible_changed(move || {
                    let (Some(run), Some(visual)) = (weak_run.upgrade(), weak_visual.upgrade())
                    else {
                        return;
                    };
                    run.set_is_visible(visual.is_effectively_visible());
                });
                *self.visibility_changed_sub.borrow_mut() = Some(subscription);

                // If already invisible when animation starts, pause immediately.
                self.set_is_visible(visual.is_effectively_visible());
            }

            // Stop and dispose the animation when detached from the visual tree.
            let this = self.this.clone();
            let weak_visual = visual.downgrade();
            let subscription = visual.detached_from_visual_tree(move |_| {
                if let Some(this) = this.upgrade() {
                    let was_running = this.place.number() != 0;
                    this.do_complete(false);
                    if was_running {
                        if let (Some(subject), Some(visual)) = (
                            this.restart_on_reattach.as_ref().and_then(Weak::upgrade),
                            weak_visual.upgrade(),
                        ) {
                            subject.on_detached_while_running(&visual);
                        }
                    }
                }
            });
            *self.detached_sub.borrow_mut() = Some(subscription);
        }

        if let (Some(control), Some(property)) = (self.target_control.upgrade(), self.animator.base().property()) {
            let this = self.this.clone();
            let subscription = control.property_changed_for(property.id(), move |e| {
                if e.priority() > BindingPriority::Animation {
                    if let Some(this) = this.upgrade() {
                        this.update_neutral_value();
                    }
                }
            }).detach();
            *self.property_changed_sub.borrow_mut() = Some(Subscription::new(subscription));
        }
        self.update_neutral_value();
    }

    /// The time of the run stands still while its element is not visible, and the clock is asked for no frames for it.
    fn set_is_visible(&self, is_visible: bool) {
        match self.time.play_state() {
            PlayState::Run if !is_visible => {
                self.time.set_play_state(PlayState::Pause);
                self.place.rest();
            }
            PlayState::Pause if is_visible => {
                self.time.set_play_state(PlayState::Run);
                if let Some(time) = self.place.goes_on() {
                    self.time.leave_out_up_to(time);
                }
            }
            _ => {}
        }
    }

    /// A tick of the clock the run is on.
    fn tick(&self, clock_time: SignedDuration) {
        let Some(frame_tick) = self.time.advance(clock_time) else { return };
        // Paused before the first tick: the time starts all the same.
        if self.time.play_state() == PlayState::Pause {
            return;
        }

        // The animated object is gone without the animation having been
        // disposed: end it, which releases the clock.
        // SAFETY: nothing is done with the control.
        if unsafe { self.target_control.with_live(|_| ()) }.is_none() {
            self.do_complete(true);
            return;
        }

        if let Err(error) = self.internal_step(frame_tick) {
            let error: ObservableError = Rc::new(error);
            self.core.publish_error(error, || self.unsubscribed());
        }
    }

    fn can_apply_final_fill(&self) -> bool {
        matches!(self.fill_mode.get(), FillMode::Forward | FillMode::Both)
    }

    fn apply_final_fill(&self, interpolated_value: &AnimValue) {
        if let Some(control) = self.target_control.upgrade() {
            self.animator.apply_final_fill_anim(&control, interpolated_value);
        }
    }

    fn do_complete(&self, stop_as_is: bool) {
        let scoped_fill = self.animation.keeps_fill_at_animation_priority();
        if scoped_fill && self.scoped_fill_complete.replace(true) {
            return;
        }
        if !stop_as_is {
            // Update the last value because the completion might perform the
            // final fill, and the filled value has to be snapped to the last
            // value that the animation would reach if it was left running in
            // its current state.
            let is_iteration_reversed = Self::is_iteration_reversed(
                self.is_alternating_playback_direction(),
                self.iteration_count.get().map(|count| count + 1),
            );
            let value = self.find_edge_value(self.is_anim_time_going_backwards(), is_iteration_reversed);
            self.last_interp_value.replace(Some(value));
        }

        if scoped_fill && self.can_apply_final_fill() {
            // Keep the original binding/frame after the clock completes. Creating a new
            // value frame here would incorrectly raise an older program above a newer one.
            let value = self.anim_value_or_default(&self.last_interp_value);
            self.core.publish_next(value);
            self.unsubscribed();
            if let Some(on_complete) = &self.on_complete_action {
                on_complete();
            }
            return;
        }
        if let Some(on_complete) = &self.on_complete_action {
            on_complete();
        }
        self.core.publish_completed(|| self.unsubscribed());
    }

    fn do_initial_delay(&self) {
        if self.is_in_first_initial_delay.get()
            && !matches!(self.fill_mode.get(), FillMode::Backward | FillMode::Both)
        {
            return;
        }

        let value = self.anim_value_or_default(&self.initial_kf_value);
        self.core.publish_next(value);
    }

    fn do_iteration_delay(&self, is_iteration_reversed: bool) {
        self.publish(self.find_edge_value(false, is_iteration_reversed));
    }

    /// Gives the observer the value of a tick.
    #[inline]
    fn publish(&self, value: AnimValue) {
        if self.can_apply_final_fill() {
            self.last_interp_value.replace(Some(value.clone()));
        }
        self.core.publish_next(value);
    }

    fn do_play_states(&self) {
        if self.base_clock.play_state() == PlayState::Stop {
            self.do_complete(true);
        }

        if self.is_first_frame.get() {
            // In first frame of animation we determine the expected direction of time.
            let direction = self.animation.playback_direction();
            self.time_moves_backwards.set(matches!(
                direction,
                PlaybackDirection::Reverse | PlaybackDirection::AlternateReverse
            ));

            let base = self.animator.base();
            let count = base.count();
            assert!(count != 0, "Sequence contains no elements");
            let initial_key_frame = if self.time_moves_backwards.get() {
                base.get(count - 1)
            } else {
                base.get(0)
            };
            let neutral = self.boxed_value_or_default(&self.neutral_value);
            let initial_value = self.animator.resolve_frame_value(&initial_key_frame, &neutral);
            self.initial_kf_value.replace(Some(AnimValue::Boxed(initial_value)));

            self.is_first_frame.set(false);
        }
    }

    fn is_iteration_reversed(
        is_alternating_playback_direction: bool,
        iteration_index: Option<i64>,
    ) -> bool {
        if is_alternating_playback_direction {
            // An unknown index (an infinite animation) compares unequal to
            // zero.
            iteration_index.is_none_or(|index| (index & 1) != 0)
        } else {
            false
        }
    }

    /// The value at the end of an iteration that the time runs to.
    fn find_edge_value(&self, is_anim_time_going_backwards: bool, is_iteration_reversed: bool) -> AnimValue {
        let final_ease_value = if is_anim_time_going_backwards ^ is_iteration_reversed {
            0.0
        } else {
            1.0
        };
        self.interpolate(final_ease_value)
    }

    /// Eases `normalized` and interpolates the key frames at the result.
    #[inline]
    fn interpolate(&self, normalized: f64) -> AnimValue {
        let eased_time = self.ease_func.borrow().ease(normalized);
        interpolate_erased(&*self.animator, eased_time, &self.neutral_value)
    }

    fn is_anim_time_going_backwards(&self) -> bool {
        matches!(
            self.playback_direction.get(),
            PlaybackDirection::Reverse | PlaybackDirection::AlternateReverse
        )
    }

    fn is_alternating_playback_direction(&self) -> bool {
        matches!(
            self.playback_direction.get(),
            PlaybackDirection::Alternate | PlaybackDirection::AlternateReverse
        )
    }

    /// Handles all possible cases of applying the initial delay and
    /// clamping. Returns whether the time is inside the delay.
    fn apply_initial_delay(&self, anim_time: &mut i64) -> bool {
        let delay = self.initial_delay.get().ticks() / PRECISION_IN_TICKS;
        if self.iteration_count.get().is_some() {
            *anim_time -= delay;
            if *anim_time <= 0 {
                if *anim_time < -delay {
                    *anim_time = -delay;
                }
                return true;
            }
        } else {
            // Determine the interval of initial delay.
            let low = -delay;
            let high = 0;

            // Handle all 3 location cases based on above interval.
            if *anim_time < low {
                *anim_time += delay;
                if *anim_time > 0 {
                    *anim_time = 0;
                    return true;
                }
            } else if *anim_time > high {
                *anim_time -= delay;
                if *anim_time < 0 {
                    *anim_time = 0;
                    return true;
                }
            } else {
                *anim_time = 0;
                return true;
            }
        }
        false
    }

    fn apply_limited_clamp(&self, anim_time: &mut f64) {
        if self.time_moves_backwards.get() {
            if *anim_time > 0.0 {
                *anim_time = 0.0;
            }
        } else if *anim_time < 0.0 {
            *anim_time = 0.0;
        }
    }

    fn internal_step(&self, time: SignedDuration) -> Result<(), AnimationError> {
        self.do_play_states();
        if self.scoped_fill_complete.get() {
            return Ok(());
        }

        self.fetch_properties()?;

        if self.speed_ratio.get() != self.speed_ratio_prev.get()
            || self.playback_direction.get() != self.playback_direction_prev.get()
        {
            // Remember the time when speed changed.
            // All we can know is that it changed some time between current and prev frame.
            // We assume that this happened exactly at prev frame.
            self.time_of_last_change.set(self.time_prev.get());
            self.anim_time_of_last_change.set(self.anim_time_prev.get());
        }

        let is_anim_time_going_backwards = self.is_anim_time_going_backwards();

        // Combine SpeedRatio and PlaybackDirection into a single signed speed ratio.
        let speed_ratio = if is_anim_time_going_backwards {
            -self.speed_ratio.get()
        } else {
            self.speed_ratio.get()
        };

        // Calculate animation time. That's time that has passed inside
        // the animation since its beginning.
        let time_since_last_change = time - self.time_of_last_change.get();
        let anim_time_since_last_change =
            time_since_last_change.ticks() as f64 * speed_ratio / PRECISION_IN_TICKS as f64;
        let mut anim_time_exact = self.anim_time_of_last_change.get() + anim_time_since_last_change;

        let iteration_count = self.iteration_count.get();
        if iteration_count.is_some() {
            // Make sure animation time is inside a valid interval.
            self.apply_limited_clamp(&mut anim_time_exact);
        }

        self.time_prev.set(time);
        self.anim_time_prev.set(anim_time_exact);
        let anim_time = anim_time_exact as i64;

        // Get animation time oriented in the direction of time. Animation running in
        // same direction as it was on first frame will always increase this variable.
        let mut anim_time_positive = if self.time_moves_backwards.get() {
            -anim_time
        } else {
            anim_time
        };

        if self.initial_delay.get() > SignedDuration::ZERO {
            let is_currently_inside_delay = self.apply_initial_delay(&mut anim_time_positive);
            if is_currently_inside_delay {
                self.do_initial_delay();
                return Ok(());
            }
            self.is_in_first_initial_delay.set(false);
        }

        let iter_duration = self.duration.get().ticks() / PRECISION_IN_TICKS;
        let iter_delay = self.iteration_delay.get().ticks() / PRECISION_IN_TICKS;
        let iter_duration_total = iter_duration + iter_delay;

        // An iteration with no duration can't be interpolated, no matter how long the
        // delay between iterations is: end the animation and snap to its final value.
        if iter_duration <= 0 {
            self.do_complete(false);
            return Ok(());
        }

        // Calculate current iteration info.
        let mut iter_index = anim_time_positive / iter_duration_total;
        let mut iter_time = anim_time_positive % iter_duration_total;

        let mut playback_reversed = anim_time_positive < 0;

        if playback_reversed {
            // Animation time is behind the starting point of animation.

            // First negative iteration has index -1, first positive iteration has index 0.
            iter_index -= 1;

            // Move iteration delay to the front of iteration, which is (when moving
            // backwards through animation time) effectively at the end of iteration.
            iter_time = -iter_time;
        }

        playback_reversed ^= self.time_moves_backwards.get()
            ^ Self::is_iteration_reversed(
                self.is_alternating_playback_direction(),
                Some(iter_index),
            );

        let iters_until_end = iteration_count.map(|count| count - iter_index);

        // End animation when limit is reached.
        if iters_until_end.is_some_and(|iters| iters <= 0) {
            self.do_complete(false);
            return Ok(());
        }

        if iter_time > iter_duration && iter_time <= iter_duration_total && iter_delay > 0 {
            // The last iteration's trailing delay should be skipped.
            if iters_until_end.is_some_and(|iters| iters <= 1) {
                self.do_complete(false);
                return Ok(());
            }

            self.do_iteration_delay(playback_reversed);
        } else if iter_time <= iter_duration {
            // Ease and interpolate.
            let mut normalized = iter_time as f64 / iter_duration as f64;
            if playback_reversed {
                normalized = 1.0 - normalized;
            }

            self.publish(self.interpolate(normalized));
        }
        Ok(())
    }

    fn update_neutral_value(&self) {
        let Some(control) = self.target_control.upgrade() else {
            return;
        };
        let value = self.animator.neutral_value_boxed(&control);
        self.neutral_value.replace(Some(value));
    }
}

impl IObservable<AnimValue> for AnimationInstance {
    fn subscribe(&self, observer: Rc<dyn IObserver<AnimValue>>) -> Rc<dyn IDisposable> {
        self.core.subscribe(observer, || self.subscribed());
        ferroui_system::expected!(self.this.upgrade(), "the instance is alive while it is being subscribed to")
    }
}

impl IDisposable for AnimationInstance {
    fn dispose(&self) {
        self.core.dispose(|| self.unsubscribed());
    }
}
