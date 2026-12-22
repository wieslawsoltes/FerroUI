use crate::animation::{
    Animatable, Animation, AnimationError, AnimationInstance, AnimatorKeyFrame, Clock,
    DisposeAnimationInstanceSubject, IAnimator, IClock,
};
use crate::data::BindingPriority;
use crate::reactive::{
    CompositeDisposable, Disposable, IDisposable, IObservable, IObserver, LightweightSubject,
    ObservableError,
};
use crate::{AnyValue, BoxedValue, FerroProperty, FerroPropertyRegistry, Ref, StyledProperty, StyledValue, Visual};
use std::any::TypeId;
use ferroui_system::cell::RefCell;
use std::cell::Cell;
use std::rc::Rc;

/// The rejection of an animator without a target property.
pub(crate) const NO_PROPERTY: &str = "Animator has no property specified.";

/// The state every animator has: its key frames and its target property.
#[derive(Default)]
pub struct AnimatorBase {
    key_frames: RefCell<Vec<Ref<AnimatorKeyFrame>>>,
    property: Cell<Option<&'static FerroProperty>>,
}

impl AnimatorBase {
    pub fn new() -> Self {
        Self::default()
    }

    /// The target property.
    #[inline]
    pub fn property(&self) -> Option<&'static FerroProperty> {
        self.property.get()
    }

    pub fn set_property(&self, value: Option<&'static FerroProperty>) {
        self.property.set(value)
    }

    /// The number of key frames.
    #[inline]
    pub fn count(&self) -> usize {
        self.key_frames.borrow().len()
    }

    /// The key frame at `index`. Panics when out of range.
    pub fn get(&self, index: usize) -> Ref<AnimatorKeyFrame> {
        self.key_frames.borrow()[index].clone()
    }

    /// A copy of the key frames.
    pub fn to_vec(&self) -> Vec<Ref<AnimatorKeyFrame>> {
        self.key_frames.borrow().clone()
    }

    pub(crate) fn push(&self, item: Ref<AnimatorKeyFrame>) {
        self.key_frames.borrow_mut().push(item)
    }

    /// The target property as a styled property of value type `T`. Panics
    /// when the animator has no property or the property has another type,
    /// which [`Animator::apply`] checks first with
    /// [`try_styled_property`](Self::try_styled_property).
    pub fn styled_property<T: StyledValue>(&self) -> &'static StyledProperty<T> {
        match self.property.get().and_then(FerroProperty::as_styled::<T>) {
            Some(property) => property,
            None => self.refuse_property(crate::type_names::type_name::<T>()),
        }
    }

    #[cold]
    #[inline(never)]
    fn refuse_property(&self, type_name: &str) -> ! {
        panic!("{}", self.no_styled_property(type_name))
    }

    /// The target property as a styled property of value type `T`; an error
    /// when the animator has no property or the property has another type
    /// (#567).
    pub fn try_styled_property<T: StyledValue>(&self) -> Result<&'static StyledProperty<T>, AnimationError> {
        self.property.get().and_then(FerroProperty::as_styled::<T>).ok_or_else(|| self.no_styled_property(crate::type_names::type_name::<T>()))
    }

    /// The rejection of [`try_styled_property`](Self::try_styled_property).
    #[cold]
    #[inline(never)]
    fn no_styled_property(&self, type_name: &str) -> AnimationError {
        AnimationError(match self.property.get() {
            None => NO_PROPERTY.to_owned(),
            Some(property) => format!(
                "Unable to animate property '{}' of type {} as {}.",
                property,
                property.property_type_name(),
                type_name
            ),
        })
    }
}

/// Base class for animators: interpolates the key frames of one property of
/// an animation.
///
/// An animator implements [`interpolate`](Self::interpolate) for its value
/// type; everything else has an implementation that subclasses override
/// only for special targets (brushes, transforms).
pub trait Animator: Sized + 'static {
    /// The type of the values the animator produces, which is the value
    /// type of the properties it animates.
    type Value: crate::StyledValue + Default;

    /// The key frames and the target property.
    fn base(&self) -> &AnimatorBase;

    /// Interpolates between two values using the specified progress.
    fn interpolate(
        &self,
        progress: f64,
        old_value: &Self::Value,
        new_value: &Self::Value,
    ) -> Self::Value;

    /// Resolve a specialized animator for the prepared keyframes. Animators
    /// that dispatch by their key values use the same delegate for playback and sampling.
    fn specialized_animator(&self) -> Option<Rc<dyn IAnimator>> {
        None
    }

    /// Resolve the object whose underlying value supplies the sampled track.
    fn preview_target(&self, control: &Animatable) -> Option<Ref<Animatable>> {
        Some(control.to_ref())
    }

    fn neutral_value(&self, control: &Animatable) -> Self::Value {
        let property = self.base().styled_property::<Self::Value>();
        control.get_base_value(property).unwrap_or_else(|| control.get_value(property))
    }

    /// Reads a key frame value; `None` when it is not a value this animator
    /// can animate, in which case the neutral value is used in its place.
    #[inline]
    fn typed_value(&self, untyped: &dyn AnyValue) -> Option<Self::Value> {
        untyped.downcast_ref::<Self::Value>().cloned()
    }

    /// The value of a key frame; `None` when it has none that the animator can animate, in which case
    /// the neutral value takes its place.
    #[doc(hidden)]
    #[inline]
    fn key_value(&self, frame: &AnimatorKeyFrame) -> Option<Self::Value> {
        frame.with_value(|value| value.and_then(|value| self.typed_value(value)))
    }

    /// Checks that the animator can animate its target property.
    #[doc(hidden)]
    #[inline]
    fn check_property(&self) -> Result<(), AnimationError> {
        self.base().try_styled_property::<Self::Value>().map(|_| ())
    }

    /// Writes the last value of a run to the target property, for good.
    #[doc(hidden)]
    fn keep_value(&self, control: &Animatable, value: Self::Value) {
        control.set_value(self.base().styled_property::<Self::Value>(), value);
    }

    /// A value as one of any type.
    #[doc(hidden)]
    fn boxed(value: Self::Value) -> BoxedValue {
        Rc::new(value)
    }

    /// Validates a key frame that is being added. Panics to reject it.
    fn validate(&self, _item: &Ref<AnimatorKeyFrame>) {}

    /// Binds the values a running animation produces to the target property
    /// of the control, at animation priority.
    fn bind_animation(
        &self,
        control: &Animatable,
        instance: Rc<dyn IObservable<Self::Value>>,
    ) -> Rc<dyn IDisposable> {
        control.bind(
            self.base().styled_property::<Self::Value>(),
            instance,
            BindingPriority::Animation,
        )
    }

    /// Applies the animation to `control`: it runs while `match_` is true.
    ///
    /// Checks first what the instance of a run would refuse: the type of the
    /// target property ([`check_property`](Self::check_property)) and the timing
    /// of `animation`; an animator that overrides this checks its own target.
    fn apply(
        this: &Rc<Self>,
        animation: &Animation,
        control: &Animatable,
        clock: Option<Rc<dyn IClock>>,
        match_: Rc<dyn IObservable<bool>>,
        on_complete: Option<Rc<dyn Fn()>>,
        should_pause_on_invisible: bool,
    ) -> Result<Option<Rc<dyn IDisposable>>, AnimationError> {
        this.check_property()?;
        crate::animation::animation_instance::validate_timing(animation)?;
        let visual_target = control.downcast_ref::<Visual>().map(Visual::to_ref);
        Ok(Some(apply_with_visual(
            this,
            animation,
            control,
            clock,
            match_,
            on_complete,
            should_pause_on_invisible,
            visual_target,
        )))
    }
}

/// Applies an animation to `control`, tying its lifetime and visibility
/// handling to `visual_target`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_with_visual<A: Animator>(
    animator: &Rc<A>,
    animation: &Animation,
    control: &Animatable,
    clock: Option<Rc<dyn IClock>>,
    match_: Rc<dyn IObservable<bool>>,
    on_complete: Option<Rc<dyn Fn()>>,
    should_pause_on_invisible: bool,
    visual_target: Option<Ref<Visual>>,
) -> Rc<dyn IDisposable> {
    apply_run(
        animator.clone(),
        animation,
        control,
        clock,
        match_,
        on_complete,
        should_pause_on_invisible,
        visual_target,
    )
}

#[allow(clippy::too_many_arguments)]
fn apply_run(
    animator: Rc<dyn StartRun>,
    animation: &Animation,
    control: &Animatable,
    clock: Option<Rc<dyn IClock>>,
    match_: Rc<dyn IObservable<bool>>,
    on_complete: Option<Rc<dyn Fn()>>,
    should_pause_on_invisible: bool,
    visual_target: Option<Ref<Visual>>,
) -> Rc<dyn IDisposable> {
    let subject = Rc::new(DisposeAnimationInstanceSubject::new(
        animator,
        animation.to_ref(),
        control.to_ref(),
        clock,
        on_complete,
        should_pause_on_invisible,
        visual_target,
    ));
    let subscription = match_.subscribe(subject.clone());
    let subject: Rc<dyn IDisposable> = subject;
    Rc::new(CompositeDisposable::from_disposables([
        subscription,
        subject,
    ]))
}

/// Starts runs of an animator: what the code that is the same for every value type calls.
pub(crate) trait StartRun {
    /// Creates the instance that produces the values and binds it to the control.
    fn start(
        self: Rc<Self>,
        animation: &Ref<Animation>,
        control: &Ref<Animatable>,
        base_clock: Rc<dyn IClock>,
        on_complete: Option<Rc<dyn Fn()>>,
        should_pause_on_invisible: bool,
        visual_target: Option<&Ref<Visual>>,
    ) -> Rc<dyn IDisposable>;
}

impl<A: Animator> StartRun for A {
    fn start(
        self: Rc<Self>,
        animation: &Ref<Animation>,
        control: &Ref<Animatable>,
        base_clock: Rc<dyn IClock>,
        on_complete: Option<Rc<dyn Fn()>>,
        should_pause_on_invisible: bool,
        visual_target: Option<&Ref<Visual>>,
    ) -> Rc<dyn IDisposable> {
        let instance = AnimationInstance::new(
            animation.clone(),
            control,
            self.clone(),
            base_clock,
            on_complete,
            should_pause_on_invisible,
            visual_target,
        );
        if !animation.keeps_fill_at_animation_priority() {
            return self.bind_animation(control, instance);
        }
        // Value-store frames stop hidden bindings. Keep the scoped animation clock running
        // and replay its latest value when the binding becomes visible again.
        let values = Rc::new(ScopedAnimationValue {
            value: RefCell::new(None),
            subject: LightweightSubject::new(),
            complete: Cell::new(false),
            error: RefCell::new(None),
        });
        let producer = instance.subscribe(values.clone());
        animation.retain_preview_subscription(&producer);
        let binding = self.bind_animation(control, values);
        Rc::new(CompositeDisposable::from_disposables([producer, binding]))
    }
}

/// Runs the animation once, unless its clock runs none.
pub(crate) fn run(
    animator: &Rc<dyn StartRun>,
    animation: &Ref<Animation>,
    control: &Ref<Animatable>,
    clock: Option<Rc<dyn IClock>>,
    on_complete: Option<Rc<dyn Fn()>>,
    should_pause_on_invisible: bool,
    visual_target: Option<&Ref<Visual>>,
) -> Rc<dyn IDisposable> {
    let base_clock = clock
        .or_else(|| control.clock())
        .unwrap_or_else(Clock::global_clock);
    if !base_clock.runs_animations() {
        return Disposable::empty();
    }
    animator.clone().start(
        animation,
        control,
        base_clock,
        on_complete,
        should_pause_on_invisible,
        visual_target,
    )
}

struct ScopedAnimationValue<T> {
    value: RefCell<Option<T>>,
    subject: LightweightSubject<T>,
    complete: Cell<bool>,
    error: RefCell<Option<ObservableError>>,
}
impl<T: Clone + 'static> IObservable<T> for ScopedAnimationValue<T> {
    fn subscribe(&self, observer: Rc<dyn IObserver<T>>) -> Rc<dyn IDisposable> {
        if self.complete.get() {
            let error = self.error.borrow().clone();
            if let Some(error) = error {
                observer.on_error(error);
            } else {
                observer.on_completed();
            }
            return Disposable::empty();
        }
        let subscription = self.subject.subscribe(observer.clone());
        let value = self.value.borrow().clone();
        if let Some(value) = value {
            observer.on_next(value);
        }
        subscription
    }
}
impl<T: Clone> IObserver<T> for ScopedAnimationValue<T> {
    fn on_next(&self, value: T) {
        if !self.complete.get() {
            self.value.replace(Some(value.clone()));
            self.subject.on_next(value);
        }
    }
    fn on_error(&self, error: ObservableError) {
        self.complete.set(true);
        self.error.replace(Some(error.clone()));
        self.subject.on_error(error);
    }
    fn on_completed(&self) {
        self.complete.set(true);
        self.subject.on_completed();
    }
}

/// Computes the value of the animation at `animation_time`, the eased
/// position within an iteration. `neutral_value` stands in for the parts of
/// the iteration that no key frame covers.
pub(crate) fn interpolation_handler<A: Animator>(
    animator: &A,
    animation_time: f64,
    neutral_value: &A::Value,
) -> A::Value {
    let (from, to, progress) = {
        let key_frames = animator.base().key_frames.borrow();
        let Some(segment) = Segment::at(&key_frames, animation_time) else {
            return neutral_value.clone();
        };
        let value_of = |frame: Option<usize>| {
            frame
                .and_then(|frame| animator.key_value(&key_frames[frame]))
                .unwrap_or_else(|| neutral_value.clone())
        };
        (value_of(segment.from), value_of(segment.to), segment.progress)
    };
    animator.interpolate(progress, &from, &to)
}

/// The part of an iteration between two key frames that a time falls into. It names the key
/// frames whose values are its ends; `None` is the neutral value.
struct Segment {
    from: Option<usize>,
    to: Option<usize>,
    /// How far the time is between the ends, with the key spline of the key frame that ends the
    /// part.
    progress: f64,
}

impl Segment {
    /// `None` when there are no key frames.
    fn at(key_frames: &[Ref<AnimatorKeyFrame>], time: f64) -> Option<Self> {
        let time_of = |frame: usize| key_frames[frame].cue().cue_value();
        let first_time = key_frames.first()?.cue().cue_value();
        let last = key_frames.len() - 1;

        let (from, from_time, to, to_time, ends) = if time <= first_time && first_time > 0.0 {
            // Before or right at the first frame which isn't at time 0.0: interpolate between 0.0
            // and the first frame.
            (key_frames[0].fill_before().then_some(0), 0.0, Some(0), first_time, 0)
        } else if let Some(next) = (1..=last).find(|&frame| time <= time_of(frame)) {
            // Between two frames: interpolate between the previous frame and the next frame.
            (Some(next - 1), time_of(next - 1), Some(next), time_of(next), next)
        } else if time_of(last) >= 1.0 {
            // Past the last frame which is at time 1.0: interpolate between the last two frames,
            // or between 0.0 and the only one.
            match last.checked_sub(1) {
                Some(previous) => (Some(previous), time_of(previous), Some(last), time_of(last), last),
                None => (key_frames[0].fill_before().then_some(0), 0.0, Some(0), first_time, 0),
            }
        } else {
            // Past the last frame which isn't at time 1.0: interpolate between the last frame and
            // 1.0.
            (Some(last), time_of(last), key_frames[last].fill_after().then_some(last), 1.0, last)
        };

        let progress = (time - from_time) / (to_time - from_time);
        let progress = match key_frames[ends].key_spline() {
            Some(key_spline) => key_spline.get_spline_progress(progress),
            None => progress,
        };
        Some(Self { from, to, progress })
    }
}

impl<A: Animator> IAnimator for A {
    fn property(&self) -> Option<&'static FerroProperty> {
        self.base().property()
    }

    fn set_property(&self, value: Option<&'static FerroProperty>) {
        self.base().set_property(value)
    }

    fn count(&self) -> usize {
        self.base().count()
    }

    fn get(&self, index: usize) -> Ref<AnimatorKeyFrame> {
        self.base().get(index)
    }

    fn add(&self, item: Ref<AnimatorKeyFrame>) {
        self.validate(&item);
        self.base().push(item)
    }

    fn animator_type(&self) -> TypeId {
        TypeId::of::<A>()
    }

    fn sample_for_preview(&self, control: &Animatable, positions: &[f64]) -> Option<Vec<BoxedValue>> {
        let property = self.property()?;
        let target = self.preview_target(control)?;
        if self.check_property().is_err()
            || (!property.is_attached() && !property.owner_type().is_assignable_from(target.get_type())
                && !FerroPropertyRegistry::instance().is_registered_for(&target, property))
        {
            return None;
        }
        if let Some(animator) = self.specialized_animator() {
            return animator.sample_for_preview(&target, positions);
        }
        let base = self.neutral_value(&target);
        Some(positions.iter().map(|&position| {
            A::boxed(interpolation_handler(self, position, &base))
        }).collect())
    }

    fn apply(
        self: Rc<Self>,
        animation: &Animation,
        control: &Animatable,
        clock: Option<Rc<dyn IClock>>,
        match_: Rc<dyn IObservable<bool>>,
        on_complete: Option<Rc<dyn Fn()>>,
        should_pause_on_invisible: bool,
    ) -> Result<Option<Rc<dyn IDisposable>>, AnimationError> {
        <A as Animator>::apply(
            &self,
            animation,
            control,
            clock,
            match_,
            on_complete,
            should_pause_on_invisible,
        )
    }
}
