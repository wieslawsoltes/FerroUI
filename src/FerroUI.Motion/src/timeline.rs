//! Hierarchical `MotionTimeline` with labels, full time-position grammar, defaults
//! inheritance, muting, range clamping, stretching, and multi-track sampling.

use crate::animation::{default_base_for_property, MotionAnimation};
use crate::stagger::StaggerSpec;
use crate::timer::{
    evaluate_iteration_progress, MotionDefaults, ParamValue, PlaybackParams, PlaybackState,
    TimingValue,
};
use crate::value::{CompositionMode, MotionValue};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Timeline placement expression matching absolute, relative, label-anchored, and staggered positions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum TimePosition {
    /// Append sequentially right after the previous entry ends (`+=0`).
    #[default]
    Append,
    /// Absolute timestamp in milliseconds from timeline start.
    Absolute(f64),
    /// Relative offset forward from the previous entry's end (`+=N`).
    RelativeAdd(f64),
    /// Relative offset backward from the previous entry's end (`-=N`).
    RelativeSub(f64),
    /// Relative multiplicative factor of the previous entry's end (`*=N`).
    RelativeMul(f64),
    /// Start simultaneously with the previous entry's start (`<<`).
    PreviousStart,
    /// Start when the previous entry ends (`<`).
    PreviousEnd,
    /// Anchored to a named label with an optional millisecond offset (`Label`, `Label+=200`, `Label-=100`).
    Label { name: String, offset_ms: f64 },
    /// Staggered start offset across multiple children/targets.
    Stagger(StaggerSpec),
}

impl TimePosition {
    /// Parses shorthand timeline position syntax (`"500"`, `"+=200"`, `"-=150"`, `"<"`, `"<<"`,
    /// `"Cover"`, `"Cover+=250"`, `"Cover-=100"`).
    pub fn parse(expr: &str) -> Option<Self> {
        let s = expr.trim();
        if s.is_empty() {
            return Some(Self::Append);
        }
        if s == "<<" {
            return Some(Self::PreviousStart);
        }
        if s == "<" {
            return Some(Self::PreviousEnd);
        }
        if let Some(rest) = s.strip_prefix("+=") {
            return rest.trim().parse::<f64>().ok().map(Self::RelativeAdd);
        }
        if let Some(rest) = s.strip_prefix("-=") {
            return rest.trim().parse::<f64>().ok().map(Self::RelativeSub);
        }
        if let Some(rest) = s.strip_prefix("*=") {
            return rest.trim().parse::<f64>().ok().map(Self::RelativeMul);
        }
        let s_num = s.strip_suffix("ms").unwrap_or(s).trim();
        if let Ok(ms) = s_num.parse::<f64>() {
            return Some(Self::Absolute(ms.max(0.0)));
        }
        if let Some((name, rest)) = s.split_once("+=") {
            let offset = rest.trim().parse::<f64>().ok()?;
            return Some(Self::Label {
                name: name.trim().to_owned(),
                offset_ms: offset,
            });
        }
        if let Some((name, rest)) = s.split_once("-=") {
            let offset = rest.trim().parse::<f64>().ok()?;
            return Some(Self::Label {
                name: name.trim().to_owned(),
                offset_ms: -offset,
            });
        }
        Some(Self::Label {
            name: s.to_owned(),
            offset_ms: 0.0,
        })
    }

    pub fn display_text(&self) -> String {
        match self {
            Self::Append => "append".into(),
            Self::Absolute(ms) => format!("{ms:.0}ms"),
            Self::RelativeAdd(ms) => format!("+={ms:.0}"),
            Self::RelativeSub(ms) => format!("-={ms:.0}"),
            Self::RelativeMul(factor) => format!("*={factor:.2}"),
            Self::PreviousStart => "<<".into(),
            Self::PreviousEnd => "<".into(),
            Self::Label { name, offset_ms } if offset_ms.abs() < 1e-6 => name.clone(),
            Self::Label { name, offset_ms } if *offset_ms > 0.0 => format!("{name}+={offset_ms:.0}"),
            Self::Label { name, offset_ms } => format!("{name}-={:.0}", -offset_ms),
            Self::Stagger(_) => "stagger(...)".into(),
        }
    }
}

/// An entry in a `MotionTimeline`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "entry_kind")]
pub enum TimelineEntry {
    Animation {
        position: TimePosition,
        animation: Box<MotionAnimation>,
    },
    Label {
        id: String,
        position: TimePosition,
    },
    Callback {
        id: String,
        position: TimePosition,
    },
}

impl TimelineEntry {
    pub fn id(&self) -> &str {
        match self {
            Self::Animation { animation, .. } => &animation.id,
            Self::Label { id, .. } | Self::Callback { id, .. } => id,
        }
    }

    pub fn position(&self) -> &TimePosition {
        match self {
            Self::Animation { position, .. }
            | Self::Label { position, .. }
            | Self::Callback { position, .. } => position,
        }
    }

    pub fn position_mut(&mut self) -> &mut TimePosition {
        match self {
            Self::Animation { position, .. }
            | Self::Label { position, .. }
            | Self::Callback { position, .. } => position,
        }
    }
}

/// Resolved concrete time span for a timeline entry (used by both playback and UI layout).
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedEntrySpan {
    pub index: usize,
    pub id: String,
    pub is_label: bool,
    pub start_ms: f64,
    pub duration_ms: f64,
    pub end_ms: f64,
    pub color_rgb: u32,
    pub muted: bool,
}

/// Hierarchical multi-track motion timeline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotionTimeline {
    pub id: String,
    pub params: PlaybackParams,
    /// Defaults inherited by all child animations in this timeline.
    pub defaults: MotionDefaults,
    pub entries: Vec<TimelineEntry>,
    pub color_rgb: u32,
    /// Optional playback clamp range `(start_ms, end_ms)`.
    pub clamp_range_ms: Option<(f64, f64)>,
    #[serde(skip)]
    pub current_time_ms: f64,
    #[serde(skip)]
    pub state: PlaybackState,
}

impl MotionTimeline {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            params: PlaybackParams::default(),
            defaults: MotionDefaults::default(),
            entries: Vec::new(),
            color_rgb: 0x8F8C3B,
            clamp_range_ms: None,
            current_time_ms: 0.0,
            state: PlaybackState::Paused,
        }
    }

    pub fn with_defaults(mut self, defaults: MotionDefaults) -> Self {
        self.defaults = defaults;
        self
    }

    pub fn with_color(mut self, rgb: u32) -> Self {
        self.color_rgb = rgb;
        self
    }

    pub fn add_animation(&mut self, animation: MotionAnimation, position: TimePosition) -> &mut Self {
        self.entries.push(TimelineEntry::Animation {
            position,
            animation: Box::new(animation),
        });
        self
    }

    pub fn add_label(&mut self, id: impl Into<String>, position: TimePosition) -> &mut Self {
        self.entries.push(TimelineEntry::Label {
            id: id.into(),
            position,
        });
        self
    }

    pub fn add_callback(&mut self, id: impl Into<String>, position: TimePosition) -> &mut Self {
        self.entries.push(TimelineEntry::Callback {
            id: id.into(),
            position,
        });
        self
    }

    /// Renames a label and updates all `TimePosition::Label` references pointing to it.
    pub fn rename_label(&mut self, old_name: &str, new_name: &str) -> bool {
        let mut renamed = false;
        for entry in &mut self.entries {
            if let TimelineEntry::Label { id, .. } = entry {
                if id == old_name {
                    *id = new_name.to_owned();
                    renamed = true;
                }
            }
        }
        if renamed {
            for entry in &mut self.entries {
                if let TimePosition::Label { name, .. } = entry.position_mut() {
                    if name == old_name {
                        *name = new_name.to_owned();
                    }
                }
            }
        }
        renamed
    }

    /// Resolves every entry's concrete `(start_ms, end_ms)` span.
    pub fn resolve_spans(&self) -> Vec<ResolvedEntrySpan> {
        let mut labels: BTreeMap<String, f64> = BTreeMap::new();
        let mut spans = Vec::with_capacity(self.entries.len());
        let mut prev_start = 0.0_f64;
        let mut prev_end = 0.0_f64;

        for (index, entry) in self.entries.iter().enumerate() {
            let start_ms = match entry.position() {
                TimePosition::Append | TimePosition::PreviousEnd => prev_end,
                TimePosition::Absolute(ms) => ms.max(0.0),
                TimePosition::RelativeAdd(delta) => (prev_end + delta).max(0.0),
                TimePosition::RelativeSub(delta) => (prev_end - delta).max(0.0),
                TimePosition::RelativeMul(factor) => (prev_end * factor).max(0.0),
                TimePosition::PreviousStart => prev_start,
                TimePosition::Label { name, offset_ms } => {
                    (labels.get(name).copied().unwrap_or(prev_end) + offset_ms).max(0.0)
                }
                TimePosition::Stagger(spec) => spec.evaluate(index, self.entries.len()).max(0.0),
            };

            match entry {
                TimelineEntry::Label { id, .. } => {
                    labels.insert(id.clone(), start_ms);
                    spans.push(ResolvedEntrySpan {
                        index,
                        id: id.clone(),
                        is_label: true,
                        start_ms,
                        duration_ms: 0.0,
                        end_ms: start_ms,
                        color_rgb: 0xD4A843,
                        muted: false,
                    });
                }
                TimelineEntry::Callback { id, .. } => {
                    spans.push(ResolvedEntrySpan {
                        index,
                        id: id.clone(),
                        is_label: true,
                        start_ms,
                        duration_ms: 0.0,
                        end_ms: start_ms,
                        color_rgb: 0x62A8E5,
                        muted: false,
                    });
                }
                TimelineEntry::Animation { animation, .. } => {
                    let dur = animation.total_duration_ms(&self.defaults);
                    let end_ms = start_ms + dur;
                    let muted = *animation.params.muted.resolve(&self.defaults.muted);
                    spans.push(ResolvedEntrySpan {
                        index,
                        id: animation.id.clone(),
                        is_label: false,
                        start_ms,
                        duration_ms: dur,
                        end_ms,
                        color_rgb: animation.color_rgb,
                        muted,
                    });
                    prev_start = start_ms;
                    prev_end = end_ms;
                }
            }
        }
        spans
    }

    /// Total duration of the timeline in milliseconds.
    pub fn total_duration_ms(&self) -> f64 {
        self.resolve_spans()
            .iter()
            .map(|s| s.end_ms)
            .fold(0.0_f64, f64::max)
            .max(1.0)
    }

    /// Proportionally rescales every entry position and duration to fit `new_duration_ms`.
    pub fn stretch(&mut self, new_duration_ms: f64) {
        let current = self.total_duration_ms();
        if current <= 0.0 || !new_duration_ms.is_finite() || new_duration_ms < 1.0 {
            return;
        }
        let ratio = new_duration_ms / current;
        let spans = self.resolve_spans();
        for (entry, span) in self.entries.iter_mut().zip(spans.iter()) {
            *entry.position_mut() = TimePosition::Absolute((span.start_ms * ratio).round());
            if let TimelineEntry::Animation { animation, .. } = entry {
                let dur = (span.duration_ms * ratio).max(1.0).round();
                animation.params.duration = ParamValue::Override(TimingValue::Number(dur));
            }
        }
    }

    /// Moves a child entry to a new absolute start time in milliseconds.
    pub fn move_entry(&mut self, index: usize, new_start_ms: f64) -> bool {
        if let Some(entry) = self.entries.get_mut(index) {
            *entry.position_mut() = TimePosition::Absolute(new_start_ms.max(0.0));
            true
        } else {
            false
        }
    }

    /// Resizes a child animation's duration in milliseconds.
    pub fn resize_entry(&mut self, index: usize, new_duration_ms: f64) -> bool {
        if let Some(TimelineEntry::Animation { animation, .. }) = self.entries.get_mut(index) {
            animation.params.duration =
                ParamValue::Override(TimingValue::Number(new_duration_ms.max(10.0)));
            true
        } else {
            false
        }
    }

    /// Resizes a child animation from its left edge, shifting `start_ms` while preserving `end_ms`.
    pub fn resize_entry_left(&mut self, index: usize, new_start_ms: f64, fixed_end_ms: f64) -> bool {
        let clamped_start = new_start_ms.clamp(0.0, (fixed_end_ms - 10.0).max(0.0));
        let new_dur = (fixed_end_ms - clamped_start).max(10.0);
        if let Some(TimelineEntry::Animation { position, animation }) = self.entries.get_mut(index) {
            *position = TimePosition::Absolute(clamped_start);
            animation.params.duration = ParamValue::Override(TimingValue::Number(new_dur));
            true
        } else {
            false
        }
    }

    /// Removes an entry from the timeline by index.
    pub fn remove_entry(&mut self, index: usize) -> bool {
        if index < self.entries.len() {
            self.entries.remove(index);
            true
        } else {
            false
        }
    }

    /// Duplicates an entry in the timeline right after its current position.
    pub fn duplicate_entry(&mut self, index: usize) -> Option<usize> {
        let mut cloned = self.entries.get(index)?.clone();
        match &mut cloned {
            TimelineEntry::Animation { animation, .. } => {
                animation.id = format!("{} copy", animation.id);
            }
            TimelineEntry::Label { id, .. } | TimelineEntry::Callback { id, .. } => {
                *id = format!("{id} copy");
            }
        }
        let insert_idx = index + 1;
        self.entries.insert(insert_idx, cloned);
        Some(insert_idx)
    }

    /// Reverses the playback direction of this timeline.
    pub fn reverse(&mut self) {
        let cur = match self.params.reversed {
            ParamValue::Override(v) => v,
            ParamValue::Inherited => false,
        };
        self.params.reversed = ParamValue::Override(!cur);
    }

    /// Clamps playback to a specific child entry's resolved `[start_ms, end_ms]`.
    pub fn clamp_to_entry(&mut self, index: usize) -> Option<(f64, f64)> {
        let spans = self.resolve_spans();
        let span = spans.get(index)?;
        if span.duration_ms > 0.0 {
            let range = (span.start_ms, span.end_ms);
            self.clamp_range_ms = Some(range);
            Some(range)
        } else {
            None
        }
    }

    /// Evaluates all non-muted child animations at timeline timestamp `time_ms` into a caller-provided
    /// map buffer (eliminates per-frame map allocations during 60–120 fps playback).
    pub fn sample_into(
        &self,
        time_ms: f64,
        engine_defaults: &MotionDefaults,
        result: &mut BTreeMap<(String, String), MotionValue>,
    ) {
        result.clear();
        let mut root_params = self.params.clone();
        if root_params.duration.is_inherited() {
            root_params.duration =
                ParamValue::Override(TimingValue::Number(self.total_duration_ms()));
        }
        let resolved_root = root_params.resolve(engine_defaults, 0, 1);
        if resolved_root.muted {
            return;
        }
        let (root_progress, _, _) = evaluate_iteration_progress(time_ms, &resolved_root);
        let local_timeline_ms = root_progress * resolved_root.duration_ms;
        let spans = self.resolve_spans();
        let empty_base = BTreeMap::new();

        for (entry, span) in self.entries.iter().zip(spans.iter()) {
            let TimelineEntry::Animation { animation, .. } = entry else {
                continue;
            };
            if span.muted || local_timeline_ms < span.start_ms {
                continue;
            }
            let child_elapsed = local_timeline_ms - span.start_ms;
            let sampled = animation.sample_at(child_elapsed, &self.defaults, &empty_base, 0);
            for (prop, (val, mode)) in sampled {
                let key = (animation.selector.clone(), prop.clone());
                match mode {
                    CompositionMode::Blend => {
                        let base_val = result
                            .get(&key)
                            .cloned()
                            .unwrap_or_else(|| default_base_for_property(&prop));
                        let zero = default_base_for_property(&prop);
                        let delta = val.sub_base(&zero);
                        result.insert(key, base_val.add_delta(&delta));
                    }
                    CompositionMode::Replace | CompositionMode::None => {
                        result.insert(key, val);
                    }
                }
            }
        }
    }

    /// Evaluates all non-muted child animations at timeline timestamp `time_ms`,
    /// returning `(selector, property) -> MotionValue` with full `Replace`/`Blend` composition.
    pub fn sample_at(
        &self,
        time_ms: f64,
        engine_defaults: &MotionDefaults,
    ) -> BTreeMap<(String, String), MotionValue> {
        let mut result = BTreeMap::new();
        self.sample_into(time_ms, engine_defaults, &mut result);
        result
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
        self.state = PlaybackState::Playing;
    }

    pub fn seek(&mut self, time_ms: f64) {
        let max_t = self.total_duration_ms();
        self.current_time_ms = match self.clamp_range_ms {
            Some((a, b)) => time_ms.clamp(a, b),
            None => time_ms.clamp(0.0, max_t),
        };
    }

    /// Advances playback by `dt_ms` respecting playback rate, clamp brackets, and loop mode.
    pub fn tick(&mut self, dt_ms: f64, engine_defaults: &MotionDefaults) {
        if self.state != PlaybackState::Playing {
            return;
        }
        let rate = *self
            .params
            .playback_rate
            .resolve(&engine_defaults.playback_rate);
        let loop_spec = *self.params.loop_spec.resolve(&engine_defaults.loop_spec);
        let total = self.total_duration_ms();
        let (start, end) = self.clamp_range_ms.unwrap_or((0.0, total));
        let span = (end - start).max(1.0);
        let next = self.current_time_ms + dt_ms * rate;
        if next >= end {
            if loop_spec.is_infinite() || self.clamp_range_ms.is_some() {
                self.current_time_ms = start + ((next - start).rem_euclid(span));
            } else {
                self.current_time_ms = end;
                self.state = PlaybackState::Completed;
            }
        } else if next < start {
            if loop_spec.is_infinite() || self.clamp_range_ms.is_some() {
                self.current_time_ms = start + ((next - start).rem_euclid(span));
            } else {
                self.current_time_ms = start;
                self.state = PlaybackState::Completed;
            }
        } else {
            self.current_time_ms = next;
        }
    }
}
