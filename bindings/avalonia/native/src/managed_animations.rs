//! The animations of .NET. FerroUI runs them: an `Animation` of .NET gives its time and its key frames to the one FerroUI has for
//! it, one after the other, when that starts on an object, and .NET is called at the end. An animator or an easing an application writes is asked for each step.

use crate::managed::managed_of;
use crate::managed_binding::BoundValues;
use crate::managed_media::{easing_of, slice};
use crate::managed_object::{Form, ManagedObject};
use crate::managed_styles::SetterForm;
use crate::slots::{animator as animator_of, take};
use crate::store::call;
use crate::values::opaque_value;
use ferroui_base::animation::easings::{Easing, IEasing, SharedEasing};
use ferroui_base::animation::{
    Animatable, Animation, AnimationTask, Cue, FillMode, IAnimation, IAnimationSetter, IClock, InterpolatingAnimator, IterationCount, KeyFrame, KeySpline, PlaybackBehavior, PlaybackDirection,
    SignedDuration,
};
use ferroui_base::reactive::{Disposable, IDisposable, IObservable, Observable};
use ferroui_base::styling::{Setter, SetterValue};
use ferroui_base::threading::{CancellationToken, Dispatcher, DispatcherPriority};
use ferroui_base::utilities::Decimal;
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, Ref, Upcast};
use ferroui_capi::{object_of, on_ui_thread, property_of, value_of_object, value_of_text, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_TYPE_MISMATCH};
use ferroui_capi_base::opaque;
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
}

ferroui_base::ferro_thread_local! {
    static CALLS: Cell<Option<AnimationCalls>> = const { Cell::new(None) };
    /// The runs .NET has not ended.
    static RUNS: RefCell<HashMap<i64, Rc<dyn IDisposable>>> = RefCell::new(HashMap::new());
}

/// The steps between two decimals, which only .NET has properties of.
#[derive(Default)]
struct DecimalSteps;

impl InterpolatingAnimator for DecimalSteps {
    type Value = Decimal;

    fn interpolate(&self, progress: f64, old_value: &Decimal, new_value: &Decimal) -> Decimal {
        let step = (*new_value - *old_value).checked_mul(Decimal::from_f64(progress));
        // One that is too large for a decimal: the value it goes to.
        step.and_then(|step| step.checked_add(*old_value)).unwrap_or(*new_value)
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
    CALLS.with(Cell::get).is_some_and(|calls| unsafe { (calls.step)(&own.form(), number, progress, old, new, out) } != 0)
}

/// An easing an application writes, by its weak handle.
struct ManagedEasing(usize);

impl IEasing for ManagedEasing {
    fn ease(&self, progress: f64) -> f64 {
        // SAFETY: .NET gave the function and the handle, which it keeps as long as the animation.
        CALLS.with(Cell::get).map_or(progress, |calls| unsafe { (calls.ease)(self.0 as *mut c_void, progress) })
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

/// The easing of .NET with a weak handle.
pub(crate) fn own_easing(handle: &str) -> Option<Easing> {
    Some(Easing::new(ManagedEasing(handle.parse().ok()?)))
}

/// The same object at every step.
struct Held(ManagedObject);

impl InterpolatingAnimator for Held {
    type Value = ManagedObject;

    fn interpolate(&self, _: f64, _: &ManagedObject, _: &ManagedObject) -> ManagedObject {
        self.0.clone()
    }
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
            Animation::set_animator(&setter, Rc::new(Held(own)));
            setters.add(setter);
        }
    })
}

fn tell_ended(number: i64) {
    if let Some(calls) = CALLS.with(Cell::get) {
        // SAFETY: .NET gave the function, which takes a number.
        unsafe { (calls.ended)(number) };
    }
}

/// Runs an animation on an object. .NET is told the end, which may come before this returns. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_animation_run(animation: FerroHandle, target: FerroHandle, number: i64) -> FerroStatus {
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
        let (calls, (data, _)) = (CALLS.with(Cell::get)?, managed_of(control.upcast())?);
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
