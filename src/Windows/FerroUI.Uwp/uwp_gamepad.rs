//! Opt-in analog input on the UI thread, alongside CoreWindow key input.
//! A render task samples during frame ticks. An idle dispatcher timer
//! detects new input even once the render loop has gone to sleep.

use crate::framework_view;
use crate::interop::delegates::gamepad_event_handler;
use crate::interop::win_rt::{factory, AgileComPtr};
use crate::interop::{EventRegistrationToken, GamepadVibration, IGamepad, IGamepadStatics};
use crate::uwp_log;
use crate::{GamepadButtons, GamepadMotors, GamepadState};
use ferroui_base::reactive::Subscription;
use ferroui_base::rendering::{IRenderLoop, IRenderLoopTask};
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::{FerroLocator, LocatorExtensions};
use ferroui_microcom::{ComPtr, HResult};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const IDLE_INTERVAL: Duration = Duration::from_millis(80);
const INPUT_EPSILON: f64 = 0.005;
/// A failure that repeats is logged at most this often, so a broken pad or
/// motor cannot flood the log at the polling rate.
const WARN_INTERVAL: Duration = Duration::from_secs(10);

/// Rate-limits one kind of warning: the first failure is logged, then at
/// most one per [`WARN_INTERVAL`] with the count of the ones in between.
#[derive(Default)]
struct WarnLimiter {
    last: Option<Instant>,
    suppressed: u32,
    failing: bool,
}

impl WarnLimiter {
    fn fail(&mut self, now: Instant, message: impl FnOnce(u32) -> String) {
        self.failing = true;
        if self
            .last
            .is_some_and(|last| now.duration_since(last) < WARN_INTERVAL)
        {
            self.suppressed = self.suppressed.saturating_add(1);
            return;
        }
        uwp_log::warn(&message(self.suppressed));
        self.last = Some(now);
        self.suppressed = 0;
    }

    /// Returns whether the previous attempt had failed.
    fn succeed(&mut self) -> bool {
        std::mem::take(&mut self.failing)
    }
}

/// No thread-local controller state is carried in the Send + Sync render task.
struct PollTask;

impl IRenderLoopTask for PollTask {
    fn render(&self) -> bool {
        framework_view::poll_gamepads(true)
    }
}

#[derive(Default)]
struct PollRate {
    last: Option<Instant>,
    window: Option<(Instant, u32)>,
    hz: f64,
}

impl PollRate {
    fn record(&mut self, now: Instant) {
        self.last = Some(now);
        let (started, polls) = self.window.get_or_insert((now, 0));
        let elapsed = now.duration_since(*started);
        if elapsed >= Duration::from_secs(1) {
            self.hz = f64::from(*polls) / elapsed.as_secs_f64();
            *started = now;
            *polls = 0;
        }
        *polls += 1;
    }
}

/// The UI thread owns enumeration and subscriptions. WinRT hotplug delegates
/// only post a refresh, so they can run on any thread or inside a WinRT call.
pub(crate) struct GamepadSource {
    statics: ComPtr<IGamepadStatics>,
    added: EventRegistrationToken,
    removed: EventRegistrationToken,
    render_loop: Arc<dyn IRenderLoop>,
    frame_task: Arc<dyn IRenderLoopTask>,
    idle_timer: Rc<DispatcherTimer>,
    _idle_tick: Subscription,
    polling: Cell<bool>,
    pads: RefCell<Vec<AgileComPtr<IGamepad>>>,
    readings: RefCell<Vec<GamepadState>>,
    read_warnings: RefCell<Vec<WarnLimiter>>,
    vibration_warning: RefCell<WarnLimiter>,
    published: RefCell<Vec<GamepadState>>,
    rate: RefCell<PollRate>,
}

impl GamepadSource {
    pub(crate) fn new() -> Result<Self, HResult> {
        let render_loop = FerroLocator::current()
            .get_service::<Arc<dyn IRenderLoop>>()
            .ok_or(HResult::POINTER)?;
        let statics = factory::<IGamepadStatics>("Windows.Gaming.Input.Gamepad")?;
        let handler = gamepad_event_handler(|_, _| framework_view::queue_gamepad_refresh());
        let added = statics.add_gamepad_added(Some(&handler))?;
        let removed = match statics.add_gamepad_removed(Some(&handler)) {
            Ok(token) => token,
            Err(error) => {
                let _ = statics.remove_gamepad_added(added);
                return Err(error);
            }
        };
        let idle_timer = DispatcherTimer::with_interval(
            IDLE_INTERVAL,
            DispatcherPriority::BACKGROUND,
            &Dispatcher::ui_thread(),
        );
        let _idle_tick = idle_timer.tick(|_| {
            framework_view::poll_gamepads(false);
        });
        Ok(Self {
            statics,
            added,
            removed,
            render_loop: (*render_loop).clone(),
            frame_task: Arc::new(PollTask),
            idle_timer,
            _idle_tick,
            polling: Cell::new(false),
            pads: RefCell::new(Vec::new()),
            readings: RefCell::new(Vec::new()),
            read_warnings: RefCell::new(Vec::new()),
            vibration_warning: RefCell::new(WarnLimiter::default()),
            published: RefCell::new(Vec::new()),
            rate: RefCell::new(PollRate::default()),
        })
    }

    fn enumerate(&self) -> Result<Vec<AgileComPtr<IGamepad>>, HResult> {
        let view = self.statics.gamepads()?.ok_or(HResult::POINTER)?;
        (0..view.size()?)
            .map(|index| {
                let pad = view.get_at(index)?.ok_or(HResult::POINTER)?;
                // SAFETY: the WinRT Gamepad class has agile marshaling and
                // both threading models. The panic hook can zero its motors
                // even when another thread panicked.
                Ok(unsafe { AgileComPtr::new(pad) })
            })
            .collect()
    }

    /// Refreshes the index list as a unit, then schedules an initial sample.
    /// On hotplug, motors on the previous list are zeroed before indices
    /// can be reassigned. A duplicate event for the same list is harmless.
    pub(crate) fn refresh(&self) -> Result<usize, HResult> {
        let pads = self.enumerate()?;
        let count = pads.len();
        if self
            .pads
            .borrow()
            .iter()
            .map(AgileComPtr::get)
            .eq(pads.iter().map(AgileComPtr::get))
        {
            return Ok(count);
        }
        let before = self.pads.borrow().len();
        uwp_log::info(&format!("Gamepads: {before} → {count}"));
        self.pause();
        *self.pads.borrow_mut() = pads;
        if count != 0 {
            self.readings
                .borrow_mut()
                .resize(count, GamepadState::default());
            self.read_warnings
                .borrow_mut()
                .resize_with(count, WarnLimiter::default);
            self.polling.set(true);
            self.render_loop.add(self.frame_task.clone());
            self.render_loop.wakeup();
        }
        Ok(count)
    }

    pub(crate) fn pause(&self) {
        if self.polling.replace(false) {
            self.idle_timer.stop();
            self.render_loop.remove(&self.frame_task);
            stop_vibration();
            self.pads.borrow_mut().clear();
            self.readings.borrow_mut().clear();
            self.read_warnings.borrow_mut().clear();
            self.published.borrow_mut().clear();
            *self.rate.borrow_mut() = PollRate::default();
        }
    }

    /// Returns a snapshot only when input changed. The idle timer defers
    /// to recent frame ticks, and is disabled while input keeps them alive.
    ///
    /// While the controllers rest (the idle timer is enabled), frame ticks
    /// do not read them. The render loop runs this task on every tick,
    /// whoever asked for the frame: the once-a-second status text of an
    /// application, for example, costs a short burst of compositor ticks.
    /// Reading on those inflated an idle rate of 12.5 Hz to about 19 Hz on
    /// the console. Idle detection stays with the timer, so a resting
    /// controller costs 12.5 reads per second and no frames, and the rate
    /// counts reads of the controllers only.
    pub(crate) fn poll(&self, from_frame: bool) -> Option<Vec<GamepadState>> {
        if !self.polling.get() || (from_frame && self.idle_timer.is_enabled()) {
            return None;
        }
        let now = Instant::now();
        let mut rate = self.rate.borrow_mut();
        if !from_frame
            && rate.last.is_some_and(|last| {
                now.duration_since(last) < IDLE_INTERVAL - Duration::from_millis(15)
            })
        {
            return None;
        }
        rate.record(now);
        drop(rate);

        let pads = self.pads.borrow();
        let count = pads.len();
        let mut readings = self.readings.borrow_mut();
        let mut warnings = self.read_warnings.borrow_mut();
        for (index, ((pad, state), warning)) in pads
            .iter()
            .zip(readings.iter_mut())
            .zip(warnings.iter_mut())
            .enumerate()
        {
            state.index = index;
            state.count = count;
            let raw = match pad.get().get_current_reading() {
                Ok(raw) => {
                    if warning.succeed() {
                        uwp_log::info(&format!("Gamepad {index} reads again"));
                    }
                    raw
                }
                Err(error) => {
                    // The pad keeps its last state: say so rather than
                    // showing stale values silently.
                    warning.fail(now, |suppressed| {
                        format!(
                            "Reading gamepad {index} failed: {error}; keeping its last state \
                             ({suppressed} more failures since the last warning)"
                        )
                    });
                    continue;
                }
            };
            state.timestamp = raw.timestamp;
            state.buttons = GamepadButtons::from_bits_truncate(raw.buttons);
            state.left_stick = [
                bounded(raw.left_thumbstick_x, -1.0),
                bounded(raw.left_thumbstick_y, -1.0),
            ];
            state.right_stick = [
                bounded(raw.right_thumbstick_x, -1.0),
                bounded(raw.right_thumbstick_y, -1.0),
            ];
            state.left_trigger = bounded(raw.left_trigger, 0.0);
            state.right_trigger = bounded(raw.right_trigger, 0.0);
        }
        drop(warnings);
        let mut published = self.published.borrow_mut();
        let changed = published.len() != readings.len()
            || readings
                .iter()
                .zip(published.iter())
                .any(|(reading, previous)| reading.changed_since(previous, INPUT_EPSILON));
        self.idle_timer.set_is_enabled(!changed);
        if changed {
            if !from_frame {
                self.render_loop.wakeup();
            }
            published.clone_from(&readings);
            Some(readings.clone())
        } else {
            None
        }
    }

    pub(crate) fn reading_rate(&self) -> f64 {
        self.rate.borrow().hz
    }

    pub(crate) fn set_vibration(&self, index: usize, motors: GamepadMotors) -> Result<(), HResult> {
        let pads = self.pads.borrow();
        let pad = pads.get(index).ok_or(HResult::INVALIDARG)?;
        let motors = GamepadMotors {
            left_motor: bounded(motors.left_motor, 0.0),
            right_motor: bounded(motors.right_motor, 0.0),
            left_trigger: bounded(motors.left_trigger, 0.0),
            right_trigger: bounded(motors.right_trigger, 0.0),
        };
        let mut active = VIBRATING.lock().unwrap_or_else(PoisonError::into_inner);
        if active
            .get(&index)
            .map(|(_, level)| *level)
            .unwrap_or_default()
            == motors
        {
            return Ok(());
        }
        if let Err(error) = pad.get().set_vibration(to_vibration(motors)) {
            // The level is not recorded, so the next call retries: limit the
            // warnings, which could otherwise come once per frame.
            self.vibration_warning
                .borrow_mut()
                .fail(Instant::now(), |suppressed| {
                    format!(
                        "Setting the vibration of gamepad {index} failed: {error} \
                         ({suppressed} more failures since the last warning)"
                    )
                });
            return Err(error);
        }
        self.vibration_warning.borrow_mut().succeed();
        if motors == GamepadMotors::default() {
            active.remove(&index);
        } else {
            active.insert(index, (pad.clone(), motors));
        }
        Ok(())
    }
}

impl Drop for GamepadSource {
    fn drop(&mut self) {
        self.pause();
        if let Err(error) = self.statics.remove_gamepad_added(self.added) {
            uwp_log::warn(&format!("Unsubscribing GamepadAdded failed: {error}"));
        }
        if let Err(error) = self.statics.remove_gamepad_removed(self.removed) {
            uwp_log::warn(&format!("Unsubscribing GamepadRemoved failed: {error}"));
        }
    }
}

fn bounded(value: f64, min: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min, 1.0)
    } else {
        0.0
    }
}

fn to_vibration(motors: GamepadMotors) -> GamepadVibration {
    GamepadVibration {
        left_motor: motors.left_motor,
        right_motor: motors.right_motor,
        left_trigger: motors.left_trigger,
        right_trigger: motors.right_trigger,
    }
}

// Only output written by this host is recorded. There is one UWP view,
// and its controllers are agile. No application callbacks run under the
// lock, so the panic hook can zero motors without posting to a dispatcher.
type ActiveMotors = BTreeMap<usize, (AgileComPtr<IGamepad>, GamepadMotors)>;
static VIBRATING: Mutex<ActiveMotors> = Mutex::new(BTreeMap::new());

pub(crate) fn stop_vibration() {
    let mut active = VIBRATING.lock().unwrap_or_else(PoisonError::into_inner);
    for (_, (pad, _)) in std::mem::take(&mut *active) {
        let _ = pad
            .get()
            .set_vibration(to_vibration(GamepadMotors::default()));
    }
}
