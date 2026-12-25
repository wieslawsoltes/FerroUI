use crate::animation::animators::{interpolation_handler, Animator, AnimatorBase};
use crate::animation::easings::Easing;
use crate::animation::clock_rows::{ClockRow, RowPlace, Tick};
use crate::animation::{
    Animatable, Animation, AnimatorKeyFrame, ClockTime, FillMode, IClock, IterationType, PlayState, PlaybackDirection,
    SignedDuration,
};
use crate::data::BindingPriority;
use crate::reactive::{
    IDisposable, IObservable, IObserver, ObservableError, SingleSubscriberObservableBase, Subscription,
};
use crate::{Ref, Visual, WeakRef};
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

/// What a run does with the values it animates. This is the only part of a run that is compiled
/// for each value type; the time, the states and the subscriptions of a run are
/// [`AnimationRun`], which is the same for all (docs/binary-size.md, section 4.40).
pub(crate) trait RunValues {
    /// The part that does not know the type.
    fn run(&self) -> &AnimationRun;

    /// The key frames and the target property.
    fn animator(&self) -> &AnimatorBase;

    /// Reads the value that stands in for what no key frame covers.
    fn update_neutral_value(&self, control: &Animatable);

    /// Takes the value of the key frame a run starts at.
    fn take_initial_value(&self, frame: &AnimatorKeyFrame);

    /// Interpolates the key frames at the eased position `position`: the last value of the run.
    fn move_to(&self, position: f64);

    /// Gives the observer the last value.
    fn publish_last_value(&self);

    /// Gives the observer the value of the key frame a run starts at.
    fn publish_initial_value(&self);

    /// Writes the last value to the target property for good.
    fn apply_final_fill(&self);

    fn publish_completed(&self);

    fn publish_error(&self, error: ObservableError);
}

/// Handles interpolation and time-related functions for keyframe
/// animations: one run of one animator of an animation on one control. It
/// is the observable that is bound to the animated property.
pub(crate) struct AnimationInstance<A: Animator> {
    this: Weak<AnimationInstance<A>>,
    run: AnimationRun,
    core: SingleSubscriberObservableBase<A::Value>,
    animator: Rc<A>,
    neutral_value: RefCell<A::Value>,
    last_interp_value: RefCell<A::Value>,
    initial_kf_value: RefCell<A::Value>,
}

impl<A: Animator> AnimationInstance<A> {
    /// Creates the instance. Panics when a setting of the animation is
    /// invalid.
    pub(crate) fn new(
        animation: Ref<Animation>,
        control: &Ref<Animatable>,
        animator: Rc<A>,
        base_clock: Rc<dyn IClock>,
        on_complete: Option<Rc<dyn Fn()>>,
        should_pause_on_invisible: bool,
        visual_target: Option<&Ref<Visual>>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| Self {
            this: this.clone(),
            run: AnimationRun::new(
                this.clone(),
                animation,
                control,
                base_clock,
                on_complete,
                should_pause_on_invisible,
                visual_target,
            ),
            core: SingleSubscriberObservableBase::new(),
            animator,
            neutral_value: RefCell::default(),
            last_interp_value: RefCell::default(),
            initial_kf_value: RefCell::default(),
        })
    }
}

impl<A: Animator> RunValues for AnimationInstance<A> {
    fn run(&self) -> &AnimationRun {
        &self.run
    }

    fn animator(&self) -> &AnimatorBase {
        self.animator.base()
    }

    fn update_neutral_value(&self, control: &Animatable) {
        *self.neutral_value.borrow_mut() = self.animator.neutral_value(control);
    }

    fn take_initial_value(&self, frame: &AnimatorKeyFrame) {
        let value = self.animator.key_value(frame).unwrap_or_else(|| self.neutral_value.borrow().clone());
        *self.initial_kf_value.borrow_mut() = value;
    }

    fn move_to(&self, position: f64) {
        let neutral_value = self.neutral_value.borrow().clone();
        let value = interpolation_handler(&*self.animator, position, &neutral_value);
        *self.last_interp_value.borrow_mut() = value;
    }

    fn publish_last_value(&self) {
        let value = self.last_interp_value.borrow().clone();
        self.core.publish_next(value);
    }

    fn publish_initial_value(&self) {
        let value = self.initial_kf_value.borrow().clone();
        self.core.publish_next(value);
    }

    fn apply_final_fill(&self) {
        let value = self.last_interp_value.borrow().clone();
        if let Some(control) = self.run.target_control.upgrade() {
            self.animator.keep_value(&control, value);
        }
    }

    fn publish_completed(&self) {
        self.core.publish_completed(|| self.run.unsubscribed(self));
    }

    fn publish_error(&self, error: ObservableError) {
        self.core.publish_error(error, || self.run.unsubscribed(self));
    }
}

impl<A: Animator> IObservable<A::Value> for AnimationInstance<A> {
    fn subscribe(&self, observer: Rc<dyn IObserver<A::Value>>) -> Rc<dyn IDisposable> {
        self.core.subscribe(observer, || self.run.subscribed(self));
        ferroui_system::expected!(self.this.upgrade(), "the instance is alive while it is being subscribed to")
    }
}

impl<A: Animator> IDisposable for AnimationInstance<A> {
    fn dispose(&self) {
        self.core.dispose(|| self.run.unsubscribed(self));
    }
}

/// The part of a run that does not know the type of its values: the time, the states and the
/// subscriptions. Its methods get the values they work on as `values`, the instance that embeds
/// it.
pub(crate) struct AnimationRun {
    this: Weak<dyn RunValues>,
    animation: Ref<Animation>,
    // Weak: the control's value store owns the binding that owns this
    // instance.
    target_control: WeakRef<Animatable>,
    visual_target: Option<WeakRef<Visual>>,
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
    fill_mode: Cell<FillMode>,
    is_first_frame: Cell<bool>,
    scoped_fill_complete: Cell<bool>,
    is_in_first_initial_delay: Cell<bool>,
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
struct RunRow(Rc<dyn RunValues>);

impl ClockRow for RunRow {
    fn tick(&self, tick: &Tick) {
        let run = self.0.run();
        if run.place.is_ticked_by(tick) {
            run.tick(&*self.0, tick.time);
        }
    }

    /// It stands still.
    fn clock_ended(&self, _error: Option<ObservableError>) {}
}

impl AnimationRun {
    /// Panics when a setting of the animation is invalid.
    fn new(
        this: Weak<dyn RunValues>,
        animation: Ref<Animation>,
        control: &Ref<Animatable>,
        base_clock: Rc<dyn IClock>,
        on_complete: Option<Rc<dyn Fn()>>,
        should_pause_on_invisible: bool,
        visual_target: Option<&Ref<Visual>>,
    ) -> Self {
        let ease_func = animation.easing();
        let run = Self {
            this,
            animation,
            target_control: control.downgrade(),
            visual_target: visual_target.map(Ref::downgrade),
            on_complete_action: on_complete,
            place: RowPlace::default(),
            property_changed_sub: RefCell::new(None),
            visibility_changed_sub: RefCell::new(None),
            detached_sub: RefCell::new(None),
            base_clock,
            time: ClockTime::default(),
            read_at: Cell::new(None),
            ease_func: RefCell::new(ease_func),
            fill_mode: Cell::new(FillMode::None),
            is_first_frame: Cell::new(true),
            scoped_fill_complete: Cell::new(false),
            is_in_first_initial_delay: Cell::new(true),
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
        };
        if let Err(error) = run.fetch_properties() {
            panic!("{error}");
        }
        run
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

    fn unsubscribed(&self, values: &dyn RunValues) {
        // Guard against reentrancy: `do_complete` can trigger `unsubscribed`
        // via the completion action's disposal chain, and then the completion
        // itself calls it again.
        if self.place.number() == 0 {
            return;
        }
        self.place.leave();

        // Animation may have been stopped before it has finished.
        if self.can_apply_final_fill() && !self.animation.keeps_fill_at_animation_priority() {
            values.apply_final_fill();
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

    fn subscribed(&self, values: &dyn RunValues) {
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
                    run.run().set_is_visible(visual.is_effectively_visible());
                });
                *self.visibility_changed_sub.borrow_mut() = Some(subscription);

                // If already invisible when animation starts, pause immediately.
                self.set_is_visible(visual.is_effectively_visible());
            }

            // Stop and dispose the animation when detached from the visual tree.
            let this = self.this.clone();
            let subscription = visual.detached_from_visual_tree(move |_| {
                if let Some(this) = this.upgrade() {
                    this.run().do_complete(&*this, false);
                }
            });
            *self.detached_sub.borrow_mut() = Some(subscription);
        }

        if let (Some(control), Some(property)) = (self.target_control.upgrade(), values.animator().property()) {
            let this = self.this.clone();
            let subscription = control.property_changed_for(property.id(), move |e| {
                if e.priority() > BindingPriority::Animation {
                    if let Some(this) = this.upgrade() {
                        this.run().update_neutral_value(&*this);
                    }
                }
            }).detach();
            *self.property_changed_sub.borrow_mut() = Some(Subscription::new(subscription));
        }
        self.update_neutral_value(values);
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
    fn tick(&self, values: &dyn RunValues, clock_time: SignedDuration) {
        let Some(frame_tick) = self.time.advance(clock_time) else { return };
        // Paused before the first tick: the time starts all the same.
        if self.time.play_state() == PlayState::Pause {
            return;
        }

        // The animated object is gone without the animation having been
        // disposed: end it, which releases the clock.
        // SAFETY: nothing is done with the control.
        if unsafe { self.target_control.with_live(|_| ()) }.is_none() {
            self.do_complete(values, true);
            return;
        }

        if let Err(error) = self.internal_step(values, frame_tick) {
            values.publish_error(Rc::new(error));
        }
    }

    fn can_apply_final_fill(&self) -> bool {
        matches!(self.fill_mode.get(), FillMode::Forward | FillMode::Both)
    }

    fn do_complete(&self, values: &dyn RunValues, stop_as_is: bool) {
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
            self.move_to_edge(values, self.is_anim_time_going_backwards(), is_iteration_reversed);
        }

        if scoped_fill && self.can_apply_final_fill() {
            // Keep the original binding/frame after the clock completes. Creating a new
            // value frame here would incorrectly raise an older program above a newer one.
            values.publish_last_value();
            self.unsubscribed(values);
            if let Some(on_complete) = &self.on_complete_action {
                on_complete();
            }
            return;
        }
        if let Some(on_complete) = &self.on_complete_action {
            on_complete();
        }
        values.publish_completed();
    }

    fn do_initial_delay(&self, values: &dyn RunValues) {
        if self.is_in_first_initial_delay.get()
            && !matches!(self.fill_mode.get(), FillMode::Backward | FillMode::Both)
        {
            return;
        }

        values.publish_initial_value();
    }

    fn do_iteration_delay(&self, values: &dyn RunValues, is_iteration_reversed: bool) {
        self.move_to_edge(values, false, is_iteration_reversed);
        values.publish_last_value();
    }

    fn do_play_states(&self, values: &dyn RunValues) {
        if self.base_clock.play_state() == PlayState::Stop {
            self.do_complete(values, true);
        }

        if self.is_first_frame.get() {
            // In first frame of animation we determine the expected direction of time.
            let direction = self.animation.playback_direction();
            self.time_moves_backwards.set(matches!(
                direction,
                PlaybackDirection::Reverse | PlaybackDirection::AlternateReverse
            ));

            let base = values.animator();
            let count = base.count();
            assert!(count != 0, "Sequence contains no elements");
            let initial_key_frame = if self.time_moves_backwards.get() {
                base.get(count - 1)
            } else {
                base.get(0)
            };
            values.take_initial_value(&initial_key_frame);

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

    /// Moves the values to the end of an iteration that the time runs to.
    fn move_to_edge(
        &self,
        values: &dyn RunValues,
        is_anim_time_going_backwards: bool,
        is_iteration_reversed: bool,
    ) {
        let final_ease_value = if is_anim_time_going_backwards ^ is_iteration_reversed {
            0.0
        } else {
            1.0
        };
        self.move_to(values, final_ease_value);
    }

    /// Eases `normalized` and interpolates the key frames at the result.
    fn move_to(&self, values: &dyn RunValues, normalized: f64) {
        let ease_func = self.ease_func.borrow().clone();
        values.move_to(ease_func.ease(normalized));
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

    fn internal_step(&self, values: &dyn RunValues, time: SignedDuration) -> Result<(), AnimationError> {
        self.do_play_states(values);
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
                self.do_initial_delay(values);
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
            self.do_complete(values, false);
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
            self.do_complete(values, false);
            return Ok(());
        }

        if iter_time > iter_duration && iter_time <= iter_duration_total && iter_delay > 0 {
            // The last iteration's trailing delay should be skipped.
            if iters_until_end.is_some_and(|iters| iters <= 1) {
                self.do_complete(values, false);
                return Ok(());
            }

            self.do_iteration_delay(values, playback_reversed);
        } else if iter_time <= iter_duration {
            // Ease and interpolate.
            let mut normalized = iter_time as f64 / iter_duration as f64;
            if playback_reversed {
                normalized = 1.0 - normalized;
            }

            self.move_to(values, normalized);
            values.publish_last_value();
        }
        Ok(())
    }

    fn update_neutral_value(&self, values: &dyn RunValues) {
        if let Some(control) = self.target_control.upgrade() {
            values.update_neutral_value(&control);
        }
    }
}
