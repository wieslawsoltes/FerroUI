//! Multi-track, multi-target `MotionAnimation` with keyframe sampling, per-property
//! overrides, modifiers, muting, and additive (`Blend`) composition.

use crate::eases::MotionEase;
use crate::timer::{
    evaluate_iteration_progress, MotionDefaults, ParamValue, PlaybackParams, PlaybackState,
    TimingValue,
};
use crate::value::{
    CompositionMode, MotionKeyframe, MotionValue, PropertyValueSpec, ValueModifier,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Target interface allowing any visual, property set, 3D node, shader uniform,
/// or custom struct to be animated by `ferroui-motion`.
pub trait MotionTarget {
    fn target_id(&self) -> &str;
    fn read_property(&self, property: &str) -> Option<MotionValue>;
    fn write_property(&mut self, property: &str, value: &MotionValue);
}

/// Single animated property track inside a `MotionAnimation`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PropertyTrack {
    pub property: String,
    pub value: PropertyValueSpec,
    /// Optional track-level duration override.
    pub duration: ParamValue<TimingValue>,
    /// Optional track-level delay override.
    pub delay: ParamValue<TimingValue>,
    /// Optional track-level easing override.
    pub ease: ParamValue<MotionEase>,
    /// Optional composition mode override (`replace`, `none`, `blend`).
    pub composition: ParamValue<CompositionMode>,
    /// Optional post-interpolation modifier (`round`, `snap`, `clamp`, `wrap`).
    pub modifier: Option<ValueModifier>,
    /// Mutes this property track without deleting its keyframes.
    pub muted: bool,
}

impl PropertyTrack {
    pub fn from_to(property: impl Into<String>, from: MotionValue, to: MotionValue) -> Self {
        Self {
            property: property.into(),
            value: PropertyValueSpec::FromTo { from, to },
            duration: ParamValue::Inherited,
            delay: ParamValue::Inherited,
            ease: ParamValue::Inherited,
            composition: ParamValue::Inherited,
            modifier: None,
            muted: false,
        }
    }

    pub fn to(property: impl Into<String>, to: MotionValue) -> Self {
        Self {
            property: property.into(),
            value: PropertyValueSpec::Literal(to),
            duration: ParamValue::Inherited,
            delay: ParamValue::Inherited,
            ease: ParamValue::Inherited,
            composition: ParamValue::Inherited,
            modifier: None,
            muted: false,
        }
    }

    pub fn keyframes(property: impl Into<String>, keys: Vec<MotionKeyframe>) -> Self {
        Self {
            property: property.into(),
            value: PropertyValueSpec::Keyframes(keys),
            duration: ParamValue::Inherited,
            delay: ParamValue::Inherited,
            ease: ParamValue::Inherited,
            composition: ParamValue::Inherited,
            modifier: None,
            muted: false,
        }
    }

    /// Returns all keyframes for direct editor inspection/manipulation.
    pub fn editable_keyframes(&self, fallback_base: &MotionValue) -> Vec<MotionKeyframe> {
        self.value.resolve_keyframes(fallback_base, 0, 1)
    }

    /// Inserts or updates a keyframe at normalized `progress` (`0.0..=1.0`).
    pub fn upsert_keyframe(&mut self, progress: f64, value: MotionValue, ease: Option<MotionEase>) {
        let p = progress.clamp(0.0, 1.0);
        let mut keys = self.editable_keyframes(&value);
        if let Some(existing) = keys.iter_mut().find(|k| (k.progress - p).abs() < 1e-4) {
            existing.value = value;
            if ease.is_some() {
                existing.ease = ease;
            }
        } else {
            let mut kf = MotionKeyframe::new(p, value);
            kf.ease = ease;
            keys.push(kf);
            keys.sort_by(|a, b| a.progress.total_cmp(&b.progress));
        }
        self.value = PropertyValueSpec::Keyframes(keys);
    }

    /// Removes the keyframe closest to `progress` (within tolerance) if at least 2 keyframes exist.
    pub fn remove_keyframe_near(&mut self, progress: f64, tolerance: f64) -> bool {
        let PropertyValueSpec::Keyframes(keys) = &mut self.value else {
            return false;
        };
        if keys.len() <= 1 {
            return false;
        }
        if let Some((idx, _)) = keys
            .iter()
            .enumerate()
            .filter(|(_, k)| (k.progress - progress).abs() <= tolerance)
            .min_by(|(_, a), (_, b)| {
                (a.progress - progress)
                    .abs()
                    .total_cmp(&(b.progress - progress).abs())
            })
        {
            keys.remove(idx);
            true
        } else {
            false
        }
    }

    /// Samples this track at normalized progress `t` in `0.0..=1.0` using `default_ease`
    /// with zero heap allocations on all common value specs.
    pub fn sample_progress(
        &self,
        progress: f64,
        base_value: &MotionValue,
        default_ease: &MotionEase,
        target_index: usize,
        total_targets: usize,
    ) -> MotionValue {
        let t = progress.clamp(0.0, 1.0);
        let ease = self.ease.resolve(default_ease);
        let raw = match &self.value {
            PropertyValueSpec::Literal(to) => base_value.lerp(to, ease.eval(t)),
            PropertyValueSpec::FromTo { from, to } => from.lerp(to, ease.eval(t)),
            PropertyValueSpec::Relative { op, value } => {
                let start = base_value.as_f64().unwrap_or(0.0);
                let end = match op {
                    crate::value::RelativeOp::Add => start + value,
                    crate::value::RelativeOp::Sub => start - value,
                    crate::value::RelativeOp::Mul => start * value,
                };
                let to = match base_value {
                    MotionValue::Unit { unit, .. } => MotionValue::Unit {
                        value: end,
                        unit: *unit,
                    },
                    _ => MotionValue::Number(end),
                };
                base_value.lerp(&to, ease.eval(t))
            }
            PropertyValueSpec::Stagger(spec) => {
                let target_val = MotionValue::Number(spec.evaluate(target_index, total_targets));
                base_value.lerp(&target_val, ease.eval(t))
            }
            PropertyValueSpec::Random(spec) => {
                let target_val = MotionValue::Number(spec.sample_for_target(target_index));
                base_value.lerp(&target_val, ease.eval(t))
            }
            PropertyValueSpec::Keyframes(keys) => {
                // Fast path: already sorted keyframes starting at 0.0 without deferred duration normalization
                let fast_ready = !keys.is_empty()
                    && keys[0].progress <= 0.0
                    && keys.windows(2).all(|w| w[0].progress <= w[1].progress)
                    && !(keys.iter().any(|k| k.duration_ms.is_some())
                        && keys.iter().all(|k| k.progress.abs() < 1e-9));
                if fast_ready {
                    sample_keyframes(keys, t, ease)
                } else {
                    let resolved = self
                        .value
                        .resolve_keyframes(base_value, target_index, total_targets);
                    sample_keyframes(&resolved, t, ease)
                }
            }
        };
        match self.modifier {
            Some(modifier) => modifier.apply(raw),
            None => raw,
        }
    }
}

/// Samples a sorted keyframe list at normalized progress `t` (`0.0..=1.0`).
pub fn sample_keyframes(keys: &[MotionKeyframe], t: f64, default_ease: &MotionEase) -> MotionValue {
    if keys.is_empty() {
        return MotionValue::default();
    }
    if keys.len() == 1 || t <= keys[0].progress {
        return keys[0].value.clone();
    }
    let last = &keys[keys.len() - 1];
    if t >= last.progress {
        return last.value.clone();
    }
    for window in keys.windows(2) {
        let a = &window[0];
        let b = &window[1];
        if t >= a.progress && t <= b.progress {
            let span = (b.progress - a.progress).max(1e-9);
            let local_t = ((t - a.progress) / span).clamp(0.0, 1.0);
            let segment_ease = b.ease.as_ref().unwrap_or(default_ease);
            let eased = segment_ease.eval(local_t);
            return a.value.lerp(&b.value, eased);
        }
    }
    last.value.clone()
}

/// Complete animation definition targeting one or more elements/visuals.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotionAnimation {
    pub id: String,
    /// Target selector or visual identifier (e.g. `Border#HeroCard`, `.card`, `Group.Engine`).
    pub selector: String,
    /// Number of matched targets (used for stagger/random resolution).
    pub target_count: usize,
    pub params: PlaybackParams,
    pub tracks: Vec<PropertyTrack>,
    /// Optional color accent for timeline display (`0xRRGGBB`).
    pub color_rgb: u32,
    #[serde(skip)]
    pub current_time_ms: f64,
    #[serde(skip)]
    pub state: PlaybackState,
}

impl MotionAnimation {
    pub fn new(id: impl Into<String>, selector: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            selector: selector.into(),
            target_count: 1,
            params: PlaybackParams::default(),
            tracks: Vec::new(),
            color_rgb: 0x67C568,
            current_time_ms: 0.0,
            state: PlaybackState::Paused,
        }
    }

    pub fn with_duration(mut self, duration_ms: f64) -> Self {
        self.params.duration = ParamValue::Override(TimingValue::Number(duration_ms.max(1.0)));
        self
    }

    pub fn with_delay(mut self, delay_ms: f64) -> Self {
        self.params.delay = ParamValue::Override(TimingValue::Number(delay_ms.max(0.0)));
        self
    }

    pub fn with_ease(mut self, ease: MotionEase) -> Self {
        self.params.ease = ParamValue::Override(ease);
        self
    }

    pub fn with_target_count(mut self, count: usize) -> Self {
        self.target_count = count.max(1);
        self
    }

    pub fn with_color(mut self, rgb: u32) -> Self {
        self.color_rgb = rgb;
        self
    }

    pub fn with_track(mut self, track: PropertyTrack) -> Self {
        self.tracks.push(track);
        self
    }

    pub fn track(&self, property: &str) -> Option<&PropertyTrack> {
        self.tracks.iter().find(|t| t.property == property)
    }

    pub fn track_mut(&mut self, property: &str) -> Option<&mut PropertyTrack> {
        self.tracks.iter_mut().find(|t| t.property == property)
    }

    pub fn add_or_update_track(&mut self, track: PropertyTrack) {
        if let Some(existing) = self.track_mut(&track.property) {
            *existing = track;
        } else {
            self.tracks.push(track);
        }
    }

    pub fn remove_track(&mut self, property: &str) -> bool {
        let before = self.tracks.len();
        self.tracks.retain(|t| t.property != property);
        self.tracks.len() != before
    }

    /// Computes total nominal span in milliseconds (`max(delay + duration)` across targets/tracks).
    pub fn total_duration_ms(&self, defaults: &MotionDefaults) -> f64 {
        let count = self.target_count.max(1);
        let mut max_end = 0.0_f64;
        for target_index in 0..count {
            let resolved = self.params.resolve(defaults, target_index, count);
            let mut end = resolved.delay_ms + resolved.duration_ms;
            if let MotionEase::Spring(spring) = &resolved.ease {
                if self.params.duration.is_inherited() {
                    end = resolved.delay_ms + spring.settling_duration_ms();
                }
            }
            for track in &self.tracks {
                let t_delay = match &track.delay {
                    ParamValue::Override(v) => v.evaluate(target_index, count),
                    ParamValue::Inherited => resolved.delay_ms,
                };
                let t_dur = match &track.duration {
                    ParamValue::Override(v) => v.evaluate(target_index, count).max(1.0),
                    ParamValue::Inherited => resolved.duration_ms,
                };
                end = end.max(t_delay + t_dur);
            }
            max_end = max_end.max(end);
        }
        max_end.max(1.0)
    }

    /// Samples every active (non-muted) property track for `target_index` at `elapsed_ms`.
    pub fn sample_at(
        &self,
        elapsed_ms: f64,
        defaults: &MotionDefaults,
        base_values: &BTreeMap<String, MotionValue>,
        target_index: usize,
    ) -> BTreeMap<String, (MotionValue, CompositionMode)> {
        let mut out = BTreeMap::new();
        let count = self.target_count.max(1);
        let resolved = self.params.resolve(defaults, target_index, count);
        if resolved.muted {
            return out;
        }
        for track in &self.tracks {
            if track.muted {
                continue;
            }
            let mut track_resolved = resolved.clone();
            if let ParamValue::Override(dur) = &track.duration {
                track_resolved.duration_ms = dur.evaluate(target_index, count).max(1.0);
            }
            if let ParamValue::Override(del) = &track.delay {
                track_resolved.delay_ms = del.evaluate(target_index, count).max(0.0);
            }
            let (progress, _, _) = evaluate_iteration_progress(elapsed_ms, &track_resolved);
            let base = base_values
                .get(&track.property)
                .cloned()
                .unwrap_or_else(|| default_base_for_property(&track.property));
            let value = track.sample_progress(
                progress,
                &base,
                &resolved.ease,
                target_index,
                count,
            );
            let comp = *track.composition.resolve(&resolved.composition);
            out.insert(track.property.clone(), (value, comp));
        }
        out
    }

    /// Applies sampled values directly to a `MotionTarget` at `elapsed_ms`.
    pub fn apply_to_target(
        &self,
        target: &mut dyn MotionTarget,
        elapsed_ms: f64,
        defaults: &MotionDefaults,
        target_index: usize,
    ) {
        let mut base = BTreeMap::new();
        for track in &self.tracks {
            if let Some(v) = target.read_property(&track.property) {
                base.insert(track.property.clone(), v);
            }
        }
        let sampled = self.sample_at(elapsed_ms, defaults, &base, target_index);
        for (prop, (value, mode)) in sampled {
            match mode {
                CompositionMode::Blend => {
                    let current = target
                        .read_property(&prop)
                        .unwrap_or_else(|| default_base_for_property(&prop));
                    let zero = default_base_for_property(&prop);
                    let delta = value.sub_base(&zero);
                    target.write_property(&prop, &current.add_delta(&delta));
                }
                CompositionMode::Replace | CompositionMode::None => {
                    target.write_property(&prop, &value);
                }
            }
        }
    }
}

/// Sensible neutral default value for well-known compositor/transform properties.
pub fn default_base_for_property(property: &str) -> MotionValue {
    match property {
        "opacity" | "Opacity" | "scale" | "scaleX" | "scaleY" | "scaleZ" | "Scale.X"
        | "Scale.Y" | "Scale.Z" => MotionValue::Number(1.0),
        "Scale" => MotionValue::Vec3([1.0, 1.0, 1.0]),
        "Offset" | "Translation" | "CenterPoint" => MotionValue::Vec3([0.0, 0.0, 0.0]),
        "Size" | "AnchorPoint" => MotionValue::Vec2([0.0, 0.0]),
        "color" | "Color" | "background" | "fill" => MotionValue::color_hex("#ffffff"),
        _ => MotionValue::Number(0.0),
    }
}
