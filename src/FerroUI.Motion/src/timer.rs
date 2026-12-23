//! Playback timing model, inherited/overridden parameter wrapper, and synchronized `MotionTimer`.

use crate::eases::MotionEase;
use crate::random::RandomSpec;
use crate::scroll::ScrollTrigger;
use crate::stagger::StaggerSpec;
use crate::value::CompositionMode;
use serde::{Deserialize, Serialize};

/// Distinguishes inherited/default parameters (dimmed in inspector) from local overrides.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum ParamValue<T> {
    #[default]
    Inherited,
    Override(T),
}

impl<T> ParamValue<T> {
    pub fn is_inherited(&self) -> bool {
        matches!(self, Self::Inherited)
    }

    pub fn is_override(&self) -> bool {
        matches!(self, Self::Override(_))
    }

    pub fn as_override(&self) -> Option<&T> {
        match self {
            Self::Override(v) => Some(v),
            Self::Inherited => None,
        }
    }

    pub fn resolve<'a>(&'a self, fallback: &'a T) -> &'a T {
        match self {
            Self::Override(v) => v,
            Self::Inherited => fallback,
        }
    }
}

/// Scalar timing value that can be fixed, randomized, or staggered across targets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TimingValue {
    Number(f64),
    Random(RandomSpec),
    Stagger(StaggerSpec),
}

impl Default for TimingValue {
    fn default() -> Self {
        Self::Number(0.0)
    }
}

impl TimingValue {
    pub fn evaluate(&self, target_index: usize, total_targets: usize) -> f64 {
        match self {
            Self::Number(v) => v.max(0.0),
            Self::Random(r) => r.sample_for_target(target_index).max(0.0),
            Self::Stagger(s) => s.evaluate(target_index, total_targets).max(0.0),
        }
    }

    pub fn nominal_ms(&self) -> f64 {
        match self {
            Self::Number(v) => *v,
            Self::Random(r) => 0.5 * (r.min + r.max),
            Self::Stagger(s) => s.start,
        }
    }
}

/// Loop repetition specification (`0` = play once, `Count(n)` = n additional repeats, `Infinite`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LoopSpec {
    #[default]
    Once,
    Count(u32),
    Infinite,
}

impl LoopSpec {
    pub fn is_infinite(&self) -> bool {
        matches!(self, Self::Infinite)
    }

    pub fn total_iterations(&self) -> Option<u32> {
        match self {
            Self::Once => Some(1),
            Self::Count(extra) => Some(extra.saturating_add(1)),
            Self::Infinite => None,
        }
    }
}

/// Autoplay trigger behavior for animations and timelines.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum AutoplayMode {
    #[default]
    True,
    False,
    OnScroll(ScrollTrigger),
}

/// Shared default parameters inherited by animations and timeline children.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotionDefaults {
    pub duration_ms: f64,
    pub delay_ms: f64,
    pub ease: MotionEase,
    pub loop_spec: LoopSpec,
    pub loop_delay_ms: f64,
    pub alternate: bool,
    pub muted: bool,
    pub reversed: bool,
    pub autoplay: AutoplayMode,
    pub playback_ease: Option<MotionEase>,
    pub playback_rate: f64,
    pub frame_rate: f64,
    pub composition: CompositionMode,
}

impl Default for MotionDefaults {
    fn default() -> Self {
        Self {
            duration_ms: 1000.0,
            delay_ms: 0.0,
            ease: MotionEase::default(),
            loop_spec: LoopSpec::Once,
            loop_delay_ms: 0.0,
            alternate: false,
            muted: false,
            reversed: false,
            autoplay: AutoplayMode::True,
            playback_ease: None,
            playback_rate: 1.0,
            frame_rate: 120.0,
            composition: CompositionMode::Replace,
        }
    }
}

/// Overridable playback parameter bag stored on animations and timeline entries.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlaybackParams {
    pub duration: ParamValue<TimingValue>,
    pub delay: ParamValue<TimingValue>,
    pub ease: ParamValue<MotionEase>,
    pub loop_spec: ParamValue<LoopSpec>,
    pub loop_delay_ms: ParamValue<f64>,
    pub alternate: ParamValue<bool>,
    pub muted: ParamValue<bool>,
    pub reversed: ParamValue<bool>,
    pub autoplay: ParamValue<AutoplayMode>,
    pub playback_ease: ParamValue<Option<MotionEase>>,
    pub playback_rate: ParamValue<f64>,
    pub frame_rate: ParamValue<f64>,
    pub composition: ParamValue<CompositionMode>,
}

/// Fully resolved concrete playback parameters (after inheritance).
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedPlaybackParams {
    pub duration_ms: f64,
    pub delay_ms: f64,
    pub ease: MotionEase,
    pub loop_spec: LoopSpec,
    pub loop_delay_ms: f64,
    pub alternate: bool,
    pub muted: bool,
    pub reversed: bool,
    pub autoplay: AutoplayMode,
    pub playback_ease: Option<MotionEase>,
    pub playback_rate: f64,
    pub frame_rate: f64,
    pub composition: CompositionMode,
}

impl PlaybackParams {
    pub fn resolve(
        &self,
        defaults: &MotionDefaults,
        target_index: usize,
        total_targets: usize,
    ) -> ResolvedPlaybackParams {
        let duration_ms = match &self.duration {
            ParamValue::Override(t) => t.evaluate(target_index, total_targets).max(1.0),
            ParamValue::Inherited => defaults.duration_ms.max(1.0),
        };
        let delay_ms = match &self.delay {
            ParamValue::Override(t) => t.evaluate(target_index, total_targets).max(0.0),
            ParamValue::Inherited => defaults.delay_ms.max(0.0),
        };
        ResolvedPlaybackParams {
            duration_ms,
            delay_ms,
            ease: self.ease.resolve(&defaults.ease).clone(),
            loop_spec: *self.loop_spec.resolve(&defaults.loop_spec),
            loop_delay_ms: (*self.loop_delay_ms.resolve(&defaults.loop_delay_ms)).max(0.0),
            alternate: *self.alternate.resolve(&defaults.alternate),
            muted: *self.muted.resolve(&defaults.muted),
            reversed: *self.reversed.resolve(&defaults.reversed),
            autoplay: self.autoplay.resolve(&defaults.autoplay).clone(),
            playback_ease: self.playback_ease.resolve(&defaults.playback_ease).clone(),
            playback_rate: (*self.playback_rate.resolve(&defaults.playback_rate)).clamp(-100.0, 100.0),
            frame_rate: (*self.frame_rate.resolve(&defaults.frame_rate)).clamp(1.0, 240.0),
            composition: *self.composition.resolve(&defaults.composition),
        }
    }
}

/// Evaluates normalized iteration progress `0.0..=1.0` at elapsed time `elapsed_ms`.
pub fn evaluate_iteration_progress(elapsed_ms: f64, params: &ResolvedPlaybackParams) -> (f64, u32, bool) {
    let duration = params.duration_ms.max(1.0);
    let delay = params.delay_ms.max(0.0);
    let loop_delay = params.loop_delay_ms.max(0.0);
    if elapsed_ms < delay {
        let initial = if params.reversed { 1.0 } else { 0.0 };
        return (initial, 0, false);
    }
    let active_t = elapsed_ms - delay;
    let cycle = duration + loop_delay;

    let (iteration, mut local_t, completed) = match params.loop_spec.total_iterations() {
        Some(total_iters) => {
            let total_span = duration + (total_iters.saturating_sub(1) as f64) * cycle;
            if active_t >= total_span {
                (total_iters.saturating_sub(1), duration, true)
            } else {
                let iter = (active_t / cycle).floor() as u32;
                let iter = iter.min(total_iters.saturating_sub(1));
                let rem = (active_t - iter as f64 * cycle).clamp(0.0, duration);
                (iter, rem, false)
            }
        }
        None => {
            let iter = (active_t / cycle).floor() as u32;
            let rem = (active_t - iter as f64 * cycle).clamp(0.0, duration);
            (iter, rem, false)
        }
    };

    // Optional frame-rate quantization
    if params.frame_rate < 240.0 && params.frame_rate > 0.0 {
        let frame_ms = 1000.0 / params.frame_rate;
        local_t = (local_t / frame_ms).floor() * frame_ms;
    }

    let mut progress = (local_t / duration).clamp(0.0, 1.0);
    let reverse_iter = params.reversed ^ (params.alternate && (iteration % 2 == 1));
    if reverse_iter {
        progress = 1.0 - progress;
    }
    if let Some(pb_ease) = &params.playback_ease {
        progress = pb_ease.eval(progress);
    }
    (progress, iteration, completed)
}

/// Playback state of a timer, animation, or timeline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlaybackState {
    #[default]
    Paused,
    Playing,
    Completed,
}

/// Synchronized standalone motion timer (alternative to ad-hoc wall-clock timers).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MotionTimer {
    pub id: String,
    pub params: PlaybackParams,
    pub current_time_ms: f64,
    pub state: PlaybackState,
    pub iteration: u32,
    pub clamp_range_ms: Option<(f64, f64)>,
}

impl MotionTimer {
    pub fn new(id: impl Into<String>, duration_ms: f64) -> Self {
        let params = PlaybackParams {
            duration: ParamValue::Override(TimingValue::Number(duration_ms.max(1.0))),
            ..PlaybackParams::default()
        };
        Self {
            id: id.into(),
            params,
            current_time_ms: 0.0,
            state: PlaybackState::Paused,
            iteration: 0,
            clamp_range_ms: None,
        }
    }

    pub fn play(&mut self) {
        self.state = PlaybackState::Playing;
    }

    pub fn pause(&mut self) {
        if self.state == PlaybackState::Playing {
            self.state = PlaybackState::Paused;
        }
    }

    pub fn restart(&mut self) {
        self.current_time_ms = self.clamp_range_ms.map_or(0.0, |(a, _)| a);
        self.iteration = 0;
        self.state = PlaybackState::Playing;
    }

    pub fn seek(&mut self, time_ms: f64) {
        let t = if let Some((a, b)) = self.clamp_range_ms {
            time_ms.clamp(a, b)
        } else {
            time_ms.max(0.0)
        };
        self.current_time_ms = t;
    }

    pub fn reverse(&mut self) {
        let current = match self.params.reversed {
            ParamValue::Override(v) => v,
            ParamValue::Inherited => false,
        };
        self.params.reversed = ParamValue::Override(!current);
    }

    pub fn stretch(&mut self, new_duration_ms: f64) {
        self.params.duration = ParamValue::Override(TimingValue::Number(new_duration_ms.max(1.0)));
    }

    /// Advances the timer by `dt_ms` and returns `(progress, iteration, completed)`.
    pub fn tick(&mut self, dt_ms: f64, defaults: &MotionDefaults) -> (f64, u32, bool) {
        let resolved = self.params.resolve(defaults, 0, 1);
        if self.state == PlaybackState::Playing {
            let scaled_dt = dt_ms * resolved.playback_rate;
            self.current_time_ms = (self.current_time_ms + scaled_dt).max(0.0);
            if let Some((start, end)) = self.clamp_range_ms {
                let span = (end - start).max(1.0);
                if self.current_time_ms >= end {
                    if resolved.loop_spec.is_infinite() || matches!(resolved.loop_spec, LoopSpec::Count(c) if c > 0) {
                        self.current_time_ms = start + ((self.current_time_ms - start) % span);
                    } else {
                        self.current_time_ms = end;
                        self.state = PlaybackState::Completed;
                    }
                } else if self.current_time_ms < start {
                    self.current_time_ms = start;
                }
            }
        }
        let (progress, iter, completed) = evaluate_iteration_progress(self.current_time_ms, &resolved);
        self.iteration = iter;
        if completed && self.clamp_range_ms.is_none() {
            self.state = PlaybackState::Completed;
        }
        (progress, iter, completed)
    }
}
