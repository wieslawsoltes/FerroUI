//! The animations of .NET. FerroUI runs them: an `Animation` of .NET gives its time and its key frames to the one FerroUI has for
//! it, when that starts on an object, and .NET is called at the end. An animator or an easing an application writes is asked for each step.

use crate::managed::managed_of;
use crate::managed_binding::BoundValues;
use crate::managed_media::{easing_of, slice};
use crate::managed_object::{Form, ManagedObject};
use crate::managed_styles::SetterForm;
use crate::slots::{animator, take};
use crate::store::call;
use crate::values::opaque_value;
use ferroui_base::animation::easings::{Easing, IEasing, SharedEasing};
use ferroui_base::animation::{
    Animatable, Animation, AnimationTask, Cue, FillMode, IAnimation, IAnimationSetter, IClock, InterpolatingAnimator, IterationCount, KeyFrame, KeySpline, PlaybackBehavior, PlaybackDirection,
    SignedDuration,
};
use ferroui_base::reactive::{Disposable, IDisposable, IObservable};
use ferroui_base::styling::{Setter, SetterValue};
use ferroui_base::threading::CancellationToken;
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, Ref, Upcast};
use ferroui_capi::{object_of, property_of, value_of_object, value_of_text, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_TYPE_MISMATCH};
use ferroui_capi_base::opaque;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;

/// What .NET does for its animations.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AnimationCalls {
    /// Gives an animation its key frames for an object it starts on, with [`ferro_avalonia_animation_set`]: the handle of the animation, 0
    /// when that failed.
    pub prepare: unsafe extern "C" fn(*const Form, *mut c_void) -> u64,
    /// A step of an animator of an application between two values of a property, by its number: 0 when that failed.
    pub step: unsafe extern "C" fn(*const Form, i32, f64, *const c_void, *const c_void, *mut c_void) -> u8,
    /// The value of an easing of an application, by its weak handle.
    pub ease: unsafe extern "C" fn(*mut c_void, f64) -> f64,
    /// A run ended, by its number: with the text of an error, or by itself.
    pub ended: unsafe extern "C" fn(i64, *const u8, i64),
}

/// The time of an animation: spans are ticks of 100 nanoseconds.
#[repr(C)]
pub struct AnimationTime {
    pub duration: i64,
    pub delay: i64,
    pub between: i64,
    pub iterations: u64,
    pub is_endless: i32,
    pub direction: i32,
    pub behavior: i32,
    pub fill: i32,
    pub speed: f64,
}

/// A key frame: at a part of the duration, or with `is_time` at `ticks`; the points of its curve, where it has one; and how many of the
/// setters, which are in a row for all frames, are its own.
#[repr(C)]
pub struct AnimationFrame {
    pub cue: f64,
    pub ticks: i64,
    pub is_time: i32,
    pub has_spline: i32,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub count: i64,
}

/// A setter of a key frame, with the animator of .NET for it, where it has one. As a [`SetterForm`] it has a value or a binding for a
/// property both sides have, and for the property of FerroUI beside one of .NET, whose ID is `second`, what it stands for: with 5 for
/// `what` the handle `value`, with 6 the text at `value` with `third` bytes. That of .NET, where it is in the store, has the object
/// `animator` as long as the other is animated: .NET reads the value of FerroUI in its place.
#[repr(C)]
pub struct FrameSetter {
    pub setter: SetterForm,
    pub animator: Form,
    pub has_animator: i64,
}

ferroui_base::ferro_thread_local! {
    static CALLS: Cell<Option<AnimationCalls>> = const { Cell::new(None) };
    /// The runs .NET waits for.
    static RUNS: RefCell<HashMap<i64, CancellationToken>> = RefCell::new(HashMap::new());
}

/// Sets what .NET does for its animations. Once, before the first animation. UI thread only.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_animation_calls(calls: *const AnimationCalls) {
    // SAFETY: the caller's.
    CALLS.with(|slot| slot.set(Some(unsafe { *calls })));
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
/// The setter is one of .NET, and `texts` has the texts of the setters.
unsafe fn setter_of(given: &SetterForm, target: &Ref<FerroObject>, texts: &[u8]) -> Option<(&'static FerroProperty, SetterValue)> {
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
        let text = texts.get(given.value as usize..(given.value + given.third) as usize)?;
        value_of_text(property, std::str::from_utf8(text).ok()?)?
    } else if opaque::is_opaque(given.value) {
        opaque_value(property.property_type(), given.value)?
    } else {
        value_of_object(property, given.value)?
    };
    Some((property, SetterValue::Value(value)))
}

/// Gives an animation its time, its curve by its name, and its key frames, for an object it starts on. UI thread only.
///
/// # Safety
/// `frames` and `setters` have as many items as said, `easing` and `texts` as many bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_animation_set(
    animation: FerroHandle,
    target: FerroHandle,
    time: *const AnimationTime,
    easing: *const u8,
    easing_length: i64,
    frames: *const AnimationFrame,
    frame_count: i64,
    setters: *const FrameSetter,
    setter_count: i64,
    texts: *const u8,
    texts_length: i64,
) -> FerroStatus {
    let (Some(animation), Some(target)) = (object_of(animation).and_then(|object| object.cast::<Animation>()), object_of(target)) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: the caller's.
    let (time, easing, frames, mut setters, texts) =
        unsafe { (&*time, slice(easing, easing_length), slice(frames, frame_count), slice(setters, setter_count), slice(texts, texts_length)) };
    call(|| {
        animation.set_duration(SignedDuration::from_ticks(time.duration));
        animation.set_delay(SignedDuration::from_ticks(time.delay));
        animation.set_delay_between_iterations(SignedDuration::from_ticks(time.between));
        animation.set_iteration_count(if time.is_endless != 0 { IterationCount::INFINITE } else { IterationCount::new(time.iterations) });
        animation.set_playback_direction(match time.direction {
            1 => PlaybackDirection::Reverse,
            2 => PlaybackDirection::Alternate,
            3 => PlaybackDirection::AlternateReverse,
            _ => PlaybackDirection::Normal,
        });
        animation.set_playback_behavior(match time.behavior {
            1 => PlaybackBehavior::Always,
            2 => PlaybackBehavior::OnlyIfVisible,
            _ => PlaybackBehavior::Auto,
        });
        animation.set_fill_mode(match time.fill {
            1 => FillMode::Forward,
            2 => FillMode::Backward,
            3 => FillMode::Both,
            _ => FillMode::None,
        });
        animation.set_speed_ratio(time.speed);
        animation.set_easing(std::str::from_utf8(easing).ok().and_then(easing_of).unwrap_or_default());
        let children = animation.children();
        children.clear();
        for given in frames {
            let frame = KeyFrame::new();
            if given.is_time != 0 {
                frame.set_key_time(SignedDuration::from_ticks(given.ticks));
            } else {
                frame.set_cue(Cue::new(given.cue));
            }
            if given.has_spline != 0 {
                frame.set_key_spline(Some(KeySpline::with_points(given.x1, given.y1, given.x2, given.y2)));
            }
            let (own, rest) = setters.split_at(given.count as usize);
            setters = rest;
            for given in own {
                let mut custom = (given.has_animator != 0).then(|| ManagedObject::new(given.animator));
                let is_beside = given.setter.what >= 5;
                // SAFETY: the caller's.
                let (property, value) = unsafe { setter_of(&given.setter, &target, texts) }.expect("The value of a key frame is none of its property.");
                let setter: Rc<dyn IAnimationSetter> = Setter::with_value(property, value);
                // SAFETY: the caller's.
                let beside = unsafe { given.setter.property.as_ref::<'static>() }.filter(|_| is_beside).zip(if is_beside { custom.take() } else { None });
                if let Some(custom) = custom {
                    let custom = animator(property, given.setter.kind, custom).expect("The property has no values an animator of .NET takes.");
                    Animation::set_animator(&setter, custom);
                }
                frame.setters().add(setter);
                if let Some((property, held)) = beside {
                    // After the other one: .NET reads that when it is told of this.
                    let setter: Rc<dyn IAnimationSetter> = Setter::with_value(property, SetterValue::Value(Rc::new(held.clone())));
                    Animation::set_animator(&setter, Rc::new(Held(held)));
                    frame.setters().add(setter);
                }
            }
            children.add(frame);
        }
    })
}

/// Runs an animation on an object. .NET is told the end, which may come before this returns. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_animation_run(animation: FerroHandle, target: FerroHandle, number: i64) -> FerroStatus {
    let (Some(animation), Some(target)) = (object_of(animation).and_then(|object| object.cast::<Animation>()), object_of(target)) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(target) = target.cast::<Animatable>() else {
        return FERRO_TYPE_MISMATCH;
    };
    call(|| {
        let task: AnimationTask = animation.run_async(&target, started(number));
        let known = task.clone();
        task.on_completed(move || ended(number, &known.result().and_then(Result::err).map(|error| error.0).unwrap_or_default()));
    })
}

/// The token of a run .NET knows by a number, which [`ferro_avalonia_animation_cancel`] cancels.
pub(crate) fn started(number: i64) -> CancellationToken {
    let token = CancellationToken::new();
    RUNS.with(|runs| runs.borrow_mut().insert(number, token.clone()));
    token
}

/// Tells .NET the end of a run, with the text of an error or an empty one.
pub(crate) fn ended(number: i64, error: &str) {
    drop(RUNS.with(|runs| runs.borrow_mut().remove(&number)));
    if let Some(calls) = CALLS.with(Cell::get) {
        // SAFETY: .NET gave the function; the text lives through the call.
        unsafe { (calls.ended)(number, error.as_ptr(), error.len() as i64) };
    }
}

/// Ends a run before its time. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_animation_cancel(number: i64) {
    let token = RUNS.with(|runs| runs.borrow().get(&number).cloned());
    if let Some(token) = token {
        call(|| token.cancel());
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
