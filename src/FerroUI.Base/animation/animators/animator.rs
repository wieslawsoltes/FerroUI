use crate::animation::{
    Animatable, Animation, AnimationError, AnimationInstance, AnimatorFactory, AnimatorKeyFrame, Clock,
    DisposeAnimationInstanceSubject, IAnimator, IClock,
};
use crate::data::BindingPriority;
use crate::property_store::AnimValue;
use crate::reactive::{
    CompositeDisposable, Disposable, IDisposable, IObservable, IObserver, LightweightSubject,
    ObservableError,
};
use crate::type_names::type_name;
use crate::{AnyValue, BoxedValue, FerroProperty, FerroPropertyRegistry, PropertyValue, Ref, StyledProperty, StyledValue, Visual};
use ferroui_system::cell::RefCell;
use std::any::TypeId;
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
            None => self.refuse_property(type_name::<T>()),
        }
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn refuse_property(&self, type_name: &str) -> ! {
        panic!("{}", self.no_styled_property(type_name))
    }

    /// The target property as a styled property of value type `T`; an error
    /// when the animator has no property or the property has another type
    /// (#567).
    pub fn try_styled_property<T: StyledValue>(&self) -> Result<&'static StyledProperty<T>, AnimationError> {
        self.property.get().and_then(FerroProperty::as_styled::<T>).ok_or_else(|| self.no_styled_property(type_name::<T>()))
    }

    /// The rejection of [`try_styled_property`](Self::try_styled_property).
    #[cold]
    #[optimize(size)]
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

    /// Non-generic target property check shared by every animator.
    pub(crate) fn try_styled_property_erased(
        &self,
        value_type: TypeId,
        value_type_name: &'static str,
    ) -> Result<&'static FerroProperty, AnimationError> {
        self.property
            .get()
            .filter(|property| property.styled_codec_if_any().is_some() && property.property_type() == value_type)
            .ok_or_else(|| self.no_styled_property(value_type_name))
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
    type Value: StyledValue + Default;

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
    /// target property ([`AnimatorBase::try_styled_property`]) and the timing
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
        apply_erased(
            this.clone(),
            animation,
            control,
            clock,
            match_,
            on_complete,
            should_pause_on_invisible,
        )
    }
}

/// Type-erased interface consumed by the single shared animation engine
/// ([`AnimationInstance`], [`DisposeAnimationInstanceSubject`], key-frame
/// interpolation and preview sampling), avoiding per-value-type monomorphization.
pub(crate) trait ErasedAnimator: 'static {
    fn base(&self) -> &AnimatorBase;
    fn value_type_id(&self) -> TypeId;
    fn value_type_name(&self) -> &'static str;
    fn simple_spec(&self) -> Option<SimpleAnimatorSpec> {
        None
    }
    /// Checks that the animator can animate its target property.
    fn check_property(&self) -> Result<&'static FerroProperty, AnimationError> {
        self.base().try_styled_property_erased(self.value_type_id(), self.value_type_name())
    }
    fn default_value_anim(&self) -> AnimValue;
    fn neutral_value_boxed(&self, control: &Animatable) -> BoxedValue;
    fn resolve_frame_value(&self, frame: &AnimatorKeyFrame, neutral_value: &BoxedValue) -> BoxedValue;
    fn interpolate_anim(
        &self,
        progress: f64,
        old_value: &BoxedValue,
        new_value: &BoxedValue,
    ) -> AnimValue;

    fn bind_animation_anim(
        &self,
        control: &Animatable,
        instance: Rc<dyn IObservable<AnimValue>>,
    ) -> Rc<dyn IDisposable> {
        let property = self.base().property().expect(NO_PROPERTY);
        control.values().add_animation_binding(control, property, instance)
    }

    fn apply_final_fill_anim(&self, control: &Animatable, value: &AnimValue) {
        let property = self.base().property().expect(NO_PROPERTY);
        control.set_value_untyped(property, value.as_any(), BindingPriority::LocalValue);
    }
}

impl<A: Animator> ErasedAnimator for A {
    fn base(&self) -> &AnimatorBase {
        Animator::base(self)
    }

    fn value_type_id(&self) -> TypeId {
        TypeId::of::<A::Value>()
    }

    fn value_type_name(&self) -> &'static str {
        type_name::<A::Value>()
    }

    fn default_value_anim(&self) -> AnimValue {
        AnimValue::Boxed(Rc::new(A::Value::default()))
    }

    fn neutral_value_boxed(&self, control: &Animatable) -> BoxedValue {
        Rc::new(self.neutral_value(control))
    }

    fn resolve_frame_value(&self, frame: &AnimatorKeyFrame, neutral_value: &BoxedValue) -> BoxedValue {
        frame
            .with_value(|value| {
                value
                    .and_then(|value| self.typed_value(value))
                    .map(|typed| Rc::new(typed) as BoxedValue)
            })
            .unwrap_or_else(|| neutral_value.clone())
    }

    fn interpolate_anim(
        &self,
        progress: f64,
        old_value: &BoxedValue,
        new_value: &BoxedValue,
    ) -> AnimValue {
        let old = old_value
            .downcast_ref::<A::Value>()
            .expect("animator keyframe old value matches animator type");
        let new = new_value
            .downcast_ref::<A::Value>()
            .expect("animator keyframe new value matches animator type");
        AnimValue::Boxed(Rc::new(self.interpolate(progress, old, new)))
    }
}

/// How a [`SimpleAnimator`] obtains its neutral value for missing key frames.
#[derive(Clone, Copy)]
pub(crate) enum NeutralKind {
    /// Base value when present, otherwise the current effective value.
    BaseOrCurrent,
    /// Base value when present, otherwise the inherited or default value
    /// (ignoring active animations).
    Unanimated,
}

/// Descriptor for a single-type built-in animator instantiated through
/// [`SimpleAnimator`] so built-in value types share one [`IAnimator`] and
/// [`ErasedAnimator`] implementation instead of ~25 monomorphized copies.
#[derive(Clone, Copy)]
pub(crate) struct SimpleAnimatorSpec {
    pub animator_type: TypeId,
    pub value_type: TypeId,
    pub value_type_name: &'static str,
    pub neutral_kind: NeutralKind,
    pub default_value: fn() -> AnimValue,
    pub interpolate: fn(f64, &dyn AnyValue, &dyn AnyValue) -> AnimValue,
}

impl SimpleAnimatorSpec {
    #[inline]
    pub(crate) fn new<A: 'static, T: StyledValue + Default>(
        neutral_kind: NeutralKind,
        interpolate: fn(f64, &dyn AnyValue, &dyn AnyValue) -> AnimValue,
    ) -> Self {
        Self {
            animator_type: TypeId::of::<A>(),
            value_type: TypeId::of::<T>(),
            value_type_name: type_name::<T>(),
            neutral_kind,
            default_value: || AnimValue::Boxed(Rc::new(T::default())),
            interpolate,
        }
    }

    #[inline]
    pub(crate) fn new_inline<A: 'static, T: StyledValue + Default>(
        neutral_kind: NeutralKind,
        default_value: fn() -> AnimValue,
        interpolate: fn(f64, &dyn AnyValue, &dyn AnyValue) -> AnimValue,
    ) -> Self {
        Self {
            animator_type: TypeId::of::<A>(),
            value_type: TypeId::of::<T>(),
            value_type_name: type_name::<T>(),
            neutral_kind,
            default_value,
            interpolate,
        }
    }
}

/// Type-erased wrapper calling a typed `interpolate(progress, old, new)` helper
/// returning an inline [`AnimValue`].
#[inline]
pub(crate) fn inline_interpolate<T: PropertyValue>(
    f: fn(f64, &T, &T) -> T,
    wrap: fn(T) -> AnimValue,
    progress: f64,
    old_value: &dyn AnyValue,
    new_value: &dyn AnyValue,
) -> AnimValue {
    let old = old_value
        .downcast_ref::<T>()
        .expect("animator keyframe old value matches animator type");
    let new = new_value
        .downcast_ref::<T>()
        .expect("animator keyframe new value matches animator type");
    wrap(f(progress, old, new))
}

/// Type-erased wrapper calling a typed `interpolate(progress, old, new)` helper
/// returning a boxed [`AnimValue::Boxed`].
#[inline]
pub(crate) fn boxed_interpolate<T: PropertyValue>(
    f: fn(f64, &T, &T) -> T,
    progress: f64,
    old_value: &dyn AnyValue,
    new_value: &dyn AnyValue,
) -> AnimValue {
    let old = old_value
        .downcast_ref::<T>()
        .expect("animator keyframe old value matches animator type");
    let new = new_value
        .downcast_ref::<T>()
        .expect("animator keyframe new value matches animator type");
    AnimValue::Boxed(Rc::new(f(progress, old, new)))
}

/// Non-generic runtime animator backing built-in single-type animators.
pub(crate) struct SimpleAnimator {
    base: AnimatorBase,
    spec: SimpleAnimatorSpec,
}

impl SimpleAnimator {
    pub(crate) fn new(spec: SimpleAnimatorSpec) -> Self {
        Self { base: AnimatorBase::new(), spec }
    }

    pub(crate) fn factory(spec: SimpleAnimatorSpec) -> AnimatorFactory {
        Rc::new(move || Rc::new(Self::new(spec)))
    }
}

impl ErasedAnimator for SimpleAnimator {
    fn base(&self) -> &AnimatorBase {
        &self.base
    }

    fn value_type_id(&self) -> TypeId {
        self.spec.value_type
    }

    fn value_type_name(&self) -> &'static str {
        self.spec.value_type_name
    }

    #[inline]
    fn simple_spec(&self) -> Option<SimpleAnimatorSpec> {
        Some(self.spec)
    }

    fn default_value_anim(&self) -> AnimValue {
        (self.spec.default_value)()
    }

    fn neutral_value_boxed(&self, control: &Animatable) -> BoxedValue {
        let property = self.check_property().unwrap_or_else(|error| panic!("{error}"));
        match self.spec.neutral_kind {
            NeutralKind::BaseOrCurrent => default_neutral_value_boxed(control, property),
            NeutralKind::Unanimated => control.values().unanimated_value_boxed(control, property),
        }
    }

    fn resolve_frame_value(&self, frame: &AnimatorKeyFrame, neutral_value: &BoxedValue) -> BoxedValue {
        frame
            .boxed_value_of_type(self.spec.value_type)
            .unwrap_or_else(|| neutral_value.clone())
    }

    fn interpolate_anim(
        &self,
        progress: f64,
        old_value: &BoxedValue,
        new_value: &BoxedValue,
    ) -> AnimValue {
        (self.spec.interpolate)(progress, &**old_value, &**new_value)
    }
}

impl IAnimator for SimpleAnimator {
    fn property(&self) -> Option<&'static FerroProperty> {
        self.base.property()
    }

    fn set_property(&self, value: Option<&'static FerroProperty>) {
        self.base.set_property(value)
    }

    fn count(&self) -> usize {
        self.base.count()
    }

    fn get(&self, index: usize) -> Ref<AnimatorKeyFrame> {
        self.base.get(index)
    }

    fn add(&self, item: Ref<AnimatorKeyFrame>) {
        self.base.push(item)
    }

    fn animator_type(&self) -> TypeId {
        self.spec.animator_type
    }

    fn sample_for_preview(&self, control: &Animatable, positions: &[f64]) -> Option<Vec<BoxedValue>> {
        sample_for_preview_erased(self, None, control, positions)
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
        apply_erased(
            self,
            animation,
            control,
            clock,
            match_,
            on_complete,
            should_pause_on_invisible,
        )
    }
}

/// What a language binding gives for the values between two key frames ([`UntypedAnimator`]).
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub trait AnimationSteps: 'static {
    /// Whether it has values for the property.
    fn is_for(&self, property: &'static FerroProperty) -> bool;

    /// What a run has before its first step.
    fn first(&self, property: &'static FerroProperty) -> BoxedValue;

    /// The value at `progress` between two values of the property.
    fn between(&self, property: &'static FerroProperty, progress: f64, old_value: &BoxedValue, new_value: &BoxedValue) -> BoxedValue;
}

/// Runs the steps of a language binding for a property of any type. It knows its values only as what they are for the property, so there
/// is one for all types (docs/binary-size.md, section 4.40).
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub struct UntypedAnimator {
    base: AnimatorBase,
    steps: Rc<dyn AnimationSteps>,
}

#[cfg(feature = "language-binding")]
impl UntypedAnimator {
    pub fn new(steps: Rc<dyn AnimationSteps>) -> Self {
        Self { base: AnimatorBase::new(), steps }
    }

    /// The property, which [`check_property`](ErasedAnimator::check_property) has looked at.
    fn target(&self) -> &'static FerroProperty {
        self.base.property().expect("an animator has a property before it runs")
    }
}

#[cfg(feature = "language-binding")]
impl ErasedAnimator for UntypedAnimator {
    fn base(&self) -> &AnimatorBase {
        &self.base
    }

    fn value_type_id(&self) -> TypeId {
        self.target().property_type()
    }

    fn value_type_name(&self) -> &'static str {
        self.target().property_type_name()
    }

    fn check_property(&self) -> Result<&'static FerroProperty, AnimationError> {
        let property = self.base.property().ok_or_else(|| AnimationError(NO_PROPERTY.to_owned()))?;
        if property.is_direct() || !self.steps.is_for(property) {
            return Err(AnimationError("The property has no values an animator of .NET takes.".to_owned()));
        }
        Ok(property)
    }

    fn default_value_anim(&self) -> AnimValue {
        AnimValue::Boxed(self.steps.first(self.target()))
    }

    fn neutral_value_boxed(&self, control: &Animatable) -> BoxedValue {
        default_neutral_value_boxed(control, self.target())
    }

    fn resolve_frame_value(&self, frame: &AnimatorKeyFrame, neutral_value: &BoxedValue) -> BoxedValue {
        frame.boxed_value_of_type(self.value_type_id()).unwrap_or_else(|| neutral_value.clone())
    }

    fn interpolate_anim(&self, progress: f64, old_value: &BoxedValue, new_value: &BoxedValue) -> AnimValue {
        AnimValue::Boxed(self.steps.between(self.target(), progress, old_value, new_value))
    }
}

#[cfg(feature = "language-binding")]
impl IAnimator for UntypedAnimator {
    fn property(&self) -> Option<&'static FerroProperty> {
        self.base.property()
    }

    fn set_property(&self, value: Option<&'static FerroProperty>) {
        self.base.set_property(value)
    }

    fn count(&self) -> usize {
        self.base.count()
    }

    fn get(&self, index: usize) -> Ref<AnimatorKeyFrame> {
        self.base.get(index)
    }

    fn add(&self, item: Ref<AnimatorKeyFrame>) {
        self.base.push(item)
    }

    fn animator_type(&self) -> TypeId {
        TypeId::of::<Self>()
    }

    fn sample_for_preview(&self, control: &Animatable, positions: &[f64]) -> Option<Vec<BoxedValue>> {
        sample_for_preview_erased(self, None, control, positions)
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
        apply_erased(self, animation, control, clock, match_, on_complete, should_pause_on_invisible)
    }
}

fn default_neutral_value_boxed(control: &Animatable, property: &'static FerroProperty) -> BoxedValue {
    control
        .values()
        .get_boxed_base_value(property)
        .unwrap_or_else(|| property.routes().route_get_value(control))
}

/// Validates the target property and timing, then applies `animator` to `control`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_erased(
    animator: Rc<dyn ErasedAnimator>,
    animation: &Animation,
    control: &Animatable,
    clock: Option<Rc<dyn IClock>>,
    match_: Rc<dyn IObservable<bool>>,
    on_complete: Option<Rc<dyn Fn()>>,
    should_pause_on_invisible: bool,
) -> Result<Option<Rc<dyn IDisposable>>, AnimationError> {
    animator.check_property()?;
    crate::animation::animation_instance::validate_timing(animation)?;
    let visual_target = control.downcast_ref::<Visual>().map(Visual::to_ref);
    Ok(Some(apply_with_visual(
        animator,
        animation,
        control,
        clock,
        match_,
        on_complete,
        should_pause_on_invisible,
        visual_target,
    )))
}

/// Applies an animation to `control`, tying its lifetime and visibility
/// handling to `visual_target`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_with_visual(
    animator: Rc<dyn ErasedAnimator>,
    animation: &Animation,
    control: &Animatable,
    clock: Option<Rc<dyn IClock>>,
    match_: Rc<dyn IObservable<bool>>,
    on_complete: Option<Rc<dyn Fn()>>,
    should_pause_on_invisible: bool,
    visual_target: Option<Ref<Visual>>,
) -> Rc<dyn IDisposable> {
    let subject = DisposeAnimationInstanceSubject::new(
        animator,
        animation.to_ref(),
        control.to_ref(),
        clock,
        on_complete,
        should_pause_on_invisible,
        visual_target,
    );
    let subscription = match_.subscribe(subject.clone());
    let subject: Rc<dyn IDisposable> = subject;
    Rc::new(CompositeDisposable::from_disposables([
        subscription,
        subject,
    ]))
}

/// Runs the animation once: creates the instance that produces the values
/// and binds it to the control.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    animator: &Rc<dyn ErasedAnimator>,
    animation: &Ref<Animation>,
    control: &Ref<Animatable>,
    clock: Option<Rc<dyn IClock>>,
    on_complete: Option<Rc<dyn Fn()>>,
    should_pause_on_invisible: bool,
    visual_target: Option<&Ref<Visual>>,
    restart_on_reattach: Option<std::rc::Weak<DisposeAnimationInstanceSubject>>,
) -> Rc<dyn IDisposable> {
    let base_clock = clock
        .or_else(|| control.clock())
        .unwrap_or_else(Clock::global_clock);
    if !base_clock.runs_animations() {
        return Disposable::empty();
    }
    let instance = AnimationInstance::new(
        animation.clone(),
        control,
        animator.clone(),
        base_clock,
        on_complete,
        should_pause_on_invisible,
        visual_target,
        restart_on_reattach,
    );
    if animation.keeps_fill_at_animation_priority() {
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
        let binding = animator.bind_animation_anim(control, values);
        Rc::new(CompositeDisposable::from_disposables([producer, binding]))
    } else {
        animator.bind_animation_anim(control, instance)
    }
}

struct ScopedAnimationValue {
    value: RefCell<Option<AnimValue>>,
    subject: LightweightSubject<AnimValue>,
    complete: Cell<bool>,
    error: RefCell<Option<ObservableError>>,
}

impl IObservable<AnimValue> for ScopedAnimationValue {
    fn subscribe(&self, observer: Rc<dyn IObserver<AnimValue>>) -> Rc<dyn IDisposable> {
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

impl IObserver<AnimValue> for ScopedAnimationValue {
    fn on_next(&self, value: AnimValue) {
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

struct KeyFrameSegment {
    from_time: f64,
    from_frame: Option<usize>,
    to_time: f64,
    to_frame: Option<usize>,
    spline_frame: Option<usize>,
}

fn select_key_frame_segment(key_frames: &[Ref<AnimatorKeyFrame>], time: f64) -> KeyFrameSegment {
    debug_assert!(!key_frames.is_empty());
    let count = key_frames.len();

    // Before or right at the first frame which isn't at time 0.0: interpolate between 0.0 and the first frame.
    let first_frame = &key_frames[0];
    let first_time = first_frame.cue().cue_value();
    if time <= first_time && first_time > 0.0 {
        return KeyFrameSegment {
            from_time: 0.0,
            from_frame: first_frame.fill_before().then_some(0),
            to_time: first_time,
            to_frame: Some(0),
            spline_frame: Some(0),
        };
    }

    // Between two frames: interpolate between the previous frame and the next frame.
    for i in 1..count {
        let frame = &key_frames[i];
        let cue = frame.cue().cue_value();
        if time <= cue {
            return KeyFrameSegment {
                from_time: key_frames[i - 1].cue().cue_value(),
                from_frame: Some(i - 1),
                to_time: cue,
                to_frame: Some(i),
                spline_frame: Some(i),
            };
        }
    }

    // Past the last frame which is at time 1.0: interpolate between the last two frames.
    let last_frame = &key_frames[count - 1];
    let last_time = last_frame.cue().cue_value();
    if last_time >= 1.0 {
        if count == 1 {
            return KeyFrameSegment {
                from_time: 0.0,
                from_frame: last_frame.fill_before().then_some(0),
                to_time: last_time,
                to_frame: Some(0),
                spline_frame: Some(0),
            };
        }

        return KeyFrameSegment {
            from_time: key_frames[count - 2].cue().cue_value(),
            from_frame: Some(count - 2),
            to_time: last_time,
            to_frame: Some(count - 1),
            spline_frame: Some(count - 1),
        };
    }

    // Past the last frame which isn't at time 1.0: interpolate between the last frame and 1.0.
    KeyFrameSegment {
        from_time: last_time,
        from_frame: Some(count - 1),
        to_time: 1.0,
        to_frame: last_frame.fill_after().then_some(count - 1),
        spline_frame: Some(count - 1),
    }
}

#[cold]
#[optimize(size)]
fn read_neutral_boxed(
    animator: &dyn ErasedAnimator,
    neutral_cell: &RefCell<Option<BoxedValue>>,
) -> BoxedValue {
    neutral_cell
        .borrow()
        .clone()
        .unwrap_or_else(|| animator.default_value_anim().into_boxed())
}

/// Computes the value of the animation at `animation_time`, the eased
/// position within an iteration. `neutral_cell` stands in for the parts of
/// the iteration that no key frame covers.
pub(crate) fn interpolate_erased(
    animator: &dyn ErasedAnimator,
    animation_time: f64,
    neutral_cell: &RefCell<Option<BoxedValue>>,
) -> AnimValue {
    if let Some(spec) = animator.simple_spec() {
        let key_frames = animator.base().key_frames.borrow();
        if key_frames.is_empty() {
            return AnimValue::Boxed(read_neutral_boxed(animator, neutral_cell));
        }
        let seg = select_key_frame_segment(&key_frames, animation_time);
        let span = seg.to_time - seg.from_time;
        let mut progress = if span == 0.0 { 1.0 } else { (animation_time - seg.from_time) / span };
        if let Some(spline_idx) = seg.spline_frame {
            if let Some(key_spline) = key_frames[spline_idx].key_spline() {
                progress = key_spline.get_spline_progress(progress);
            }
        }
        if let (Some(fi), Some(ti)) = (seg.from_frame, seg.to_frame) {
            if fi == ti {
                if let Some(val) = key_frames[fi].with_value(|v| {
                    let v = v.filter(|v| v.as_any().type_id() == spec.value_type)?;
                    Some((spec.interpolate)(progress, v, v))
                }) {
                    return val;
                }
            } else if let Some(val) = key_frames[fi].with_value(|old| {
                let old = old.filter(|v| v.as_any().type_id() == spec.value_type)?;
                key_frames[ti].with_value(|new| {
                    let new = new.filter(|v| v.as_any().type_id() == spec.value_type)?;
                    Some((spec.interpolate)(progress, old, new))
                })
            }) {
                return val;
            }
        }
        let neutral = read_neutral_boxed(animator, neutral_cell);
        let from_value = match seg.from_frame {
            Some(idx) => key_frames[idx]
                .boxed_value_of_type(spec.value_type)
                .unwrap_or_else(|| neutral.clone()),
            None => neutral.clone(),
        };
        let to_value = match seg.to_frame {
            Some(idx) if seg.from_frame == Some(idx) => from_value.clone(),
            Some(idx) => key_frames[idx]
                .boxed_value_of_type(spec.value_type)
                .unwrap_or_else(|| neutral.clone()),
            None => neutral,
        };
        return (spec.interpolate)(progress, &*from_value, &*to_value);
    }

    let neutral = read_neutral_boxed(animator, neutral_cell);
    let (from_time, from_value, to_time, to_value, to_spline) = {
        let key_frames = animator.base().key_frames.borrow();
        if key_frames.is_empty() {
            return AnimValue::Boxed(neutral);
        }
        let seg = select_key_frame_segment(&key_frames, animation_time);
        let from_value = match seg.from_frame {
            Some(idx) => animator.resolve_frame_value(&key_frames[idx], &neutral),
            None => neutral.clone(),
        };
        let to_value = match seg.to_frame {
            Some(idx) if seg.from_frame == Some(idx) => from_value.clone(),
            Some(idx) => animator.resolve_frame_value(&key_frames[idx], &neutral),
            None => neutral,
        };
        let to_spline = seg.spline_frame.and_then(|idx| key_frames[idx].key_spline().cloned());
        (seg.from_time, from_value, seg.to_time, to_value, to_spline)
    };

    let span = to_time - from_time;
    let mut progress = if span == 0.0 { 1.0 } else { (animation_time - from_time) / span };

    if let Some(key_spline) = &to_spline {
        progress = key_spline.get_spline_progress(progress);
    }

    animator.interpolate_anim(progress, &from_value, &to_value)
}

pub(crate) fn sample_for_preview_erased(
    animator: &dyn ErasedAnimator,
    specialized: Option<Rc<dyn IAnimator>>,
    target: &Animatable,
    positions: &[f64],
) -> Option<Vec<BoxedValue>> {
    let property = animator.check_property().ok()?;
    if !property.is_attached()
        && !property.owner_type().is_assignable_from(target.get_type())
        && !FerroPropertyRegistry::instance().is_registered_for(target, property)
    {
        return None;
    }
    if let Some(specialized) = specialized {
        return specialized.sample_for_preview(target, positions);
    }
    let base = RefCell::new(Some(animator.neutral_value_boxed(target)));
    Some(
        positions
            .iter()
            .map(|&position| interpolate_erased(animator, position, &base).into_boxed())
            .collect(),
    )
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
        let target = self.preview_target(control)?;
        sample_for_preview_erased(self, self.specialized_animator(), &target, positions)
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
