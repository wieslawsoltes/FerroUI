//! Adaptive 30/60/120 Hz [`FramePacer`] and [`InputRateTracker`] with ProMotion keep-alive
//! and 1/4-interval phase-reset pacing discipline.

use crate::platform::ThermalState;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
use std::sync::OnceLock;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
use std::time::Instant;

/// Sliding window over which pointer/keyboard event rate is measured (100 ms).
pub const INPUT_RATE_WINDOW: Duration = Duration::from_millis(100);
/// Event-rate threshold above which interaction is classified as high-rate (> 60 events/s).
pub const HIGH_INPUT_RATE_HZ: f64 = 60.0;
/// Duration after active input during which ProMotion displays are kept at full refresh (1 s).
pub const PROMOTION_KEEP_ALIVE: Duration = Duration::from_secs(1);
/// Frame interval when capped to 60 Hz under serious thermal pressure (16,667 µs).
pub const INTERVAL_60_HZ: Duration = Duration::from_micros(16_667);
/// Frame interval when throttled to 30 Hz on unfocused windows or low-power/critical states (33,333 µs).
pub const INTERVAL_30_HZ: Duration = Duration::from_micros(33_333);
/// Frame interval for 120 Hz ProMotion presentation (8,333 µs).
pub const INTERVAL_120_HZ: Duration = Duration::from_micros(8_333);

/// Process-wide monotonic origin and lock-free timestamp of the most recent UI input event.
///
/// Updated on the UI thread in [`crate::input::InputManager::process_input`] with a single
/// relaxed atomic store so render/display-link threads observe active interaction for 1 s
/// ProMotion keep-alive without locking or service-locator lookups.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
static GLOBAL_INPUT_EPOCH: OnceLock<Instant> = OnceLock::new();
static LAST_GLOBAL_INPUT_NS: AtomicU64 = AtomicU64::new(0);

#[inline]
fn global_now_ns() -> u64 {
    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    {
        let origin = GLOBAL_INPUT_EPOCH.get_or_init(Instant::now);
        origin.elapsed().as_nanos().min(u64::MAX as u128) as u64
    }
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    {
        0
    }
}

/// Sliding-window tracker of user input cadence (`100 ms` window, `1 s` ProMotion keep-alive).
#[derive(Debug, Default)]
pub struct InputRateTracker {
    timestamps: VecDeque<Duration>,
    last_input: Option<Duration>,
}

impl InputRateTracker {
    /// Creates an empty tracker.
    pub fn new() -> Self {
        Self { timestamps: VecDeque::with_capacity(32), last_input: None }
    }

    /// Records a pointer, wheel, or keyboard input event at monotonic timestamp `now`.
    pub fn record_input(&mut self, now: Duration) {
        self.prune(now);
        self.timestamps.push_back(now);
        self.last_input = Some(now);
    }

    /// Drops samples older than [`INPUT_RATE_WINDOW`] relative to `now`.
    pub fn prune(&mut self, now: Duration) {
        let cutoff = now.saturating_sub(INPUT_RATE_WINDOW);
        while self.timestamps.front().is_some_and(|&ts| ts < cutoff) {
            self.timestamps.pop_front();
        }
    }

    /// Returns the measured input event rate in events/second over the trailing 100 ms window.
    pub fn events_per_second(&mut self, now: Duration) -> f64 {
        self.prune(now);
        self.timestamps.len() as f64 / INPUT_RATE_WINDOW.as_secs_f64()
    }

    /// Returns `true` if recent input exceeds [`HIGH_INPUT_RATE_HZ`] (> 60 events/s in 100 ms).
    pub fn is_high_rate(&mut self, now: Duration) -> bool {
        self.events_per_second(now) > HIGH_INPUT_RATE_HZ
    }

    /// Returns `true` if input occurred within the trailing [`PROMOTION_KEEP_ALIVE`] window (1 s).
    pub fn in_promotion_keep_alive(&self, now: Duration) -> bool {
        self.last_input.is_some_and(|last| now.saturating_sub(last) <= PROMOTION_KEEP_ALIVE)
    }
}

/// Adaptive 30 / 60 / 120 Hz frame pacer shared between the UI thread and render timer thread.
///
/// Pacing policy:
/// - **30 Hz (`33,333 µs`)** when the window is unfocused, OS Low Power Mode is enabled, or
///   thermal state is [`ThermalState::Critical`].
/// - **60 Hz (`16,667 µs`)** when thermal state is [`ThermalState::Serious`].
/// - **Full display refresh (up to 120 Hz / `8,333 µs`)** during nominal/fair operation, with
///   1-second ProMotion keep-alive following active user input.
/// - **Phase reset** when scheduling delay exceeds `interval / 4`, preventing burst catch-up frames.
pub struct FramePacer {
    display_fps: AtomicU32,
    thermal_state: AtomicU8,
    low_power_mode: AtomicBool,
    window_focused: AtomicBool,
    promotion_enabled: AtomicBool,
    use_global_input: AtomicBool,
    input_tracker: Mutex<InputRateTracker>,
}

impl FramePacer {
    /// Creates a new [`FramePacer`] targeting `display_fps` (clamped to `>= 1`).
    pub fn new(display_fps: u32) -> Self {
        let fps = display_fps.max(1);
        Self {
            display_fps: AtomicU32::new(fps),
            thermal_state: AtomicU8::new(ThermalState::Nominal as u8),
            low_power_mode: AtomicBool::new(false),
            window_focused: AtomicBool::new(true),
            promotion_enabled: AtomicBool::new(fps >= 120),
            use_global_input: AtomicBool::new(true),
            input_tracker: Mutex::new(InputRateTracker::new()),
        }
    }

    /// Records global UI input activity on the UI thread with minimal overhead (lock-free).
    #[inline]
    pub fn record_global_input_activity() {
        let now = global_now_ns().max(1);
        LAST_GLOBAL_INPUT_NS.store(now, Ordering::Relaxed);
    }

    /// Returns whether global UI input occurred within the trailing [`PROMOTION_KEEP_ALIVE`] window.
    #[inline]
    pub fn global_in_promotion_keep_alive() -> bool {
        let last = LAST_GLOBAL_INPUT_NS.load(Ordering::Relaxed);
        if last == 0 {
            return false;
        }
        let now = global_now_ns();
        now.saturating_sub(last) <= PROMOTION_KEEP_ALIVE.as_nanos() as u64
    }

    /// Sets the nominal display refresh rate (e.g. 60 or 120 Hz).
    #[inline]
    pub fn set_display_fps(&self, fps: u32) {
        let clamped = fps.max(1);
        self.display_fps.store(clamped, Ordering::Release);
        if clamped >= 120 {
            self.promotion_enabled.store(true, Ordering::Release);
        }
    }

    /// Returns the configured nominal display refresh rate.
    #[inline]
    pub fn display_fps(&self) -> u32 {
        self.display_fps.load(Ordering::Acquire)
    }

    /// Enables or disables 120 Hz ProMotion boost during active input keep-alive windows.
    #[inline]
    pub fn set_promotion_enabled(&self, enabled: bool) {
        self.promotion_enabled.store(enabled, Ordering::Release);
    }

    /// Controls whether this pacer observes process-wide input activity (disable in isolated tests).
    #[inline]
    pub fn set_use_global_input(&self, enabled: bool) {
        self.use_global_input.store(enabled, Ordering::Release);
    }

    /// Updates the current OS thermal pressure state.
    #[inline]
    pub fn set_thermal_state(&self, state: ThermalState) {
        self.thermal_state.store(state as u8, Ordering::Release);
    }

    /// Returns the current OS thermal pressure state.
    #[inline]
    pub fn thermal_state(&self) -> ThermalState {
        ThermalState::from_u8(self.thermal_state.load(Ordering::Acquire))
    }

    /// Updates whether OS Low Power / Energy Saver mode is enabled.
    #[inline]
    pub fn set_low_power_mode(&self, enabled: bool) {
        self.low_power_mode.store(enabled, Ordering::Release);
    }

    /// Returns whether OS Low Power / Energy Saver mode is enabled.
    #[inline]
    pub fn low_power_mode(&self) -> bool {
        self.low_power_mode.load(Ordering::Acquire)
    }

    /// Updates whether the hosted window is focused/active.
    #[inline]
    pub fn set_window_focused(&self, focused: bool) {
        self.window_focused.store(focused, Ordering::Release);
    }

    /// Returns whether the hosted window is focused/active.
    #[inline]
    pub fn window_focused(&self) -> bool {
        self.window_focused.load(Ordering::Acquire)
    }

    /// Records a timestamped input event on this pacer instance.
    pub fn record_input(&self, now: Duration) {
        self.input_tracker.lock().unwrap_or_else(PoisonError::into_inner).record_input(now);
    }

    /// Returns whether ProMotion keep-alive is currently active for `now`.
    pub fn in_promotion_keep_alive(&self, now: Duration) -> bool {
        if self.use_global_input.load(Ordering::Acquire) && Self::global_in_promotion_keep_alive() {
            return true;
        }
        self.input_tracker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .in_promotion_keep_alive(now)
    }

    /// Returns whether the trailing 100 ms input rate exceeds 60 events/s.
    pub fn is_high_rate_input(&self, now: Duration) -> bool {
        self.input_tracker.lock().unwrap_or_else(PoisonError::into_inner).is_high_rate(now)
    }

    /// Computes the target refresh rate in Hz at timestamp `now`.
    pub fn target_fps(&self, now: Duration) -> u32 {
        let base = self.display_fps.load(Ordering::Acquire).max(1);
        let thermal = self.thermal_state();
        let low_power = self.low_power_mode.load(Ordering::Acquire);
        let focused = self.window_focused.load(Ordering::Acquire);

        if !focused || low_power || thermal == ThermalState::Critical {
            return base.min(30);
        }
        if thermal == ThermalState::Serious {
            return base.min(60);
        }
        if self.promotion_enabled.load(Ordering::Acquire) && self.in_promotion_keep_alive(now) {
            return base.max(120);
        }
        base
    }

    /// Computes the target frame interval at timestamp `now`.
    pub fn target_interval(&self, now: Duration) -> Duration {
        match self.target_fps(now) {
            30 => INTERVAL_30_HZ,
            60 => INTERVAL_60_HZ,
            120 => INTERVAL_120_HZ,
            fps => Duration::from_secs_f64(1.0 / f64::from(fps.max(1))),
        }
    }

    /// Advances the pacing deadline following the 1/4-interval phase-reset rule.
    ///
    /// If the wake was interrupted out-of-turn or scheduling overshoot exceeds `interval / 4`,
    /// resets the pacing anchor to `now` so the timer never chases stale phases or emits burst
    /// catch-up frames.
    #[inline]
    pub fn advance_deadline(now: Duration, deadline: Duration, interval: Duration, interrupted: bool) -> Duration {
        let reset_threshold = interval / 4;
        if interrupted || now.saturating_sub(deadline) > reset_threshold {
            now
        } else {
            deadline
        }
    }

    /// Gates hardware display-link callbacks (e.g. `CVDisplayLink` / `CADisplayLink`) when
    /// thermal, low-power, or unfocused throttling requests a lower cadence than the physical
    /// display refresh rate.
    pub fn should_deliver_display_link_tick(&self, now: Duration, last_delivered: Option<Duration>) -> bool {
        let thermal = self.thermal_state();
        let throttled =
            !self.window_focused.load(Ordering::Acquire)
                || self.low_power_mode.load(Ordering::Acquire)
                || thermal >= ThermalState::Serious;
        if !throttled {
            return true;
        }
        let Some(last) = last_delivered else {
            return true;
        };
        let target = self.target_interval(now);
        // Allow 10% VSync phase tolerance so 60 Hz / 30 Hz dividers lock cleanly onto 120 Hz links.
        let min_elapsed = target.saturating_sub(target / 10);
        now.saturating_sub(last) >= min_elapsed
    }
}

impl Default for FramePacer {
    fn default() -> Self {
        Self::new(60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_rate_tracker_measures_100ms_window_and_1s_keep_alive() {
        let mut tracker = InputRateTracker::new();
        // 7 events inside 100 ms = 70 Hz (> 60 Hz threshold).
        for i in 0..7u64 {
            tracker.record_input(Duration::from_millis(100 + i * 10));
        }
        assert!(tracker.is_high_rate(Duration::from_millis(180)));
        assert!(tracker.in_promotion_keep_alive(Duration::from_millis(1100)));
        // Past 1 s after last input (160 ms + 1000 ms = 1160 ms): keep-alive expires.
        assert!(!tracker.in_promotion_keep_alive(Duration::from_millis(1200)));
        // Past 100 ms window: rate drops to 0.
        assert!(!tracker.is_high_rate(Duration::from_millis(300)));
    }

    #[test]
    fn frame_pacer_throttles_30_60_120_and_resets_quarter_interval_phase() {
        let pacer = FramePacer::new(60);
        pacer.set_use_global_input(false);
        pacer.set_promotion_enabled(true);

        // Idle nominal 60 Hz.
        assert_eq!(pacer.target_fps(Duration::from_millis(10)), 60);
        assert_eq!(pacer.target_interval(Duration::from_millis(10)), INTERVAL_60_HZ);

        // Active input activates 120 Hz ProMotion keep-alive for 1 second.
        pacer.record_input(Duration::from_millis(100));
        assert_eq!(pacer.target_fps(Duration::from_millis(500)), 120);
        assert_eq!(pacer.target_interval(Duration::from_millis(500)), INTERVAL_120_HZ);
        assert_eq!(pacer.target_fps(Duration::from_millis(1200)), 60);

        // Serious thermal pressure caps at 60 Hz even during input.
        pacer.record_input(Duration::from_millis(1250));
        pacer.set_thermal_state(ThermalState::Serious);
        assert_eq!(pacer.target_fps(Duration::from_millis(1300)), 60);
        assert_eq!(pacer.target_interval(Duration::from_millis(1300)), INTERVAL_60_HZ);

        // Critical thermal pressure, low-power mode, or unfocused window throttles to 30 Hz.
        pacer.set_thermal_state(ThermalState::Critical);
        assert_eq!(pacer.target_fps(Duration::from_millis(1300)), 30);
        assert_eq!(pacer.target_interval(Duration::from_millis(1300)), INTERVAL_30_HZ);

        pacer.set_thermal_state(ThermalState::Nominal);
        pacer.set_low_power_mode(true);
        assert_eq!(pacer.target_fps(Duration::from_millis(1300)), 30);

        pacer.set_low_power_mode(false);
        pacer.set_window_focused(false);
        assert_eq!(pacer.target_fps(Duration::from_millis(1300)), 30);

        // Phase reset on > 1/4 interval overshoot.
        let interval = Duration::from_millis(16);
        let deadline = Duration::from_millis(100);
        // Overshoot 2 ms <= 4 ms: keep exact deadline phase.
        assert_eq!(
            FramePacer::advance_deadline(Duration::from_millis(102), deadline, interval, false),
            deadline
        );
        // Overshoot 5 ms > 4 ms: reset phase to now.
        assert_eq!(
            FramePacer::advance_deadline(Duration::from_millis(105), deadline, interval, false),
            Duration::from_millis(105)
        );
    }

    #[test]
    fn display_link_gating_respects_thermal_and_unfocused_dividers() {
        let pacer = FramePacer::new(120);
        pacer.set_use_global_input(false);
        assert!(pacer.should_deliver_display_link_tick(Duration::from_millis(8), Some(Duration::ZERO)));

        pacer.set_thermal_state(ThermalState::Serious);
        // At 120 Hz link (8.3 ms), first intermediate tick is dropped for 60 Hz target (~16.67 ms).
        assert!(!pacer.should_deliver_display_link_tick(Duration::from_micros(8_333), Some(Duration::ZERO)));
        assert!(pacer.should_deliver_display_link_tick(Duration::from_micros(16_666), Some(Duration::ZERO)));

        pacer.set_window_focused(false);
        // Unfocused 30 Hz target (~33.33 ms): drops 16.67 ms tick, delivers 33.33 ms tick.
        assert!(!pacer.should_deliver_display_link_tick(Duration::from_micros(16_666), Some(Duration::ZERO)));
        assert!(pacer.should_deliver_display_link_tick(Duration::from_micros(33_333), Some(Duration::ZERO)));
    }
}
