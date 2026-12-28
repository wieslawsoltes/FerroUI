//! The animations of .NET. FerroUI runs them: an `Animation` of .NET gives its time and its key frames to the one FerroUI has for
//! it, one after the other, when that starts on an object, and .NET is called at the end. An animator or an easing an application writes is asked for each step.
//!
//! The transitions of an object are a list FerroUI has beside the one of .NET. .NET says what one is, and the class FerroUI has for values of the type of
//! its property moves them. It is asked again only when one of its transitions has changed.

use crate::described::describe;
use crate::managed::{for_call, managed_of, template_numbered, ManagedTemplate};
use crate::managed_binding::BoundValues;
use crate::managed_media::{easing_of, give, slice};
use crate::managed_object::{Form, ManagedObject};
use crate::managed_styles::{native_of, SetterForm};
use crate::slots::{animator as animator_of, holder, steps, take};
use crate::store::call;
use crate::values::opaque_value;
use ferroui_base::animation::easings::{Easing, IEasing, SharedEasing};
use ferroui_base::animation::{
    Animatable, Animation, AnimationTask, BoolTransition, BoxShadowsTransition, BrushTransition, ColorTransition, CornerRadiusTransition, Cue, DoubleTransition, EffectTransition, FillMode,
    FloatTransition, FontVariationSettingsTransition, IAnimation, IAnimationSetter, IClock, ITransition, IntegerTransition, InterpolatingAnimator, IterationCount, KeyFrame, KeySpline,
    PlaybackBehavior, PlaybackDirection, PointTransition, RelativePointTransition, SignedDuration, SizeTransition, ThicknessTransition, TransformOperationsTransition, Transition, TransitionInstance,
    TransitionObservableBase, TransitionRow, TransitionTime, Transitions, VectorTransition,
};
use ferroui_base::data::core::ValueType;
use ferroui_base::data::BindingPriority;
use ferroui_base::media::effects::IEffect;
use ferroui_base::media::{BoxShadows, Color, FontVariationSettings, IBrush, ITransform};
use ferroui_base::reactive::{Disposable, IDisposable, IObservable, Observable, ObservableExt};
use ferroui_base::styling::{Setter, SetterValue};
use ferroui_base::threading::{CancellationToken, Dispatcher, DispatcherPriority};
use ferroui_base::utilities::Decimal;
use ferroui_base::{BoxedValue, CornerRadius, FerroObject, FerroProperty, Point, Ref, RelativePoint, Size, StyledValue, Thickness, Upcast, Vector};
use ferroui_capi::{object_of, on_ui_thread, property_of, value_of_object, value_of_text, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_OK, FERRO_TYPE_MISMATCH};
use ferroui_capi_base::{opaque, FerroSlice};
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::rc::Rc;

/// What .NET does for its animations.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AnimationCalls {
    /// Gives an animation its time and its key frames for an object it starts on, with [`ferro_avalonia_animation_set`] and what follows it:
    /// the handle of the animation, 0 when that failed.
    pub prepare: unsafe extern "C" fn(*const Form, *mut c_void) -> u64,
    /// A step of an animator of an application between two values of a property, by its number: 0 when that failed.
    pub step: unsafe extern "C" fn(*const Form, i32, f64, *const c_void, *const c_void, *mut c_void) -> u8,
    /// The value of an easing of an application, by its weak handle.
    pub ease: unsafe extern "C" fn(*mut c_void, f64) -> f64,
    /// A run is over, by its number, or was ended.
    pub ended: unsafe extern "C" fn(i64),
    /// Has a transition, by its weak handle, say what it is now, with [`ferro_avalonia_transition_start`] for the second.
    pub begin: unsafe extern "C" fn(*mut c_void, *mut c_void),
}

ferroui_base::ferro_thread_local! {
    static CALLS: Cell<Option<AnimationCalls>> = const { Cell::new(None) };
    /// How often .NET said that a transition is another one now.
    static CHANGES: Cell<u64> = const { Cell::new(0) };
    /// The runs .NET has not ended.
    static RUNS: RefCell<HashMap<i64, Rc<dyn IDisposable>>> = RefCell::new(HashMap::new());
}

/// The steps between two decimals, which only .NET has properties of.
#[derive(Default)]
struct DecimalSteps;

impl InterpolatingAnimator for DecimalSteps {
    type Value = Decimal;

    fn interpolate(&self, progress: f64, old_value: &Decimal, new_value: &Decimal) -> Decimal {
        // Two numbers at the ends of the range are further apart than a number can say.
        let step = || new_value.checked_sub(*old_value)?.checked_mul(Decimal::from_f64(progress))?.checked_add(*old_value);
        step().unwrap_or(*new_value)
    }
}

/// Sets what .NET does for its animations. Once, before the first animation. UI thread only.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_animation_calls(calls: *const AnimationCalls) {
    // SAFETY: the caller's.
    CALLS.with(|slot| slot.set(Some(unsafe { *calls })));
    Animation::register_custom_animator::<DecimalSteps>();
}

/// Asks an animator of .NET for a step: whether it wrote a value to `out`.
///
/// # Safety
/// The values have the form of the property `number`, and `out` has room for one.
pub(crate) unsafe fn step(own: &ManagedObject, number: i32, progress: f64, old: *const c_void, new: *const c_void, out: *mut c_void) -> bool {
    // SAFETY: .NET gave the function; the rest is the caller's.
    for_call(CALLS.with(Cell::get)).is_some_and(|calls| unsafe { (calls.step)(&own.form(), number, progress, old, new, out) } != 0)
}

/// An easing an application writes: who has it knows its object, as a control does with a template.
struct ManagedEasing(Rc<ManagedTemplate>);

impl IEasing for ManagedEasing {
    fn ease(&self, progress: f64) -> f64 {
        // SAFETY: .NET gave the function; the weak handle is no other object's while this has it.
        for_call(CALLS.with(Cell::get)).map_or(progress, |calls| unsafe { (calls.ease)(self.0.data, progress) })
    }

    fn to_shared(&self) -> std::sync::Arc<SharedEasing> {
        // The thread that renders cannot ask .NET: it gets the curve in steps.
        std::sync::Arc::new(SteppedEasing((0..=64).map(|at| self.ease(f64::from(at) / 64.0)).collect()))
    }
}

/// A curve as its values at 65 places, with lines between.
#[derive(Clone)]
struct SteppedEasing(Vec<f64>);

impl IEasing for SteppedEasing {
    fn ease(&self, progress: f64) -> f64 {
        let at = progress.clamp(0.0, 1.0) * 64.0;
        let first = (at as usize).min(63);
        self.0[first] + (self.0[first + 1] - self.0[first]) * (at - first as f64)
    }

    fn to_shared(&self) -> std::sync::Arc<SharedEasing> {
        std::sync::Arc::new(self.clone())
    }
}

/// The easing of .NET with a handle of [`crate::managed::ferro_avalonia_template`].
pub(crate) fn own_easing(handle: &str) -> Option<Easing> {
    Some(Easing::new(ManagedEasing(template_numbered(handle.parse().ok()?)?)))
}

/// The value of a setter for an object, and the property it is for.
///
/// # Safety
/// The setter is one of .NET.
unsafe fn setter_of(given: &SetterForm, target: &Ref<FerroObject>, text: &[u8]) -> Option<(&'static FerroProperty, SetterValue)> {
    let place: *const c_void = std::ptr::addr_of!(given.value).cast();
    // SAFETY: the caller's; a property lives as long as the program.
    if let Some(property) = unsafe { given.property.as_ref::<'static>() }.filter(|_| given.what < 5) {
        if given.what == 1 {
            // SAFETY: the form of the binding is there.
            let binding = ManagedObject::new(unsafe { place.cast::<Form>().read() });
            let values: Rc<dyn IObservable<BoxedValue>> = Rc::new(BoundValues { binding, target: target.downgrade(), property });
            return Some((property, SetterValue::Binding(values)));
        }
        // SAFETY: the value has the form `kind` says, over the four numbers.
        return Some((property, SetterValue::Value(unsafe { take(property, given.kind, place) }?)));
    }
    let property = property_of(target, given.second as i64)?;
    let value = if given.what == 6 {
        value_of_text(property, std::str::from_utf8(text).ok()?)?
    } else if opaque::is_opaque(given.value) {
        opaque_value(property.property_type(), given.value)?
    } else {
        value_of_object(property, given.value)?
    };
    Some((property, SetterValue::Value(value)))
}

fn animation_of(handle: FerroHandle) -> Option<Ref<Animation>> {
    object_of(handle)?.cast()
}

/// Gives an animation its time, whose spans are ticks of 100 nanoseconds, and its curve by its name. Less than no iterations are iterations
/// without an end. The key frames it had go: those it has now follow ([`ferro_avalonia_animation_frame`]). UI thread only.
///
/// # Safety
/// `easing` has as many bytes as said.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_animation_set(
    animation: FerroHandle,
    duration: i64,
    delay: i64,
    between: i64,
    iterations: i64,
    direction: i32,
    behavior: i32,
    fill: i32,
    speed: f64,
    easing: *const c_char,
    easing_length: i64,
) -> FerroStatus {
    crate::changes::take_first!();
    let Some(animation) = animation_of(animation) else { return FERRO_BAD_HANDLE };
    // SAFETY: the caller's.
    let easing = std::str::from_utf8(unsafe { slice(easing.cast(), easing_length) }).ok().and_then(easing_of);
    call(|| {
        animation.set_duration(SignedDuration::from_ticks(duration));
        animation.set_delay(SignedDuration::from_ticks(delay));
        animation.set_delay_between_iterations(SignedDuration::from_ticks(between));
        animation.set_iteration_count(u64::try_from(iterations).map_or(IterationCount::INFINITE, IterationCount::new));
        animation.set_playback_direction(match direction {
            1 => PlaybackDirection::Reverse,
            2 => PlaybackDirection::Alternate,
            3 => PlaybackDirection::AlternateReverse,
            _ => PlaybackDirection::Normal,
        });
        animation.set_playback_behavior(match behavior {
            1 => PlaybackBehavior::Always,
            2 => PlaybackBehavior::OnlyIfVisible,
            _ => PlaybackBehavior::Auto,
        });
        animation.set_fill_mode(match fill {
            1 => FillMode::Forward,
            2 => FillMode::Backward,
            3 => FillMode::Both,
            _ => FillMode::None,
        });
        animation.set_speed_ratio(speed);
        animation.set_easing(easing.unwrap_or_default());
        animation.children().clear();
    })
}

/// Adds a key frame to an animation: at a part of the duration, or with `is_time` at a number of ticks. `curve` has the four numbers of
/// its spline, or none. Its setters follow ([`ferro_avalonia_animation_setter`]). UI thread only.
///
/// # Safety
/// `curve` has as many numbers as said.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_animation_frame(animation: FerroHandle, cue: f64, is_time: bool, ticks: i64, curve: *const f64, curve_count: i64) -> FerroStatus {
    crate::changes::take_first!();
    let Some(animation) = animation_of(animation) else { return FERRO_BAD_HANDLE };
    // SAFETY: the caller's.
    let curve = unsafe { slice(curve, curve_count) };
    call(|| {
        let frame = KeyFrame::new();
        if is_time {
            frame.set_key_time(SignedDuration::from_ticks(ticks));
        } else {
            frame.set_cue(Cue::new(cue));
        }
        if let [x1, y1, x2, y2] = *curve {
            frame.set_key_spline(Some(KeySpline::with_points(x1, y1, x2, y2)));
        }
        animation.children().add(frame);
    })
}

/// Adds a setter to the last key frame of an animation that starts on an object. It has a value or a binding for a property both sides have
/// ([`SetterForm`]); and for the property of FerroUI beside one of .NET, whose ID is `second`, what the value is there: with 5 for `what`
/// the handle `value`, with 6 the text. `animator` is the one of .NET for the values, if there is one. Beside another property it is what the
/// one of .NET has as long as that is animated: .NET reads the value of FerroUI in its place. UI thread only.
///
/// # Safety
/// `setter` and `animator` point to what they say, and `text` has as many bytes as said.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_animation_setter(
    animation: FerroHandle,
    target: FerroHandle,
    setter: *const SetterForm,
    animator: *const Form,
    text: *const c_char,
    text_length: i64,
) -> FerroStatus {
    crate::changes::take_first!();
    let (Some(animation), Some(target)) = (animation_of(animation), object_of(target)) else { return FERRO_BAD_HANDLE };
    // SAFETY: the caller's.
    let (given, own, text) = unsafe { (&*setter, *animator, slice(text.cast(), text_length)) };
    call(|| {
        let children = animation.children();
        let setters = children.get(children.count() - 1).setters();
        let own = (own.number != 0).then(|| ManagedObject::new(own));
        // SAFETY: the caller's.
        let Some((property, value)) = (unsafe { setter_of(given, &target, text) }) else {
            ferroui_base::refuse!(Argument, return, "The value of a key frame is none of its property.");
        };
        let setter: Rc<dyn IAnimationSetter> = Setter::with_value(property, value);
        if given.what < 5 {
            if let Some(own) = own {
                let Some(animator) = animator_of(property, given.kind, own) else {
                    ferroui_base::refuse!(Argument, return, "The property has no values an animator of .NET takes.");
                };
                Animation::set_animator(&setter, animator);
            }
            return setters.add(setter);
        }
        setters.add(setter);
        // SAFETY: the caller's; a property lives as long as the program.
        if let (Some(property), Some(own)) = (unsafe { given.property.as_ref::<'static>() }, own) {
            // After the other one: .NET reads that when it is told of this.
            let setter: Rc<dyn IAnimationSetter> = Setter::with_value(property, SetterValue::Value(Rc::new(own.clone())));
            Animation::set_animator(&setter, holder(own));
            setters.add(setter);
        }
    })
}

fn tell_ended(number: i64) {
    if let Some(calls) = for_call(CALLS.with(Cell::get)) {
        // SAFETY: .NET gave the function, which takes a number.
        unsafe { (calls.ended)(number) };
    }
}

/// Runs an animation on an object. .NET is told the end, which may come before this returns. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_animation_run(animation: FerroHandle, target: FerroHandle, number: i64) -> FerroStatus {
    crate::changes::take_first!();
    let (Some(animation), Some(target)) = (animation_of(animation), object_of(target)) else { return FERRO_BAD_HANDLE };
    let Some(target) = target.cast::<Animatable>() else { return FERRO_TYPE_MISMATCH };
    call(|| {
        let is_over = Rc::new(Cell::new(false));
        let over = is_over.clone();
        let ended: Rc<dyn Fn()> = Rc::new(move || {
            over.set(true);
            tell_ended(number);
        });
        // What an animator refuses is thrown by .NET, as what an object refuses elsewhere: nothing runs then.
        let run = match animation.try_apply(&target, None, Observable::return_(true), Some(ended), true) {
            Ok(run) => run,
            Err(error) => ferroui_base::refuse!(State, return, "{error}"),
        };
        if is_over.get() {
            run.dispose();
        } else {
            RUNS.with(|runs| runs.borrow_mut().insert(number, run));
        }
    })
}

/// Keeps what ends a run .NET knows by a number, for [`ferro_avalonia_animation_cancel`].
pub(crate) fn begin_run(number: i64, run: Rc<dyn IDisposable>) {
    RUNS.with(|runs| runs.borrow_mut().insert(number, run));
}

/// Tells .NET that a run is over, unless it ended it.
pub(crate) fn end_run(number: i64) {
    if RUNS.with(|runs| runs.borrow_mut().remove(&number)).is_some() {
        tell_ended(number);
    }
}

/// Ends a run, also one that is over. .NET is told unless it was before. On another thread than that of the UI it ends when that gets to it.
#[no_mangle]
pub extern "C" fn ferro_avalonia_animation_cancel(number: i64) {
    if !on_ui_thread() {
        return Dispatcher::ui_thread().post(move || ferro_avalonia_animation_cancel(number), DispatcherPriority::SEND);
    }
    let run = RUNS.with(|runs| runs.borrow_mut().remove(&number));
    if let Some(run) = run {
        call(|| {
            run.dispose();
            tell_ended(number);
        });
    }
}

/// An animation of .NET in a style.
pub(crate) struct StyleAnimation(pub(crate) ManagedObject);

impl StyleAnimation {
    /// The animation of FerroUI, with the key frames .NET has now.
    fn prepared(&self, control: &Animatable) -> Option<Ref<Animation>> {
        let (calls, (data, _)) = (for_call(CALLS.with(Cell::get))?, managed_of(control.upcast())?);
        // SAFETY: .NET gave the function and the data; the form lives through the call.
        object_of(unsafe { (calls.prepare)(&self.0.form(), data) })?.cast::<Animation>()
    }
}

impl IAnimation for StyleAnimation {
    fn apply(
        &self,
        control: &Animatable,
        clock: Option<Rc<dyn IClock>>,
        match_: Rc<dyn IObservable<bool>>,
        on_complete: Option<Rc<dyn Fn()>>,
        is_manually_started: bool,
    ) -> Rc<dyn IDisposable> {
        self.prepared(control).map_or_else(Disposable::empty, |animation| animation.apply(control, clock, match_, on_complete, is_manually_started))
    }

    fn run_async(&self, control: &Animatable, clock: Option<Rc<dyn IClock>>, cancellation_token: CancellationToken) -> AnimationTask {
        self.prepared(control).map_or_else(AnimationTask::completed, |animation| animation.run_async_with_clock(control, clock, cancellation_token))
    }
}

// ---- transitions ------------------------------------------------------------------------------------------------------

/// A transition of .NET in a list of them.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TransitionForm {
    /// Its weak handle.
    pub own: *mut c_void,
    /// The property it moves: that of FerroUI beside one of .NET whose values are objects.
    pub property: *const FerroProperty,
}

/// What a transition of .NET is when it starts.
struct Start {
    time: TransitionTime,
    /// That is so until .NET says that something has changed. A curve with numbers may get others, which nobody says.
    stays: bool,
    /// What finds the values between two others in .NET, none where FerroUI does.
    own: ManagedObject,
}

/// A transition of .NET, by its weak handle, for a property.
struct PropertyTransition {
    own: usize,
    property: &'static FerroProperty,
    /// What .NET said of it last, and how many changes there were of transitions then ([`CHANGES`]).
    known: RefCell<Option<(u64, TransitionTime)>>,
}

impl PropertyTransition {
    fn new(own: usize, property: &'static FerroProperty) -> Rc<Self> {
        Rc::new(Self { own, property, known: RefCell::new(None) })
    }

    /// Has .NET say what the transition is now: none when it cannot.
    fn ask(&self) -> Option<Start> {
        let calls = for_call(CALLS.with(Cell::get))?;
        let mut start: Option<Start> = None;
        // SAFETY: .NET gave the function and the handle, which it has as long as the transition is in its list; the place lives through the call.
        unsafe { (calls.begin)(self.own as *mut c_void, (&raw mut start).cast()) };
        let known = start.as_ref().filter(|start| start.stays && start.own.form() == Form::default());
        self.known.replace(known.map(|start| (CHANGES.get(), start.time.clone())));
        start
    }
}

/// The row that moves the values of a property ([`TransitionRow`]), with the class FerroUI has for their type.
fn row_of(property: &'static FerroProperty) -> Option<Rc<TransitionRow>> {
    macro_rules! first_of {
        ($($class:ident: $value:ty),* $(,)?) => {
            $(if property.property_type() == TypeId::of::<$value>() {
                return Some(TransitionRow::new(property.as_styled::<$value>()?, <$class as Transition<$value>>::STEPS?));
            })*
        };
    }
    first_of! {
        DoubleTransition: f64, BrushTransition: Option<Rc<dyn IBrush>>, TransformOperationsTransition: Option<Rc<dyn ITransform>>, ThicknessTransition: Thickness,
        CornerRadiusTransition: CornerRadius, ColorTransition: Color, BoxShadowsTransition: BoxShadows, EffectTransition: Option<Rc<dyn IEffect>>, BoolTransition: bool,
        IntegerTransition: i32, FloatTransition: f32, PointTransition: Point, RelativePointTransition: RelativePoint, SizeTransition: Size, VectorTransition: Vector,
        FontVariationSettingsTransition: Option<FontVariationSettings>,
    }
    None
}

/// Finds the value between two brushes, effects or transforms of .NET, for a property only .NET has, and gives it as numbers (`described.rs`): none for a
/// value that has no numbers, as one with a picture. UI thread only.
///
/// # Safety
/// `out` is writable; `ferro_slice_release` gives the numbers back.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_between(old_value: FerroHandle, new_value: FerroHandle, progress: f64, out: *mut FerroSlice) -> FerroStatus {
    fn found<C: Transition<T>, T: StyledValue>(transition: &C, handles: [FerroHandle; 2], progress: f64) -> Option<Vec<f64>> {
        let of = |handle| (*native_of(ValueType::of::<T>(), handle)?).as_any().downcast_ref::<T>().cloned();
        let ([old_value, new_value], value) = (handles.map(of), Rc::new(Cell::new(None)));
        let to = value.clone();
        C::do_transition(transition, Observable::return_(progress), old_value?, new_value?).subscribe_fn(move |value| to.set(Some(value))).dispose();
        describe(&value.take()?)
    }
    let (handles, mut numbers) = ([old_value, new_value], None);
    let status = call(|| {
        numbers = found(&*BrushTransition::new(), handles, progress)
            .or_else(|| found(&*EffectTransition::new(), handles, progress))
            .or_else(|| found(&*TransformOperationsTransition::new(), handles, progress));
    });
    if status != FERRO_OK {
        return status;
    }
    // SAFETY: the caller's.
    unsafe { give(numbers.unwrap_or_default(), out) }
}

impl ITransition for PropertyTransition {
    /// Only for one whose values .NET finds.
    fn apply(&self, control: &Animatable, clock: Rc<dyn IClock>, old_value: &BoxedValue, new_value: &BoxedValue) -> Rc<dyn IDisposable> {
        let Some(Start { time, own, .. }) = self.ask().filter(|start| start.own.form() != Form::default()) else { return Disposable::empty() };
        let progress = TransitionInstance::new(clock, time.delay, time.duration);
        let values = TransitionObservableBase::new(progress, time.easing, steps(self.property, own, old_value.clone(), new_value.clone()));
        control.bind_property_untyped(self.property, values, BindingPriority::Animation)
    }

    fn new_row(&self) -> Option<Rc<TransitionRow>> {
        if self.ask()?.own.form() == Form::default() { row_of(self.property) } else { None }
    }

    fn time(&self) -> Option<TransitionTime> {
        let known = self.known.borrow().as_ref().filter(|(changes, _)| *changes == CHANGES.get()).map(|(_, time)| time.clone());
        known.or_else(|| Some(self.ask()?.time))
    }

    fn property(&self) -> &'static FerroProperty {
        self.property
    }

    /// The list of .NET is given again for another one.
    fn set_property(&self, _: &'static FerroProperty) {}

    fn reference_id(&self) -> *const () {
        self.own as *const ()
    }
}

/// Gives a list of transitions those the one of .NET has now, and returns its handle: that of a new one for 0. One that stays goes on. UI thread only.
///
/// # Safety
/// `items` has `count` transitions, whose handles are good as long as they are in the list.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_transitions_set(list: FerroHandle, items: *const TransitionForm, count: i64) -> FerroHandle {
    let known = opaque::clone_value::<Transitions>(list).unwrap_or_default();
    // SAFETY: the caller's.
    let items = unsafe { slice(items, count) };
    let is = |known: &Rc<dyn ITransition>, item: &TransitionForm| known.reference_id() == item.own.cast_const().cast() && std::ptr::eq(known.property(), item.property);
    call(|| {
        // After each step the list begins with the items so far, so what is left after the last one has gone. A move changes nothing on an object.
        for (at, item) in items.iter().enumerate() {
            let found = known.snapshot().iter().skip(at).position(|one| is(one, item));
            match found {
                Some(0) => {}
                Some(further) => known.move_item(at + further, at),
                None => {
                    // SAFETY: the caller's; a property lives as long as the program.
                    let property: Option<&'static FerroProperty> = unsafe { item.property.as_ref() };
                    let Some(property) = property else { return };
                    known.insert(at, PropertyTransition::new(item.own as usize, property));
                }
            }
        }
        while known.count() > items.len() {
            known.remove_at(known.count() - 1);
        }
    });
    if list == 0 { opaque::insert(known) } else { list }
}

/// Says what a transition that starts is now: its time in ticks of 100 nanoseconds, its curve by its name, and what finds the values between two others,
/// where .NET does. `start` is what it was asked with, null for one that has changed since: FerroUI asks again then. UI thread only.
///
/// # Safety
/// `start` comes from the call this is an answer to, `easing` has as many bytes as said, and `own` is the form of an object. None is read where `start` is null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_transition_start(start: *mut c_void, duration: i64, delay: i64, easing: *const c_char, easing_length: i64, own: *const Form) -> FerroStatus {
    if start.is_null() {
        CHANGES.set(CHANGES.get() + 1);
        return FERRO_OK;
    }
    // SAFETY: the caller's.
    let (start, easing, own) = unsafe { (&mut *start.cast::<Option<Start>>(), slice(easing.cast(), easing_length), *own) };
    let stays = !easing.contains(&b',');
    let easing = std::str::from_utf8(easing).ok().and_then(easing_of).unwrap_or_default();
    let time = TransitionTime { duration: SignedDuration::from_ticks(duration), delay: SignedDuration::from_ticks(delay), easing };
    *start = Some(Start { time, stays, own: ManagedObject::new(own) });
    FERRO_OK
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ferroui_base::layout::Layoutable;
    use ferroui_base::Visual;

    /// A list follows that of .NET through changes by chance: it has the same transitions in the same order, and one that stays is the same object, so
    /// that what it runs goes on.
    pub(crate) fn a_list_has_the_transitions_it_is_given() {
        let property = |of: usize| if of.is_multiple_of(2) { Visual::opacity_property().as_property() } else { Layoutable::width_property().as_property() };
        // SAFETY: the forms live through the call, and nobody asks what is behind the handles.
        let give = |list, items: &[usize]| unsafe {
            let forms: Vec<_> = items.iter().map(|of| TransitionForm { own: (8 * (of + 1)) as *mut c_void, property: property(*of) }).collect();
            ferro_avalonia_transitions_set(list, forms.as_ptr(), forms.len() as i64)
        };
        let list = give(0, &[]);
        let known = opaque::clone_value::<Transitions>(list).ok().expect("the list has a handle");
        let (mut chance, mut items) = (7u64, Vec::new());
        for step in 0..500 {
            chance = chance.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let (what, place) = (chance >> 60, (chance >> 40) as usize % (items.len() + 1));
            match what {
                0..6 => items.insert(place, step),
                6..11 if place < items.len() => {
                    items.remove(place);
                }
                11..15 if place < items.len() => {
                    let moved = items.remove(place);
                    items.insert((chance >> 20) as usize % (items.len() + 1), moved);
                }
                15 => items.clear(),
                _ => {}
            }
            let before = known.snapshot();
            assert_eq!(give(list, &items), list);
            let now = known.snapshot();
            assert_eq!(now.iter().map(|one| one.reference_id() as usize / 8 - 1).collect::<Vec<_>>(), items, "step {step}");
            for one in now.iter() {
                assert!(std::ptr::eq(one.property(), property(one.reference_id() as usize / 8 - 1)));
                let was = before.iter().find(|was| was.reference_id() == one.reference_id());
                assert!(was.is_none_or(|was| Rc::ptr_eq(was, one)), "step {step}");
            }
        }
        assert_eq!(ferroui_capi_base::ferro_opaque_release(list), FERRO_OK);
        one_is_asked_again_when_it_has_changed();
    }

    ferroui_base::ferro_thread_local! {
        /// How often .NET was asked what a transition is, and the curve it says.
        static ASKED: Cell<(i64, &'static str)> = const { Cell::new((0, "CubicEaseIn")) };
    }

    /// .NET says what a transition is once, and again when one has changed; for every run where its curve may have changed without a word.
    fn one_is_asked_again_when_it_has_changed() {
        unsafe extern "C" fn prepare(_: *const Form, _: *mut c_void) -> u64 { 0 }
        unsafe extern "C" fn step(_: *const Form, _: i32, _: f64, _: *const c_void, _: *const c_void, _: *mut c_void) -> u8 { 0 }
        unsafe extern "C" fn ease(_: *mut c_void, progress: f64) -> f64 { progress }
        unsafe extern "C" fn ended(_: i64) {}
        unsafe extern "C" fn begin(_: *mut c_void, start: *mut c_void) {
            let (asked, curve) = ASKED.get();
            ASKED.set((asked + 1, curve));
            // SAFETY: the answer to this call.
            unsafe { ferro_avalonia_transition_start(start, asked + 1, 0, curve.as_ptr().cast(), curve.len() as i64, &Form::default()) };
        }
        // SAFETY: nothing is read for a null place.
        let changes = || unsafe { ferro_avalonia_transition_start(std::ptr::null_mut(), 0, 0, std::ptr::null(), 0, std::ptr::null()) };
        let before = CALLS.replace(Some(AnimationCalls { prepare, step, ease, ended, begin }));
        let property = Visual::opacity_property().as_property();
        let [one, other] = [8, 16].map(|own| PropertyTransition::new(own, property));
        let ticks = |of: &PropertyTransition| of.time().expect("it is said").duration.ticks();
        assert!(one.new_row().is_some() && other.new_row().is_some());
        assert_eq!([ticks(&one), ticks(&other), ticks(&one), ASKED.get().0], [1, 2, 1, 2]);
        assert_eq!(changes(), FERRO_OK);
        assert_eq!([ticks(&other), ticks(&one), ticks(&other), ASKED.get().0], [3, 4, 3, 4]);
        ASKED.set((4, "0.1,0.2,0.3,1"));
        changes();
        assert_eq!([ticks(&one), ticks(&one), ASKED.get().0], [5, 6, 6]);
        CALLS.set(before);
        assert!(PropertyTransition::new(24, property).new_row().is_none() || before.is_some());
    }
}
