use ferroui_system::collections::SharedSort;
use crate::animation::animation_animator_registry::Registry;
use crate::animation::easings::Easing;
use crate::animation::i_page_transition::continuation_priority;
use crate::animation::key_frame::KeyFrameTimingMode;
use crate::animation::{
    Animatable, AnimationError, AnimationTask, AnimatorFactory, AnimatorKeyFrame, Cue, FillMode,
    IAnimationSetter, IAnimator, IClock, IterationCount, KeyFrames, KeySpline, PlaybackBehavior, PlaybackDirection,
    SignedDuration,
};
use crate::data::{BindingMode, BindingPriority};
use crate::reactive::{
    CompositeDisposable, Disposable, IDisposable, IObservable, Observable, SerialDisposable,
};
use crate::styling::SetterValue;
use crate::threading::{CancellationToken, Dispatcher};
use crate::{
    ferro_class, ferro_property, instantiate, BoxedValue, DirectProperty,
    DirectPropertyMetadata, FerroObject, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, Ref, Visual, WeakRef,
};
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The rejection of a setter without a property.
const NO_SETTER_PROPERTY: &str = "No Setter property assigned.";

/// The rejection of a preview of the transform animator on a CSS `TransformOperations` value.
const CSS_TRANSFORM_TARGET: &str = "The native component animator cannot target an existing CSS \
    TransformOperations value; use a native TransformGroup or a registered transform animator.";

fn validate_transform_tracks(
    tracks: impl IntoIterator<Item = (TypeId, &'static FerroProperty)>,
) -> Result<(), AnimationError> {
    use crate::animation::animators::{TransformAnimator, TransformListAnimator};
    let mut components = false;
    let mut render_transform = false;
    for (kind, property) in tracks {
        components |= kind == TypeId::of::<TransformAnimator>();
        render_transform |= kind == TypeId::of::<TransformListAnimator>()
            && property == Visual::render_transform_property().as_property();
    }
    if components && render_transform {
        return Err(AnimationError(
            "Choose a whole RenderTransform track or transform component tracks for this clip".into(),
        ));
    }
    Ok(())
}

/// Rejects an animation: the steps applied before are removed with it.
fn reject<T>(subscriptions: Vec<Rc<dyn IDisposable>>, error: AnimationError) -> Result<T, AnimationError> {
    for subscription in subscriptions {
        subscription.dispose();
    }
    Err(error)
}

/// The rejection of a property no animator is registered for.
fn no_animator_message(property: &'static FerroProperty) -> String {
    format!(
        "No animator registered for the property {property}. Add an animator to the \
         Animation.Animators collection that matches this property to animate it."
    )
}

struct PreviewTransform {
    target: WeakRef<Visual>,
    transform: Rc<dyn crate::media::ITransform>,
    value: SerialDisposable,
}
impl Drop for PreviewTransform {
    fn drop(&mut self) {
        self.value.dispose();
    }
}
crate::ferro_thread_local! {
    // Weak entries allow separately applied preview programs to share a generated
    // transform without extending the life of the target or any completed preview.
    static PREVIEW_TRANSFORMS: RefCell<Vec<Weak<PreviewTransform>>> = RefCell::new(Vec::new());
}

/// Tracks the progress of an animation.
#[repr(C)]
pub struct Animation {
    base: FerroObject,
    duration: Cell<SignedDuration>,
    iteration_count: Cell<IterationCount>,
    playback_direction: Cell<PlaybackDirection>,
    playback_behavior: Cell<PlaybackBehavior>,
    fill_mode: Cell<FillMode>,
    fill_at_animation_priority: Cell<bool>,
    easing: RefCell<Easing>,
    delay: Cell<SignedDuration>,
    delay_between_iterations: Cell<SignedDuration>,
    speed_ratio: Cell<f64>,
    children: KeyFrames,
    preview_values: RefCell<Option<Rc<CompositeDisposable>>>,
    interpreted: RefCell<Option<Rc<Interpreted>>>,
    /// How often a property of it changed, for the runs that have read them.
    changes: Cell<u64>,
}

/// The animators of an animation with its key frames, and what they were made of. As long as that is the same they are those of every start: an
/// animator of the framework keeps nothing of a run. An animator of an application is made for each, and so is a key frame whose value follows a source.
struct Interpreted {
    animators: Rc<[Rc<dyn IAnimator>]>,
    animates_visibility: bool,
    registry: Option<Rc<Registry>>,
    duration: SignedDuration,
    fill_mode: FillMode,
    frames: Vec<FrameSource>,
    setters: Vec<SetterSource>,
}

/// What a key frame was: its place, its curve and how many setters it had.
type FrameSource = (KeyFrameTimingMode, Cue, SignedDuration, Option<Ref<KeySpline>>, usize);

/// What a setter was.
type SetterSource = (Rc<dyn IAnimationSetter>, &'static FerroProperty, BoxedValue);

impl Interpreted {
    fn is_of(&self, animation: &Animation) -> bool {
        let frames = animation.children.snapshot();
        let mut setters = self.setters.iter();
        self.duration == animation.duration()
            && self.fill_mode == animation.fill_mode()
            && self.frames.len() == frames.len()
            && Registry::is_now(&self.registry)
            && self.frames.iter().zip(frames.iter()).all(|((mode, cue, key_time, key_spline, count), frame)| {
                let now = frame.setters().snapshot();
                *mode == frame.timing_mode()
                    && *cue == frame.cue()
                    && *key_time == frame.key_time()
                    && *key_spline == frame.key_spline()
                    && *count == now.len()
                    && now.iter().all(|setter| {
                        setters.next().is_some_and(|(before, property, value)| {
                            before == setter
                                && setter.property() == Some(*property)
                                && matches!(setter.value(), Some(SetterValue::Value(now)) if Rc::ptr_eq(&now, value))
                        })
                    })
            })
    }
}

ferro_class!(Animation: FerroObject);
crate::ferro_class_info!(Animation { new: Animation::new, interfaces: [Rc<dyn crate::animation::IAnimation>] });
crate::ferro_overrides! { impl FerroObjectImpl for Animation {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        this.changes.set(this.changes.get() + 1);
    }
} }

macro_rules! direct_cell_property {
    ($(#[$meta:meta])* $accessor:ident, $name:literal, $ty:ty, $getter:ident, $setter:ident, $field:ident, $unset:expr) => {
        ferro_property!(for Animation;
            $(#[$meta])*
            pub fn $accessor() -> DirectProperty<Animation, $ty> {
                FerroProperty::register_direct::<Animation, _>($name, |o| o.$getter(), Some(|o, v| o.$setter(v)), $unset)
            }
        );

        pub fn $getter(&self) -> $ty {
            self.$field.get()
        }

        pub fn $setter(&self, value: $ty) {
            self.set_and_raise_cell(Self::$accessor(), &self.$field, value);
        }
    };
}

crate::ferro_properties! {
    impl Animation, also [
        Animation::duration_property,
        Animation::iteration_count_property,
        Animation::playback_direction_property,
        Animation::playback_behavior_property,
        Animation::fill_mode_property,
        Animation::delay_property,
        Animation::delay_between_iterations_property,
        Animation::easing_property,
        Animation::speed_ratio_property,
    ] {}
}

impl Animation {
    direct_cell_property!(
        /// Defines the `Duration` property: the active time of one iteration.
        duration_property, "Duration", SignedDuration, duration, set_duration, duration, SignedDuration::ZERO
    );

    direct_cell_property!(
        /// Defines the `IterationCount` property: the repeat count.
        iteration_count_property, "IterationCount", IterationCount, iteration_count, set_iteration_count,
        iteration_count, IterationCount::new(1)
    );

    direct_cell_property!(
        /// Defines the `PlaybackDirection` property.
        playback_direction_property, "PlaybackDirection", PlaybackDirection, playback_direction,
        set_playback_direction, playback_direction, PlaybackDirection::Normal
    );

    direct_cell_property!(
        /// Defines the `PlaybackBehavior` property: whether the animation
        /// pauses when its target is not effectively visible.
        playback_behavior_property, "PlaybackBehavior", PlaybackBehavior, playback_behavior,
        set_playback_behavior, playback_behavior, PlaybackBehavior::Auto
    );

    direct_cell_property!(
        /// Defines the `FillMode` property: the value fill mode.
        fill_mode_property, "FillMode", FillMode, fill_mode, set_fill_mode, fill_mode, FillMode::None
    );

    direct_cell_property!(
        /// Defines the `Delay` property: the initial delay time.
        delay_property, "Delay", SignedDuration, delay, set_delay, delay, SignedDuration::ZERO
    );

    direct_cell_property!(
        /// Defines the `DelayBetweenIterations` property.
        delay_between_iterations_property, "DelayBetweenIterations", SignedDuration, delay_between_iterations,
        set_delay_between_iterations, delay_between_iterations, SignedDuration::ZERO
    );

    ferro_property!(for Animation;
        /// Defines the `Easing` property: the easing function to be used.
        pub fn easing_property() -> DirectProperty<Animation, Easing> {
            FerroProperty::register_direct::<Animation, _>(
                "Easing",
                |o| o.easing(),
                Some(|o, v| o.set_easing(v)),
                Easing::default(),
            )
        }
    );

    ferro_property!(for Animation;
        /// Defines the `SpeedRatio` property: the speed multiple.
        pub fn speed_ratio_property() -> DirectProperty<Animation, f64> {
            FerroProperty::register_direct_with::<Animation, _>(
                "SpeedRatio",
                |o| o.speed_ratio(),
                Some(|o, v| o.set_speed_ratio(v)),
                DirectPropertyMetadata::new(Some(1.0)).with_default_binding_mode(BindingMode::TwoWay),
            )
        }
    );

    /// Creates the class data; see [`FerroObject::construct`].
    pub fn construct() -> Self {
        Self {
            base: FerroObject::construct(),
            duration: Cell::new(SignedDuration::ZERO),
            iteration_count: Cell::new(IterationCount::new(1)),
            playback_direction: Cell::new(PlaybackDirection::Normal),
            playback_behavior: Cell::new(PlaybackBehavior::Auto),
            fill_mode: Cell::new(FillMode::None),
            fill_at_animation_priority: Cell::new(false),
            easing: RefCell::new(Easing::default()),
            delay: Cell::new(SignedDuration::ZERO),
            delay_between_iterations: Cell::new(SignedDuration::ZERO),
            speed_ratio: Cell::new(1.0),
            children: KeyFrames::new(),
            preview_values: RefCell::new(None),
            interpreted: RefCell::new(None),
            changes: Cell::new(0),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    /// Retain forward fill at animation priority. Cancelling playback or removing
    /// the animation's style restores the underlying value and its binding.
    pub fn set_fill_at_animation_priority(&self, retain: bool) {
        self.fill_at_animation_priority.set(retain);
    }

    pub(crate) fn keeps_fill_at_animation_priority(&self) -> bool {
        self.fill_at_animation_priority.get() || self.is_preview()
    }

    /// The easing function to be used for this animation.
    pub fn easing(&self) -> Easing {
        self.easing.borrow().clone()
    }

    /// How often a property of the animation changed: as long as that is the same they are what they were.
    #[inline]
    pub(crate) fn changes(&self) -> u64 {
        self.changes.get()
    }

    /// Makes `known` the easing function of the animation, where it is another one.
    pub(crate) fn update_easing(&self, known: &ferroui_system::cell::RefCell<Easing>) {
        let easing = self.easing.borrow();
        if !Rc::ptr_eq(easing.as_rc(), known.borrow().as_rc()) {
            let easing = easing.clone();
            let before = known.replace(easing);
            drop(before);
        }
    }

    pub fn set_easing(&self, value: impl Into<Easing>) {
        self.set_and_raise(Self::easing_property(), &self.easing, value.into());
    }

    /// The speed multiple for this animation.
    pub fn speed_ratio(&self) -> f64 {
        self.speed_ratio.get()
    }

    pub fn set_speed_ratio(&self, value: f64) {
        self.set_and_raise_cell(Self::speed_ratio_property(), &self.speed_ratio, value);
    }

    /// The children of the animation: its key frames.
    pub fn children(&self) -> KeyFrames {
        self.children.clone()
    }

    #[allow(clippy::type_complexity)]
    fn interpret_keyframes(
        &self,
        control: &Animatable,
        only_property: Option<&'static FerroProperty>,
    ) -> Result<(Rc<[Rc<dyn IAnimator>]>, Vec<Rc<dyn IDisposable>>, bool), AnimationError> {
        let mut is_shared = only_property.is_none() && !self.is_preview();
        let known = self.interpreted.borrow().clone();
        if let Some(known) = known.filter(|known| is_shared && known.is_of(self)) {
            return Ok((known.animators.clone(), Vec::new(), known.animates_visibility));
        }
        let registry = Registry::now();
        let (mut frames, mut setters): (Vec<FrameSource>, Vec<SetterSource>) = Default::default();
        let mut handler_list: Vec<((TypeId, &'static FerroProperty), AnimatorFactory)> = Vec::new();
        let mut animator_key_frames: Vec<Ref<AnimatorKeyFrame>> = Vec::new();
        let mut subscriptions: Vec<Rc<dyn IDisposable>> = Vec::new();
        let mut animates_visibility = false;

        for keyframe in self.children.snapshot().iter() {
            let of_frame = keyframe.setters().snapshot();
            frames.push((keyframe.timing_mode(), keyframe.cue(), keyframe.key_time(), keyframe.key_spline(), of_frame.len()));
            for setter in of_frame.iter() {
                let Some(property) = setter.property() else {
                    return reject(subscriptions, AnimationError(NO_SETTER_PROPERTY.to_string()));
                };
                if only_property.is_some_and(|only| only != property) {
                    continue;
                }

                if property == Visual::is_visible_property().as_property() {
                    animates_visibility = true;
                }

                let Some((type_, factory, is_custom)) = Registry::animator_of(&registry, setter, property) else {
                    return reject(subscriptions, AnimationError(no_animator_message(property)));
                };
                match setter.value() {
                    Some(SetterValue::Value(value)) if !is_custom => setters.push((setter.clone(), property, value)),
                    _ => is_shared = false,
                }

                if !handler_list
                    .iter()
                    .any(|((t, p), _)| *t == type_ && *p == property)
                {
                    handler_list.push(((type_, property), factory.clone()));
                }

                let mut cue = keyframe.cue();

                if keyframe.timing_mode() == KeyFrameTimingMode::TimeSpan {
                    let place = keyframe.key_time().total_seconds() / self.duration().total_seconds();
                    let Some(at) = Cue::try_new(place) else {
                        return reject(subscriptions, AnimationError(Cue::OUT_OF_RANGE.to_string()));
                    };
                    cue = at;
                }

                let new_kf =
                    AnimatorKeyFrame::new(Some(type_), Some(factory), cue, keyframe.key_spline());

                let subscription = new_kf.bind_setter(&**setter, control);
                self.retain_preview_subscription(&subscription);
                subscriptions.push(subscription);

                animator_key_frames.push(new_kf);
            }
        }

        animator_key_frames.sort_shared_by(|x, y| x.cue().cue_value().total_cmp(&y.cue().cue_value()));

        let mut new_animator_instances: Vec<Rc<dyn IAnimator>> = Vec::new();

        for ((_, property), factory) in &handler_list {
            let new_instance = factory();
            new_instance.set_property(Some(property));
            new_animator_instances.push(new_instance);
        }

        let fill_mode = self.fill_mode();
        for keyframe in animator_key_frames {
            let animator = new_animator_instances
                .iter()
                .find(|a| {
                    Some(a.animator_type()) == keyframe.animator_type()
                        && a.property() == keyframe.property()
                })
                .expect("Sequence contains no matching element");

            if animator.count() == 0 && matches!(fill_mode, FillMode::Backward | FillMode::Both) {
                keyframe.set_fill_before(true);
            }

            animator.add(keyframe);
        }

        if matches!(fill_mode, FillMode::Forward | FillMode::Both) {
            for new_animator_instance in &new_animator_instances {
                let count = new_animator_instance.count();
                if count > 0 {
                    new_animator_instance.get(count - 1).set_fill_after(true);
                }
            }
        }

        let animators: Rc<[Rc<dyn IAnimator>]> = new_animator_instances.into();
        let known = is_shared.then(|| {
            let (animators, duration) = (animators.clone(), self.duration());
            Rc::new(Interpreted { animators, animates_visibility, registry, duration, fill_mode, frames, setters })
        });
        let before = self.interpreted.replace(known);
        drop(before);
        Ok((animators, subscriptions, animates_visibility))
    }

    /// Applies the animation to `control`: it runs while `match_` is true,
    /// on `clock` (or on the control's clock, or on the global clock).
    /// `on_complete` runs when the animation ends by itself.
    /// `is_manually_started` tells an animation started by code from one
    /// started by a style. Disposing the result removes the animation.
    ///
    /// A program an animator rejects ([`IAnimator::apply`]) goes to
    /// [`Dispatcher::raise_unhandled_exception`] and applies nothing (#567);
    /// [`try_apply`](Self::try_apply) returns it.
    pub fn apply(
        &self,
        control: &Animatable,
        clock: Option<Rc<dyn IClock>>,
        match_: Rc<dyn IObservable<bool>>,
        on_complete: Option<Rc<dyn Fn()>>,
        is_manually_started: bool,
    ) -> Rc<dyn IDisposable> {
        match self.try_apply(control, clock, match_, on_complete, is_manually_started) {
            Ok(applied) => applied,
            Err(error) => {
                Dispatcher::current_dispatcher().raise_unhandled_exception(error);
                Disposable::empty()
            }
        }
    }

    /// [`apply`](Self::apply) that returns the rejection of an animator (the
    /// type of its property, its target, the timing of an instance) before
    /// anything is left applied (#567).
    pub fn try_apply(
        &self,
        control: &Animatable,
        clock: Option<Rc<dyn IClock>>,
        match_: Rc<dyn IObservable<bool>>,
        on_complete: Option<Rc<dyn Fn()>>,
        is_manually_started: bool,
    ) -> Result<Rc<dyn IDisposable>, AnimationError> {
        let (animators, mut subscriptions, animates_visibility) = self.interpret_keyframes(control, None)?;
        if let Err(error) = validate_transform_tracks(animators.iter().filter_map(|animator| {
            Some((animator.animator_type(), animator.property()?))
        })) {
            return reject(subscriptions, error);
        }

        let should_pause_on_invisible = match self.playback_behavior.get() {
            PlaybackBehavior::Auto => !(animates_visibility || is_manually_started),
            PlaybackBehavior::Always => false,
            PlaybackBehavior::OnlyIfVisible => true,
        };

        if animators.len() == 1 {
            let subscription = match animators[0].clone().apply(
                self,
                control,
                clock,
                match_,
                on_complete,
                should_pause_on_invisible,
            ) {
                Ok(subscription) => subscription,
                Err(error) => return reject(subscriptions, error),
            };

            if let Some(subscription) = subscription {
                self.retain_preview_subscription(&subscription);
                subscriptions.push(subscription);
            }
        } else {
            // The completion action runs once every animator has completed,
            // in a job of the dispatcher at the priority that is current now.
            let remaining = Rc::new(Cell::new(animators.len()));
            let schedule_on_complete = on_complete.map(|on_complete| {
                let (dispatcher, priority) = (Dispatcher::current_dispatcher(), continuation_priority());
                Rc::new(move || {
                    let on_complete = on_complete.clone();
                    dispatcher.post_local(move || on_complete(), priority);
                })
            });

            for animator in animators.iter() {
                let animator_on_complete: Option<Rc<dyn Fn()>> =
                    schedule_on_complete.as_ref().map(|schedule| {
                        let schedule = schedule.clone();
                        let remaining = remaining.clone();
                        let completed = Cell::new(false);
                        let action: Rc<dyn Fn()> = Rc::new(move || {
                            if completed.replace(true) {
                                return;
                            }
                            remaining.set(remaining.get() - 1);
                            if remaining.get() == 0 {
                                schedule();
                            }
                        });
                        action
                    });

                let subscription = match animator.clone().apply(
                    self,
                    control,
                    clock.clone(),
                    match_.clone(),
                    animator_on_complete,
                    should_pause_on_invisible,
                ) {
                    Ok(subscription) => subscription,
                    Err(error) => return reject(subscriptions, error),
                };

                if let Some(subscription) = subscription {
                    self.retain_preview_subscription(&subscription);
                    subscriptions.push(subscription);
                }
            }

            if animators.is_empty() {
                if let Some(schedule) = &schedule_on_complete {
                    schedule();
                }
            }
        }

        if subscriptions.len() == 1 {
            return Ok(subscriptions.remove(0));
        }
        Ok(Rc::new(CompositeDisposable::from_disposables(subscriptions)))
    }

    fn preview_snapshot(&self) -> (Ref<Animation>, Rc<CompositeDisposable>) {
        let preview = Animation::new();
        preview.set_duration(self.duration());
        preview.set_iteration_count(self.iteration_count());
        preview.set_playback_direction(self.playback_direction());
        preview.set_playback_behavior(self.playback_behavior());
        preview.set_fill_mode(self.fill_mode());
        preview.set_easing(self.easing());
        preview.set_delay(self.delay());
        preview.set_delay_between_iterations(self.delay_between_iterations());
        preview.set_speed_ratio(self.speed_ratio());
        preview
            .children()
            .add_range(self.children().snapshot().iter().cloned());
        let values = Rc::new(CompositeDisposable::new());
        *preview.preview_values.borrow_mut() = Some(values.clone());
        (preview, values)
    }

    /// Evaluate one property's native animator at normalized positions in the
    /// authored iteration. Temporary setter bindings read from the target and
    /// the samples are returned without applying them to the target property.
    pub fn sample_track_for_preview(
        &self,
        control: &Animatable,
        property: &'static FerroProperty,
        positions: &[f64],
    ) -> Result<Vec<BoxedValue>, AnimationError> {
        if !positions.iter().all(|position| (0.0..=1.0).contains(position)) {
            return Err(AnimationError("Sample positions must be within the authored iteration".into()));
        }
        let (preview, bindings) = self.preview_snapshot();
        let samples = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let (animators, _, _) = preview.interpret_keyframes(control, Some(property)).ok()?;
            let [animator] = &*animators else { return None; };
            let easing = self.easing();
            let positions = positions.iter().map(|&position| easing.ease(position)).collect::<Vec<_>>();
            animator.sample_for_preview(control, &positions)
        }));
        bindings.dispose();
        samples.map_err(|_| AnimationError("The native animator could not sample this track".into()))?
            .ok_or_else(|| AnimationError("The selected property has no native track sampler".into()))
    }

    /// Applies an isolated snapshot using the framework animators, retaining final fill
    /// and automatically created transforms at animation priority. Disposing the result
    /// restores the control's underlying values and bindings, including after completion.
    /// This is intended for interactive authoring and inspection; ordinary `apply` retains
    /// its application semantics, including committing forward fill to a local value.
    pub fn apply_for_preview(
        &self,
        control: &Animatable,
        clock: Option<Rc<dyn IClock>>,
        on_complete: Option<Rc<dyn Fn()>>,
    ) -> Rc<dyn IDisposable> {
        match self.apply_for_preview_core(control, clock, on_complete) {
            Ok(applied) => applied,
            Err(error) => panic!("{error}"),
        }
    }

    fn apply_for_preview_core(
        &self,
        control: &Animatable,
        clock: Option<Rc<dyn IClock>>,
        on_complete: Option<Rc<dyn Fn()>>,
    ) -> Result<Rc<dyn IDisposable>, AnimationError> {
        let (preview, values) = self.preview_snapshot();
        // Boundary (#567): a catch that cleans up and raises the same panic again, not an error
        // flow. The setup runs animators and application observers; disposing of the steps
        // after the catch, not in a drop guard, keeps a panic of a disposable from aborting
        // the process while the first one unwinds.
        let applied = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // The application transform animator currently returns an empty subscription
            // for CSS operation lists. A designer must surface that capability boundary
            // instead of presenting an apparently successful but motionless preview.
            if let Some(visual) = control.downcast_ref::<Visual>() {
                if visual.render_transform().is_some_and(|value| {
                    value
                        .as_any()
                        .is::<crate::media::transformation::TransformOperations>()
                }) {
                    for keyframe in preview.children().snapshot().iter() {
                        for setter in keyframe.setters().snapshot().iter() {
                            let handler = Animation::get_animator(setter).or_else(|| {
                                setter.property().and_then(Animation::get_animator_type)
                            });
                            if handler.is_some_and(|(kind, _)| kind == TypeId::of::<crate::animation::animators::TransformAnimator>()) {
                                panic!("{CSS_TRANSFORM_TARGET}");
                            }
                        }
                    }
                }
            }
            preview.try_apply(
                control,
                clock,
                Observable::single_value(true),
                on_complete,
                true,
            )
        }));
        let applied = match applied {
            Ok(Ok(applied)) => applied,
            Ok(Err(error)) => {
                // An animator rejected the program: what was set up before it goes.
                values.dispose();
                return Err(error);
            }
            Err(error) => {
                // A redirected transform can be created before a later animator validates
                // its timing or target. Remove every completed setup step on failure.
                values.dispose();
                std::panic::resume_unwind(error);
            }
        };
        Ok(Disposable::create(move || {
            // Mark the scope disposed before unsubscribing: ordinary forward-fill teardown
            // must not author a final value while a preview is being removed.
            values.dispose();
            applied.dispose();
            drop(preview);
        }))
    }

    /// [`apply_for_preview`](Self::apply_for_preview), with the programs the framework rejects
    /// as `Err` instead of a panic (#567): a setter without a property, a property no animator
    /// is registered for, a CSS `TransformOperations` target of the transform animator, a
    /// transform animation of a target that is not a `Visual`, and a negative speed ratio,
    /// delay, duration or delay between iterations (or an iteration count above `i64::MAX`).
    /// The error has the message `apply_for_preview` panics with; nothing is applied then.
    ///
    /// What an animator checks itself as it is applied ([`IAnimator::apply`]: an animator
    /// given explicitly for a property of another value type, the checks of an application's
    /// animator) is `Err` too, and what was set up before it is removed.
    pub fn try_apply_for_preview(
        &self,
        control: &Animatable,
        clock: Option<Rc<dyn IClock>>,
        on_complete: Option<Rc<dyn Fn()>>,
    ) -> Result<Rc<dyn IDisposable>, AnimationError> {
        self.validate_for_preview(control)?;
        self.apply_for_preview_core(control, clock, on_complete)
    }

    /// The first rejection of [`try_apply_for_preview`](Self::try_apply_for_preview), in the
    /// order `apply_for_preview` meets them: the CSS target, the key frames
    /// (`interpret_keyframes`), then each animator as it is applied (the target of the
    /// transform animator, the timing of the instance it creates).
    fn validate_for_preview(&self, control: &Animatable) -> Result<(), AnimationError> {
        let transform_animator = TypeId::of::<crate::animation::animators::TransformAnimator>();
        let visual = control.downcast_ref::<Visual>();
        let css_target = visual.is_some_and(|visual| {
            visual
                .render_transform()
                .is_some_and(|value| value.as_any().is::<crate::media::transformation::TransformOperations>())
        });
        let keyframes = self.children.snapshot();
        if css_target {
            for keyframe in keyframes.iter() {
                for setter in keyframe.setters().snapshot().iter() {
                    let handler = Animation::get_animator(setter)
                        .or_else(|| setter.property().and_then(Animation::get_animator_type));
                    if handler.is_some_and(|(kind, _)| kind == transform_animator) {
                        return Err(AnimationError(CSS_TRANSFORM_TARGET.to_string()));
                    }
                }
            }
        }
        let mut animators: Vec<(TypeId, &'static FerroProperty)> = Vec::new();
        for keyframe in keyframes.iter() {
            for setter in keyframe.setters().snapshot().iter() {
                let Some(property) = setter.property() else {
                    return Err(AnimationError(NO_SETTER_PROPERTY.to_string()));
                };
                let Some((kind, _)) = Animation::get_animator(setter).or_else(|| Animation::get_animator_type(property))
                else {
                    return Err(AnimationError(no_animator_message(property)));
                };
                if !animators.contains(&(kind, property)) {
                    animators.push((kind, property));
                }
            }
        }
        validate_transform_tracks(animators.iter().copied())?;
        for (kind, _) in animators {
            if kind == transform_animator && visual.is_none() {
                return Err(AnimationError(crate::animation::animators::not_a_visual_message(control)));
            }
            crate::animation::animation_instance::validate_timing(self)?;
        }
        Ok(())
    }

    pub(crate) fn retain_preview_subscription(&self, subscription: &Rc<dyn IDisposable>) {
        if let Some(values) = self.preview_values.borrow().clone() {
            values.add(subscription.clone());
        }
    }

    pub(crate) fn is_preview(&self) -> bool {
        self.preview_values.borrow().is_some()
    }

    pub(crate) fn create_preview_transform(
        &self,
        target: &Visual,
        transform: Rc<dyn crate::media::ITransform>,
    ) -> bool {
        let values = self.preview_values.borrow().clone();
        if let Some(values) = values {
            if !values.is_disposed() {
                let lease = Rc::new(PreviewTransform {
                    target: target.to_ref().downgrade(),
                    transform: transform.clone(),
                    value: SerialDisposable::new(),
                });
                PREVIEW_TRANSFORMS.with(|entries| {
                    let mut entries = entries.borrow_mut();
                    entries.retain(|entry| entry.strong_count() > 0);
                    entries.push(Rc::downgrade(&lease));
                });
                // Publishing the lease precedes the property notification: a callback
                // may synchronously start another preview that reuses this transform.
                let retained = lease.clone();
                values.add(Disposable::create(move || drop(retained)));
                lease.value.set(target.set_value_with_priority(
                    Visual::render_transform_property(),
                    Some(transform),
                    BindingPriority::Animation,
                ));
            }
            true
        } else {
            false
        }
    }

    pub(crate) fn retain_preview_transform(
        &self,
        target: &Visual,
        transform: &Rc<dyn crate::media::ITransform>,
    ) {
        let Some(values) = self.preview_values.borrow().clone() else {
            return;
        };
        let lease = PREVIEW_TRANSFORMS.with(|entries| {
            let mut entries = entries.borrow_mut();
            entries.retain(|entry| entry.strong_count() > 0);
            entries.iter().filter_map(Weak::upgrade).find(|entry| {
                Rc::ptr_eq(&entry.transform, transform)
                    && entry
                        .target
                        .upgrade()
                        .is_some_and(|owner| std::ptr::eq(&*owner, target))
            })
        });
        if let Some(lease) = lease {
            values.add(Disposable::create(move || drop(lease)));
        }
    }

    /// Starts the animation on `control` and returns a task that completes
    /// when it has ended or `cancellation_token` was cancelled.
    pub fn run_async(
        &self,
        control: &Animatable,
        cancellation_token: CancellationToken,
    ) -> AnimationTask {
        self.run_async_with_clock(control, None, cancellation_token)
    }

    /// [`run_async`](Self::run_async) on an explicit clock.
    pub fn run_async_with_clock(
        &self,
        control: &Animatable,
        clock: Option<Rc<dyn IClock>>,
        cancellation_token: CancellationToken,
    ) -> AnimationTask {
        if cancellation_token.is_cancelled() {
            return AnimationTask::completed();
        }

        let run = AnimationTask::pending();

        if self.iteration_count() == IterationCount::INFINITE {
            run.try_set(Err(AnimationError(
                "Looping animations must not use the Run method.".to_string(),
            )));
            return run;
        }

        let subscriptions: Rc<RefCell<Option<Rc<dyn IDisposable>>>> = Rc::new(RefCell::new(None));
        let cancellation = Rc::new(RefCell::new(None));

        let finish: Rc<dyn Fn()> = {
            let run = run.clone();
            let subscriptions = subscriptions.clone();
            let cancellation = cancellation.clone();
            Rc::new(move || {
                run.try_set_result();
                let subscriptions = subscriptions.borrow_mut().take();
                if let Some(subscriptions) = subscriptions {
                    subscriptions.dispose();
                }
                let cancellation: Option<crate::threading::CancellationGuard> =
                    cancellation.borrow_mut().take();
                if let Some(cancellation) = cancellation {
                    cancellation.dispose();
                }
            })
        };

        let applied = self.apply(
            control,
            clock,
            Observable::return_(true),
            Some(finish.clone()),
            true,
        );
        // The animation may have completed while it was being applied, in
        // which case there is nothing left to dispose on cancellation.
        *subscriptions.borrow_mut() = Some(applied);

        // Runs on this thread: at once when the token is canceled here (or was already), in a
        // dispatcher job when it is canceled on another thread (the dispatcher is the schedule of
        // its thread).
        let registration = cancellation_token.register_local(move || finish());
        if !run.is_completed() || !cancellation_token.is_cancelled() {
            *cancellation.borrow_mut() = Some(registration);
        }

        run
    }
}
