//! Animations (docs/c-abi.md, section 36; #2078): key-frame animations of the properties of an
//! element, with easing, a duration, a delay, iterations, a direction and a fill, started, paused,
//! resumed, sought and stopped from another language, with a completion callback, and a clock the
//! language advances, for tests. Transitions are in `transitions.rs` and the animations of the
//! composition visual in `composition_animations.rs`, areas of their own.
//!
//! An animation is an object with a handle ([`AnimationObject`], a class of this crate): it keeps
//! its settings and its key frames by property ID, and becomes an animation of the framework (the
//! one of styles and markup) for the class of the element it starts on. Each start is a run with
//! a clock of its own, which pauses, resumes and seeks the run alone.

use crate::animation_values::seconds;
use crate::error::{status, status_or_value, Error, Result};
use crate::handles;
use crate::ids::{self, Property};
use crate::thread::{self, UiCell};
use crate::{
    FerroAnimationFn, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_NOT_FOUND,
    FERRO_NOT_SUPPORTED, FERRO_TYPE_MISMATCH,
};
use ferroui_base::animation::easings::Easing;
use ferroui_base::animation::{
    Animatable, Animation, Cue, FillMode, IClock, IGlobalClock, IterationCount, KeyFrame, PlayState, PlaybackBehavior,
    PlaybackDirection, SignedDuration,
};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::reactive::{IDisposable, IObservable, IObserver, LightweightSubject, Observable, ObservableError};
use ferroui_base::styling::Setter;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, BoxedValue, FerroLocator, FerroObject, FerroObjectImpl, FerroProperty,
    LocatorExtensions, Ref,
};
use std::cell::{Cell, RefCell};
use std::ffi::c_char;
use std::rc::Rc;

/// [`ferro_animation_set_timing`]: from the first key frame to the last.
pub const FERRO_DIRECTION_NORMAL: i32 = 0;
/// [`ferro_animation_set_timing`]: from the last key frame to the first.
pub const FERRO_DIRECTION_REVERSE: i32 = 1;
/// [`ferro_animation_set_timing`]: forward, then back, every other iteration.
pub const FERRO_DIRECTION_ALTERNATE: i32 = 2;
/// [`ferro_animation_set_timing`]: back, then forward.
pub const FERRO_DIRECTION_ALTERNATE_REVERSE: i32 = 3;

/// [`ferro_animation_set_timing`]: the values are the element's own before and after the run.
pub const FERRO_ANIMATION_FILL_NONE: i32 = 0;
/// [`ferro_animation_set_timing`]: the last values stay after the run.
pub const FERRO_ANIMATION_FILL_FORWARD: i32 = 1;
/// [`ferro_animation_set_timing`]: the first values apply during the delay.
pub const FERRO_ANIMATION_FILL_BACKWARD: i32 = 2;
/// [`ferro_animation_set_timing`]: both.
pub const FERRO_ANIMATION_FILL_BOTH: i32 = 3;

/// A value of a key frame.
#[derive(Clone)]
enum FrameValue {
    Number(f64),
    Text(String),
}

/// What an animation is made of.
struct Settings {
    duration: f64,
    delay: f64,
    iterations: u64,
    direction: PlaybackDirection,
    fill: FillMode,
    easing: Option<Easing>,
    speed: f64,
    /// The key frames: their cue (0 to 1), the property ID and the value.
    frames: Vec<(f64, i64, FrameValue)>,
}

/// An animation made through the ABI: an object, so that it has a handle.
#[repr(C)]
pub(crate) struct AnimationObject {
    base: FerroObject,
    settings: RefCell<Settings>,
}

ferro_class!(AnimationObject: FerroObject);
ferro_impl_classes!(AnimationObject: FerroObjectImpl);

fn animation_of(animation: FerroHandle) -> Result<Ref<AnimationObject>> {
    handles::get(animation)?
        .cast::<AnimationObject>()
        .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the object is not an animation"))
}

/// An animation of `duration` seconds without key frames, linear, once, forward, filling nothing:
/// its handle with one reference counted, or `0` (recorded). Key frames are added with
/// [`ferro_animation_key_frame`]. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_animation_create(duration: f64) -> FerroHandle {
    crate::error::guard(0, || {
        let made = (|| -> Result<FerroHandle> {
            thread::check()?;
            let duration = seconds(duration, "a duration")?;
            let settings = Settings {
                duration,
                delay: 0.0,
                iterations: 1,
                direction: PlaybackDirection::Normal,
                fill: FillMode::None,
                easing: None,
                speed: 1.0,
                frames: Vec::new(),
            };
            let object = instantiate(AnimationObject { base: FerroObject::construct(), settings: RefCell::new(settings) });
            handles::insert(object.upcast())
        })();
        made.unwrap_or_else(|error| {
            error.record();
            0
        })
    })
}

fn add_frame(animation: FerroHandle, cue: f64, property: i64, value: FrameValue) -> Result<()> {
    if !(0.0..=1.0).contains(&cue) {
        return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{cue} is not a cue from 0 to 1")));
    }
    if property <= 0 {
        return Err(Error::new(FERRO_INVALID_ARGUMENT, "a property ID is positive"));
    }
    let animation = animation_of(animation)?;
    animation.settings.borrow_mut().frames.push((cue, property, value));
    Ok(())
}

/// A key frame: at `cue` (from `0`, the start, to `1`, the end of an iteration) the property
/// `property` (an ID of `ferro_property_id`) is `value`, converted to its type as `ferro_set_f64`
/// converts. Frames between are interpolated with the easing. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_animation_key_frame(animation: FerroHandle, cue: f64, property: i64, value: f64) -> FerroStatus {
    status(|| {
        if !value.is_finite() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the value is a number"));
        }
        add_frame(animation, cue, property, FrameValue::Number(value))
    })
}

/// A key frame of a value written as text (UTF-8, `length` bytes, negative for NUL-terminated), as
/// `ferro_set_str` converts it: a colour (`#FF336699`), a thickness (`4,2`), a point. UI thread
/// only.
#[no_mangle]
pub unsafe extern "C" fn ferro_animation_key_frame_str(
    animation: FerroHandle,
    cue: f64,
    property: i64,
    text: *const c_char,
    length: i64,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` documents.
        let text = unsafe { crate::strings::borrowed(text, length) }?.to_owned();
        add_frame(animation, cue, property, FrameValue::Text(text))
    })
}

/// Sets the easing of an animation: the name of an easing of the framework (`LinearEasing`,
/// `CubicEaseOut`, `BounceEaseOut`, `ElasticEaseInOut`, `SpringEasing` ...) or the four control
/// points of a cubic Bezier spline (`0.25,0.1,0.25,1`); `NULL` or empty: linear. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_animation_set_easing(animation: FerroHandle, easing: *const c_char, length: i64) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` documents.
        let easing = unsafe { crate::animation_values::easing(easing, length) }?;
        animation_of(animation)?.settings.borrow_mut().easing = easing;
        Ok(())
    })
}

/// Sets the timing of an animation: a delay before the first iteration in seconds, the number of
/// iterations (`0`: until it is stopped), the direction (`FERRO_DIRECTION_*`), the fill
/// (`FERRO_ANIMATION_FILL_*`) and the speed (`1` normal, `2` twice as fast). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_animation_set_timing(
    animation: FerroHandle,
    delay: f64,
    iterations: i64,
    direction: i32,
    fill: i32,
    speed: f64,
) -> FerroStatus {
    status(|| {
        let delay = seconds(delay, "a delay")?;
        let iterations = u64::try_from(iterations)
            .map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "the number of iterations is not negative"))?;
        let direction = match direction {
            FERRO_DIRECTION_NORMAL => PlaybackDirection::Normal,
            FERRO_DIRECTION_REVERSE => PlaybackDirection::Reverse,
            FERRO_DIRECTION_ALTERNATE => PlaybackDirection::Alternate,
            FERRO_DIRECTION_ALTERNATE_REVERSE => PlaybackDirection::AlternateReverse,
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{direction} is not a direction"))),
        };
        let fill = match fill {
            FERRO_ANIMATION_FILL_NONE => FillMode::None,
            FERRO_ANIMATION_FILL_FORWARD => FillMode::Forward,
            FERRO_ANIMATION_FILL_BACKWARD => FillMode::Backward,
            FERRO_ANIMATION_FILL_BOTH => FillMode::Both,
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{fill} is not a fill"))),
        };
        if !(speed.is_finite() && speed > 0.0) {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the speed is a positive number"));
        }
        let animation = animation_of(animation)?;
        let mut settings = animation.settings.borrow_mut();
        settings.delay = delay;
        settings.iterations = iterations;
        settings.direction = direction;
        settings.fill = fill;
        settings.speed = speed;
        Ok(())
    })
}

// ---- clocks -----------------------------------------------------------------------------------

/// The clock a language advances ([`ferro_animation_clock_advance`]): for tests, and for a host
/// that renders frames at times of its own (the headless API, #2042).
struct ManualClock {
    subject: LightweightSubject<SignedDuration>,
    now: Cell<f64>,
}

impl IObservable<SignedDuration> for ManualClock {
    fn subscribe(&self, observer: Rc<dyn IObserver<SignedDuration>>) -> Rc<dyn IDisposable> {
        self.subject.subscribe(observer)
    }
}

impl IClock for ManualClock {
    fn play_state(&self) -> PlayState {
        PlayState::Run
    }

    fn set_play_state(&self, _value: PlayState) {}
}

impl IGlobalClock for ManualClock {}

/// The clock of one run: its time starts at zero on the first tick of its parent, stands still
/// while it is paused, and is moved by a seek.
struct RunClock {
    subject: LightweightSubject<SignedDuration>,
    state: Cell<PlayState>,
    /// The time of the run, in seconds.
    position: Cell<f64>,
    /// The last time of the parent, in seconds; `None` before its first tick.
    parent_time: Cell<Option<f64>>,
    parent: RefCell<Option<Rc<dyn IDisposable>>>,
}

struct ParentTick(std::rc::Weak<RunClock>);

impl IObserver<SignedDuration> for ParentTick {
    fn on_next(&self, value: SignedDuration) {
        if let Some(clock) = self.0.upgrade() {
            clock.tick(value.total_seconds());
        }
    }

    fn on_error(&self, _error: ObservableError) {}

    fn on_completed(&self) {}
}

impl RunClock {
    fn new(parent: &Rc<dyn IClock>) -> Rc<RunClock> {
        let clock = Rc::new(RunClock {
            subject: LightweightSubject::new(),
            state: Cell::new(PlayState::Run),
            position: Cell::new(0.0),
            parent_time: Cell::new(None),
            parent: RefCell::new(None),
        });
        let subscription = parent.subscribe(Rc::new(ParentTick(Rc::downgrade(&clock))));
        *clock.parent.borrow_mut() = Some(subscription);
        clock
    }

    fn tick(&self, time: f64) {
        let previous = self.parent_time.replace(Some(time));
        if self.state.get() != PlayState::Run {
            return;
        }
        if let Some(previous) = previous {
            self.position.set(self.position.get() + (time - previous).max(0.0));
        }
        self.subject.on_next(SignedDuration::from_seconds(self.position.get()));
    }

    fn seek(&self, position: f64) {
        self.position.set(position);
        self.subject.on_next(SignedDuration::from_seconds(position));
    }

    fn stop(&self) {
        self.state.set(PlayState::Stop);
        let parent = self.parent.borrow_mut().take();
        if let Some(parent) = parent {
            parent.dispose();
        }
    }
}

impl IObservable<SignedDuration> for RunClock {
    fn subscribe(&self, observer: Rc<dyn IObserver<SignedDuration>>) -> Rc<dyn IDisposable> {
        self.subject.subscribe(observer)
    }
}

impl IClock for RunClock {
    fn play_state(&self) -> PlayState {
        self.state.get()
    }

    fn set_play_state(&self, value: PlayState) {
        self.state.set(value)
    }
}

// ---- runs -------------------------------------------------------------------------------------

struct Run {
    clock: Rc<RunClock>,
    applied: Rc<dyn IDisposable>,
}

struct Runs {
    slots: Vec<(u32, Option<Run>)>,
    free: Vec<u32>,
    manual: Option<Rc<ManualClock>>,
    /// The clock of all elements before the manual one was, `None` while that is not.
    global: Option<Option<Rc<dyn IGlobalClock>>>,
}

static RUNS: UiCell<Runs> = UiCell::new(Runs { slots: Vec::new(), free: Vec::new(), manual: None, global: None });

fn split(token: i64) -> Option<(usize, u32)> {
    let token = u64::try_from(token).ok()?;
    let index = (token & 0xFFFF_FFFF) as usize;
    (index != 0).then(|| (index - 1, (token >> 32) as u32))
}

#[cold]
fn bad_run(run: i64) -> Error {
    Error::new(FERRO_NOT_FOUND, format!("the run {run:#x} ended or never started"))
}

/// The clock of a run: from the manual clock when it is on (`true`), else from the global clock.
fn parent_clock() -> Result<(Rc<dyn IClock>, bool)> {
    if let Some(manual) = RUNS.with(|runs| runs.manual.clone())? {
        return Ok((manual, true));
    }
    FerroLocator::current()
        .get_service::<dyn IGlobalClock>()
        .map(|clock| (clock as Rc<dyn IClock>, false))
        .ok_or_else(|| Error::new(FERRO_NOT_SUPPORTED, "no clock: animations need the platform of an application, or the manual clock"))
}

/// The value of a key frame for a property: converted to its type as the setters of the ABI do.
fn frame_value(property: &'static FerroProperty, value: &FrameValue) -> Result<BoxedValue> {
    let target = ferroui_base::type_names::value_type_of(property);
    let boxed: BoxedValue = match value {
        FrameValue::Number(number) => Rc::new(*number),
        FrameValue::Text(text) => crate::values::text_value(property.property_type(), text)?,
    };
    ValueTypes::try_convert(Some(&boxed), target).flatten().ok_or_else(|| {
        Error::new(
            FERRO_TYPE_MISMATCH,
            format!("the value cannot be given to the property {} of type {}", property.name(), property.property_type_name()),
        )
    })
}

/// The animation of the framework of an animation of the ABI, for the class of `target`.
/// On the manual clock the animation plays whether the element is visible or not: the time is the
/// test's or the host's, not the one of the frames of a window.
fn build(animation: &AnimationObject, target: &FerroObject, manual: bool) -> Result<Ref<Animation>> {
    let settings = animation.settings.borrow();
    if settings.frames.is_empty() {
        return Err(Error::new(FERRO_INVALID_STATE, "the animation has no key frames"));
    }
    let built = Animation::new();
    built.set_duration(SignedDuration::from_seconds(settings.duration));
    built.set_delay(SignedDuration::from_seconds(settings.delay));
    built.set_iteration_count(if settings.iterations == 0 {
        IterationCount::INFINITE
    } else {
        IterationCount::new(settings.iterations)
    });
    built.set_playback_direction(settings.direction);
    built.set_fill_mode(settings.fill);
    built.set_speed_ratio(settings.speed);
    if manual {
        built.set_playback_behavior(PlaybackBehavior::Always);
    }
    if let Some(easing) = &settings.easing {
        built.set_easing(easing.clone());
    }
    let mut cues: Vec<f64> = settings.frames.iter().map(|(cue, _, _)| *cue).collect();
    cues.sort_by(f64::total_cmp);
    cues.dedup();
    for cue in cues {
        let frame = KeyFrame::new();
        frame.set_cue(Cue::new(cue));
        for (_, property, value) in settings.frames.iter().filter(|(at, _, _)| *at == cue) {
            let Property::Registered(property) = ids::property(target.get_type(), *property)? else {
                return Err(Error::new(FERRO_NOT_SUPPORTED, "only a registered property is animated"));
            };
            frame.setters().add(Setter::new_untyped(property, frame_value(property, value)?) as _);
        }
        built.children().add(frame);
    }
    Ok(built)
}

/// Starts an animation on the element `target`: a positive run ID for
/// [`ferro_animation_pause`], [`ferro_animation_resume`], [`ferro_animation_seek`] and
/// [`ferro_animation_stop`], or a negative status. `on_complete` (`NULL` for none) is called with
/// `token` and the run when the animation ends by itself; the run is gone then. The animation can
/// be changed and started again; a run keeps what it was started with. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_animation_start(
    animation: FerroHandle,
    target: FerroHandle,
    on_complete: FerroAnimationFn,
    token: i64,
) -> i64 {
    status_or_value(|| {
        let animation = animation_of(animation)?;
        let target = handles::get(target)?;
        let animatable = target
            .cast::<Animatable>()
            .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the target cannot be animated"))?;
        let (parent, manual) = parent_clock()?;
        let built = build(&animation, &target, manual)?;
        let clock = RunClock::new(&parent);
        let id = RUNS.with(|runs| {
            let index = match runs.free.pop() {
                Some(index) => index as usize,
                None => {
                    runs.slots.push((1, None));
                    runs.slots.len() - 1
                }
            };
            (index, (i64::from(runs.slots[index].0) << 32) | (index as i64 + 1))
        })?;
        let completed: Rc<dyn Fn()> = Rc::new(move || {
            let ended = RUNS
                .with(|runs| take(runs, id.1))
                .ok()
                .flatten();
            if let Some(ended) = ended {
                ended.clock.stop();
                if let Some(on_complete) = on_complete {
                    // SAFETY: the language gave a function of the signature.
                    let _ = crate::error::guard(0, || unsafe { on_complete(token, id.1) });
                }
            }
        });
        let applied = built
            .try_apply(&animatable, Some(clock.clone() as Rc<dyn IClock>), Observable::return_(true), Some(completed), true)
            .map_err(|error| Error::new(crate::FERRO_INVALID_VALUE, format!("the animation does not apply: {error:?}")))?;
        RUNS.with(|runs| runs.slots[id.0].1 = Some(Run { clock, applied }))?;
        Ok(id.1)
    })
}

/// Takes the run of `run` out of the table.
fn take(runs: &mut Runs, run: i64) -> Option<Run> {
    let (index, generation) = split(run)?;
    let (known, slot) = runs.slots.get_mut(index)?;
    if *known != generation {
        return None;
    }
    let taken = slot.take()?;
    *known = known.wrapping_add(1).max(1);
    runs.free.push(index as u32);
    Some(taken)
}

fn with_run<R>(run: i64, act: impl FnOnce(&Run) -> R) -> Result<R> {
    RUNS.with(|runs| {
        let (index, generation) = split(run)?;
        let (known, slot) = runs.slots.get(index)?;
        (*known == generation).then_some(())?;
        slot.as_ref().map(act)
    })?
    .ok_or_else(|| bad_run(run))
}

/// Pauses a run: its time stands still until [`ferro_animation_resume`]. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_animation_pause(run: i64) -> FerroStatus {
    status(|| with_run(run, |run| run.clock.set_play_state(PlayState::Pause)))
}

/// Resumes a paused run. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_animation_resume(run: i64) -> FerroStatus {
    status(|| with_run(run, |run| run.clock.set_play_state(PlayState::Run)))
}

/// Moves a run to `position` seconds from its start (the delay included); the values of that time
/// apply at once, also while it is paused. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_animation_seek(run: i64, position: f64) -> FerroStatus {
    status(|| {
        let position = seconds(position, "a position")?;
        let clock = with_run(run, |run| run.clock.clone())?;
        // Out of the table: the values a seek applies may run code of the language.
        clock.seek(position);
        Ok(())
    })
}

/// Stops a run: it is removed, the element has its own values again (whatever the fill), and its
/// completion callback is not called. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_animation_stop(run: i64) -> FerroStatus {
    status(|| {
        let stopped = RUNS.with(|runs| take(runs, run))?.ok_or_else(|| bad_run(run))?;
        stopped.clock.stop();
        stopped.applied.dispose();
        Ok(())
    })
}

/// Turns the manual clock on (`true`) or off: runs started while it is on follow the time the
/// language gives with [`ferro_animation_clock_advance`] instead of the frames of the platform (for
/// tests, and for a host that renders at times of its own). Runs keep the clock they started with.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_animation_clock_manual(enabled: bool) -> FerroStatus {
    status(|| {
        RUNS.with(|runs| {
            runs.manual = enabled.then(|| {
                runs.manual.clone().unwrap_or_else(|| {
                    Rc::new(ManualClock { subject: LightweightSubject::new(), now: Cell::new(0.0) })
                })
            });
        })
    })
}

/// Advances the manual clock by `seconds` and ticks every run on it, which apply their values of
/// the new time. [`FERRO_INVALID_STATE`] while the manual clock is off. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_animation_clock_advance(seconds: f64) -> FerroStatus {
    status(|| {
        let seconds = self::seconds(seconds, "a step")?;
        let manual = RUNS
            .with(|runs| runs.manual.clone())?
            .ok_or_else(|| Error::new(FERRO_INVALID_STATE, "the manual clock is off"))?;
        manual.now.set(manual.now.get() + seconds);
        // Out of the table: a tick applies values and may complete runs.
        manual.subject.on_next(SignedDuration::from_seconds(manual.now.get()));
        Ok(())
    })
}

/// Makes the manual clock the global one (`attach`), or gives that back to what had it before.
fn attach_to_all(attach: bool) -> Result<()> {
    let clock = RUNS.with(|runs| -> Result<Option<Option<Rc<dyn IGlobalClock>>>> {
        if !attach {
            return Ok(runs.global.take());
        }
        let manual = runs.manual.clone().ok_or_else(|| Error::new(FERRO_INVALID_STATE, "the manual clock is off"))?;
        runs.global.get_or_insert_with(|| FerroLocator::current().get_service::<dyn IGlobalClock>());
        Ok(Some(Some(manual as Rc<dyn IGlobalClock>)))
    })??;
    if let Some(clock) = clock {
        FerroLocator::current_mutable().bind::<dyn IGlobalClock>().to_func(move || clock.clone());
    }
    Ok(())
}

/// Makes the manual clock the clock of an element and its descendants (`attach`), or gives them
/// their own again: their transitions and the animations of their styles follow it too. The object
/// 0 stands for all elements that have no clock of their own. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_animation_clock_attach(object: FerroHandle, attach: bool) -> FerroStatus {
    status(|| {
        if object == 0 {
            return attach_to_all(attach);
        }
        let object = handles::get(object)?;
        let animatable = object
            .cast::<Animatable>()
            .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the object cannot be animated"))?;
        if !attach {
            animatable.set_clock(None);
            return Ok(());
        }
        let manual = RUNS
            .with(|runs| runs.manual.clone())?
            .ok_or_else(|| Error::new(FERRO_INVALID_STATE, "the manual clock is off"))?;
        animatable.set_clock(Some(manual as Rc<dyn IClock>));
        Ok(())
    })
}
