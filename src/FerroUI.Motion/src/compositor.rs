//! Compositor compiler and live controller binding for `ferroui-motion`.
//!
//! Compiles `MotionAnimation` and `MotionTimeline` tracks directly into FerroUI
//! `ferroui_base::rendering::composition` animations (`ScalarKeyFrameAnimation`,
//! `Vector2KeyFrameAnimation`, `Vector3KeyFrameAnimation`, `Vector4KeyFrameAnimation`,
//! `ColorKeyFrameAnimation`, `SpringScalarNaturalMotionAnimation`,
//! `SpringVector2NaturalMotionAnimation`, `SpringVector3NaturalMotionAnimation`)
//! driven by a shared `AnimationController` for pause, resume, scrub, and playback-rate control.

use crate::animation::{default_base_for_property, MotionAnimation, PropertyTrack};
use crate::eases::MotionEase;
use crate::spring::SpringConfig;
use crate::timeline::{MotionTimeline, TimelineEntry};
use crate::timer::{LoopSpec, MotionDefaults, ParamValue};
use crate::value::MotionValue;
use ferroui_base::animation::easings::IEasing;
use ferroui_base::animation::PlaybackDirection;
use ferroui_base::numerics::{Quaternion, Vector2, Vector3, Vector4};
use ferroui_base::rendering::composition::animations::{
    AnimationDelayBehavior, AnimationIterationBehavior, AnimationStopBehavior,
    ICompositionAnimation,
};
use ferroui_base::rendering::composition::{
    AnimationController, AnimationControllerProgressBehavior, CompositionBatchTypes,
    CompositionSolidColorBrush, CompositionVisual, Compositor, ElementComposition,
    ICompositionObjectAnimations,
};
use ferroui_base::Visual;
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::rc::Rc;
use std::time::Duration;

/// Canonical compositor property target derived from a motion property name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompositorProperty {
    Opacity,
    TranslationX,
    TranslationY,
    TranslationZ,
    Translation,
    OffsetX,
    OffsetY,
    OffsetZ,
    Offset,
    ScaleX,
    ScaleY,
    ScaleZ,
    Scale,
    RotationAngleDeg,
    Orientation,
    RotateXDeg,
    RotateYDeg,
    SizeX,
    SizeY,
    Size,
    CenterPoint,
    AnchorPoint,
    Custom(String),
}

impl CompositorProperty {
    /// Maps friendly motion property names (`x`, `y`, `z`, `scale`, `rotate`, `opacity`,
    /// `Offset.X`, `Translation.Y`, etc.) to `CompositionVisual` property paths.
    pub fn from_name(name: &str) -> Self {
        match name {
            "opacity" | "Opacity" => Self::Opacity,
            "x" | "translateX" | "translate_x" | "Translation.X" => Self::TranslationX,
            "y" | "translateY" | "translate_y" | "Translation.Y" => Self::TranslationY,
            "z" | "translateZ" | "translate_z" | "Translation.Z" => Self::TranslationZ,
            "translation" | "Translation" => Self::Translation,
            "offsetX" | "offset_x" | "Offset.X" => Self::OffsetX,
            "offsetY" | "offset_y" | "Offset.Y" => Self::OffsetY,
            "offsetZ" | "offset_z" | "Offset.Z" => Self::OffsetZ,
            "offset" | "Offset" => Self::Offset,
            "scaleX" | "scale_x" | "Scale.X" => Self::ScaleX,
            "scaleY" | "scale_y" | "Scale.Y" => Self::ScaleY,
            "scaleZ" | "scale_z" | "Scale.Z" => Self::ScaleZ,
            "scale" | "Scale" => Self::Scale,
            "rotate" | "rotateZ" | "rotate_z" | "RotationAngle" | "RotationAngleInDegrees" => {
                Self::RotationAngleDeg
            }
            "orientation" | "Orientation" => Self::Orientation,
            "rotateX" | "rotate_x" => Self::RotateXDeg,
            "rotateY" | "rotate_y" => Self::RotateYDeg,
            "width" | "Size.X" => Self::SizeX,
            "height" | "Size.Y" => Self::SizeY,
            "size" | "Size" => Self::Size,
            "centerPoint" | "CenterPoint" => Self::CenterPoint,
            "anchorPoint" | "AnchorPoint" => Self::AnchorPoint,
            other => Self::Custom(other.to_owned()),
        }
    }

    /// Returns the exact `CompositionVisual` property name for `start_animation`.
    pub fn composition_name(&self) -> &str {
        match self {
            Self::Opacity => "Opacity",
            Self::TranslationX => "Translation.X",
            Self::TranslationY => "Translation.Y",
            Self::TranslationZ => "Translation.Z",
            Self::Translation => "Translation",
            Self::OffsetX => "Offset.X",
            Self::OffsetY => "Offset.Y",
            Self::OffsetZ => "Offset.Z",
            Self::Offset => "Offset",
            Self::ScaleX => "Scale.X",
            Self::ScaleY => "Scale.Y",
            Self::ScaleZ => "Scale.Z",
            Self::Scale => "Scale",
            Self::RotationAngleDeg => "RotationAngle",
            Self::Orientation | Self::RotateXDeg | Self::RotateYDeg => "Orientation",
            Self::SizeX => "Size.X",
            Self::SizeY => "Size.Y",
            Self::Size => "Size",
            Self::CenterPoint => "CenterPoint",
            Self::AnchorPoint => "AnchorPoint",
            Self::Custom(name) => name.as_str(),
        }
    }

    /// True if authored values are in degrees and must convert to radians for `RotationAngle`.
    pub fn is_degrees_to_radians(&self) -> bool {
        matches!(self, Self::RotationAngleDeg)
    }
}

/// Live handle to a compositor-backed animation bound to one or more `CompositionVisual`s.
pub struct CompositorBinding {
    pub controller: Rc<AnimationController>,
    pub total_duration_ms: f64,
    visuals: Vec<(Rc<CompositionVisual>, Vec<String>)>,
}

impl CompositorBinding {
    pub fn play(&self) {
        self.controller.resume();
    }

    pub fn pause(&self) {
        self.controller.pause();
    }

    pub fn is_paused(&self) -> bool {
        self.controller.is_paused()
    }

    pub fn set_playback_rate(&self, rate: f32) {
        self.controller.set_playback_rate(rate);
    }

    pub fn playback_rate(&self) -> f32 {
        self.controller.playback_rate()
    }

    /// Scrubs all bound compositor animations to `time_ms`.
    pub fn seek_ms(&self, time_ms: f64) {
        let progress = (time_ms / self.total_duration_ms.max(1.0)).clamp(0.0, 1.0) as f32;
        self.controller.set_progress(progress);
    }

    /// Stops all animations started by this binding on their visuals.
    pub fn stop(&self) {
        for (visual, props) in &self.visuals {
            for prop in props {
                visual.stop_animation(prop);
            }
        }
    }

    /// Returns the number of live visual property animations managed by this binding.
    pub fn active_property_count(&self) -> usize {
        self.visuals.iter().map(|(_, p)| p.len()).sum()
    }
}

/// Compiles and starts a `MotionAnimation` directly on a slice of `CompositionVisual` targets.
///
/// Uses native `Spring*NaturalMotionAnimation` when a track uses a spring easing with two
/// endpoints, and native typed `KeyFrameAnimation`s (with `MotionEase` implementing `IEasing`)
/// for arbitrary keyframe timelines and curves.
pub fn start_on_visuals(
    compositor: &Rc<Compositor>,
    visuals: &[Rc<CompositionVisual>],
    animation: &MotionAnimation,
    defaults: &MotionDefaults,
    start_paused: bool,
) -> CompositorBinding {
    let controller = compositor.create_animation_controller();
    controller.set_progress_behavior(AnimationControllerProgressBehavior::IncludesDelayTime);
    if start_paused {
        controller.pause();
    }
    let total_targets = visuals.len().max(1);
    let mut started_records = Vec::with_capacity(visuals.len());
    let mut max_duration_ms = 1.0_f64;

    for (target_index, visual) in visuals.iter().enumerate() {
        let resolved = animation.params.resolve(defaults, target_index, total_targets);
        if resolved.muted {
            continue;
        }
        controller.set_playback_rate(resolved.playback_rate as f32);
        let mut started_props = Vec::new();
        for track in &animation.tracks {
            if track.muted {
                continue;
            }
            let prop = CompositorProperty::from_name(&track.property);
            let comp_name = prop.composition_name();
            let base = read_visual_property(visual, &prop)
                .unwrap_or_else(|| default_base_for_property(&track.property));

            let track_duration_ms = match &track.duration {
                ParamValue::Override(t) => t.evaluate(target_index, total_targets).max(1.0),
                ParamValue::Inherited => resolved.duration_ms.max(1.0),
            };
            let track_delay_ms = match &track.delay {
                ParamValue::Override(t) => t.evaluate(target_index, total_targets).max(0.0),
                ParamValue::Inherited => resolved.delay_ms.max(0.0),
            };
            let track_ease = track.ease.resolve(&resolved.ease);
            let keys = track
                .value
                .resolve_keyframes(&base, target_index, total_targets);
            max_duration_ms = max_duration_ms.max(track_delay_ms + track_duration_ms);

            if let Some(comp_anim) = compile_track_animation(
                compositor,
                &prop,
                &keys,
                track_duration_ms,
                track_delay_ms,
                track_ease,
                resolved.loop_spec,
                resolved.alternate,
                resolved.reversed,
            ) {
                visual.start_animation_with_controller(comp_name, &*comp_anim, &controller);
                started_props.push(comp_name.to_owned());
            }
        }
        if !started_props.is_empty() {
            started_records.push((visual.clone(), started_props));
        }
    }

    CompositorBinding {
        controller,
        total_duration_ms: max_duration_ms,
        visuals: started_records,
    }
}

/// Convenience helper: resolves `ElementComposition::get_element_visual` for each `Visual`
/// and starts the `MotionAnimation` on its compositor.
pub fn start_on_elements(
    elements: &[&Visual],
    animation: &MotionAnimation,
    defaults: &MotionDefaults,
    start_paused: bool,
) -> Option<CompositorBinding> {
    let visuals: Vec<Rc<CompositionVisual>> = elements
        .iter()
        .filter_map(|v| ElementComposition::get_element_visual(v))
        .collect();
    let compositor = visuals.first()?.compositor().clone();
    Some(start_on_visuals(
        &compositor,
        &visuals,
        animation,
        defaults,
        start_paused,
    ))
}

/// Compiles and starts a `MotionAnimation` inside a `CompositionScopedBatch`, invoking
/// `on_complete` when every finite compositor animation in the batch finishes.
pub fn start_on_visuals_with_completion(
    compositor: &Rc<Compositor>,
    visuals: &[Rc<CompositionVisual>],
    animation: &MotionAnimation,
    defaults: &MotionDefaults,
    start_paused: bool,
    on_complete: impl Fn() + 'static,
) -> CompositorBinding {
    let batch = compositor.create_scoped_batch(CompositionBatchTypes::ANIMATION);
    let binding = start_on_visuals(compositor, visuals, animation, defaults, start_paused);
    batch.end();
    let _sub = batch.completed(move |_| on_complete());
    binding
}

/// Compiles an entire hierarchical `MotionTimeline` onto FerroUI's `Compositor`, matching
/// each child animation's `selector` against `visuals_by_selector` (or `"*"` fallback),
/// synchronizing all child delays and tracks under one shared `AnimationController`.
pub fn start_timeline_on_visuals(
    compositor: &Rc<Compositor>,
    visuals_by_selector: &BTreeMap<String, Vec<Rc<CompositionVisual>>>,
    timeline: &MotionTimeline,
    engine_defaults: &MotionDefaults,
    start_paused: bool,
) -> CompositorBinding {
    let controller = compositor.create_animation_controller();
    controller.set_progress_behavior(AnimationControllerProgressBehavior::IncludesDelayTime);
    if start_paused {
        controller.pause();
    }
    let root_rate = *timeline
        .params
        .playback_rate
        .resolve(&engine_defaults.playback_rate);
    controller.set_playback_rate(root_rate as f32);

    let spans = timeline.resolve_spans();
    let mut started_records: Vec<(Rc<CompositionVisual>, Vec<String>)> = Vec::new();
    let mut max_duration_ms = timeline.total_duration_ms().max(1.0);

    for (entry, span) in timeline.entries.iter().zip(spans.iter()) {
        let TimelineEntry::Animation { animation, .. } = entry else {
            continue;
        };
        if span.muted {
            continue;
        }
        let Some(targets) = visuals_by_selector
            .get(&animation.selector)
            .or_else(|| visuals_by_selector.get("*"))
        else {
            continue;
        };
        let total_targets = targets.len().max(1);
        for (target_index, visual) in targets.iter().enumerate() {
            let resolved = animation
                .params
                .resolve(&timeline.defaults, target_index, total_targets);
            if resolved.muted {
                continue;
            }
            let mut started_props = Vec::new();
            for track in &animation.tracks {
                if track.muted {
                    continue;
                }
                let prop = CompositorProperty::from_name(&track.property);
                let comp_name = prop.composition_name();
                let base = read_visual_property(visual, &prop)
                    .unwrap_or_else(|| default_base_for_property(&track.property));
                let track_duration_ms = match &track.duration {
                    ParamValue::Override(t) => t.evaluate(target_index, total_targets).max(1.0),
                    ParamValue::Inherited => resolved.duration_ms.max(1.0),
                };
                let track_delay_ms = span.start_ms
                    + match &track.delay {
                        ParamValue::Override(t) => t.evaluate(target_index, total_targets).max(0.0),
                        ParamValue::Inherited => resolved.delay_ms.max(0.0),
                    };
                let track_ease = track.ease.resolve(&resolved.ease);
                let keys = track
                    .value
                    .resolve_keyframes(&base, target_index, total_targets);
                max_duration_ms = max_duration_ms.max(track_delay_ms + track_duration_ms);

                if let Some(comp_anim) = compile_track_animation(
                    compositor,
                    &prop,
                    &keys,
                    track_duration_ms,
                    track_delay_ms,
                    track_ease,
                    resolved.loop_spec,
                    resolved.alternate,
                    resolved.reversed,
                ) {
                    visual.start_animation_with_controller(comp_name, &*comp_anim, &controller);
                    started_props.push(comp_name.to_owned());
                }
            }
            if !started_props.is_empty() {
                started_records.push((visual.clone(), started_props));
            }
        }
    }

    CompositorBinding {
        controller,
        total_duration_ms: max_duration_ms,
        visuals: started_records,
    }
}

/// Compiles and starts a `ColorKeyFrameAnimation` on a `CompositionSolidColorBrush`.
pub fn start_brush_color_animation(
    compositor: &Rc<Compositor>,
    brush: &CompositionSolidColorBrush,
    track: &PropertyTrack,
    duration_ms: f64,
    delay_ms: f64,
    default_ease: &MotionEase,
) -> Option<Rc<AnimationController>> {
    let base = MotionValue::Color(crate::value::MotionColor::from_ferroui_color(brush.color()));
    let keys = track.value.resolve_keyframes(&base, 0, 1);
    let comp_anim = compile_track_animation(
        compositor,
        &CompositorProperty::Custom("Color".into()),
        &keys,
        duration_ms,
        delay_ms,
        track.ease.resolve(default_ease),
        LoopSpec::Once,
        false,
        false,
    )?;
    let controller = compositor.create_animation_controller();
    brush.start_animation_with_controller("Color", &*comp_anim, &controller);
    Some(controller)
}

/// Immediately applies a sampled property map directly onto a `CompositionVisual`
/// (ideal for scrubbing, gizmo drags, and live pose setters).
pub fn apply_values_to_visual(
    visual: &CompositionVisual,
    values: &BTreeMap<String, MotionValue>,
) {
    for (name, value) in values {
        let prop = CompositorProperty::from_name(name);
        write_visual_property(visual, &prop, value);
    }
}

/// Reads the current property value from a `CompositionVisual`.
pub fn read_visual_property(
    visual: &CompositionVisual,
    prop: &CompositorProperty,
) -> Option<MotionValue> {
    match prop {
        CompositorProperty::Opacity => Some(MotionValue::Number(f64::from(visual.opacity()))),
        CompositorProperty::TranslationX => Some(MotionValue::Number(visual.translation().x)),
        CompositorProperty::TranslationY => Some(MotionValue::Number(visual.translation().y)),
        CompositorProperty::TranslationZ => Some(MotionValue::Number(visual.translation().z)),
        CompositorProperty::Translation => {
            let t = visual.translation();
            Some(MotionValue::Vec3([t.x, t.y, t.z]))
        }
        CompositorProperty::OffsetX => Some(MotionValue::Number(visual.offset().x)),
        CompositorProperty::OffsetY => Some(MotionValue::Number(visual.offset().y)),
        CompositorProperty::OffsetZ => Some(MotionValue::Number(visual.offset().z)),
        CompositorProperty::Offset => {
            let o = visual.offset();
            Some(MotionValue::Vec3([o.x, o.y, o.z]))
        }
        CompositorProperty::ScaleX => Some(MotionValue::Number(visual.scale().x)),
        CompositorProperty::ScaleY => Some(MotionValue::Number(visual.scale().y)),
        CompositorProperty::ScaleZ => Some(MotionValue::Number(visual.scale().z)),
        CompositorProperty::Scale => {
            let s = visual.scale();
            Some(MotionValue::Vec3([s.x, s.y, s.z]))
        }
        CompositorProperty::RotationAngleDeg => {
            Some(MotionValue::Number(f64::from(visual.rotation_angle()) * 180.0 / PI))
        }
        CompositorProperty::Orientation => {
            let q = visual.orientation();
            Some(MotionValue::Vec4([
                f64::from(q.x),
                f64::from(q.y),
                f64::from(q.z),
                f64::from(q.w),
            ]))
        }
        CompositorProperty::RotateXDeg | CompositorProperty::RotateYDeg => {
            Some(MotionValue::Number(0.0))
        }
        CompositorProperty::SizeX => Some(MotionValue::Number(visual.size().x)),
        CompositorProperty::SizeY => Some(MotionValue::Number(visual.size().y)),
        CompositorProperty::Size => {
            let sz = visual.size();
            Some(MotionValue::Vec2([sz.x, sz.y]))
        }
        CompositorProperty::CenterPoint => {
            let c = visual.center_point();
            Some(MotionValue::Vec3([c.x, c.y, c.z]))
        }
        CompositorProperty::AnchorPoint => {
            let a = visual.anchor_point();
            Some(MotionValue::Vec2([a.x, a.y]))
        }
        CompositorProperty::Custom(_) => None,
    }
}

/// Writes a `MotionValue` directly to a `CompositionVisual` property.
pub fn write_visual_property(
    visual: &CompositionVisual,
    prop: &CompositorProperty,
    value: &MotionValue,
) {
    match prop {
        CompositorProperty::Opacity => {
            if let Some(v) = value.as_f64() {
                visual.set_opacity(v.clamp(0.0, 1.0) as f32);
            }
        }
        CompositorProperty::TranslationX => {
            if let Some(v) = value.as_f64() {
                let mut t = visual.translation();
                t.x = v;
                visual.set_translation(t);
            }
        }
        CompositorProperty::TranslationY => {
            if let Some(v) = value.as_f64() {
                let mut t = visual.translation();
                t.y = v;
                visual.set_translation(t);
            }
        }
        CompositorProperty::TranslationZ => {
            if let Some(v) = value.as_f64() {
                let mut t = visual.translation();
                t.z = v;
                visual.set_translation(t);
            }
        }
        CompositorProperty::Translation => {
            if let MotionValue::Vec3([x, y, z]) = *value {
                visual.set_translation(ferroui_base::Vector3D::new(x, y, z));
            }
        }
        CompositorProperty::OffsetX => {
            if let Some(v) = value.as_f64() {
                let mut o = visual.offset();
                o.x = v;
                visual.set_offset(o);
            }
        }
        CompositorProperty::OffsetY => {
            if let Some(v) = value.as_f64() {
                let mut o = visual.offset();
                o.y = v;
                visual.set_offset(o);
            }
        }
        CompositorProperty::OffsetZ => {
            if let Some(v) = value.as_f64() {
                let mut o = visual.offset();
                o.z = v;
                visual.set_offset(o);
            }
        }
        CompositorProperty::Offset => {
            if let MotionValue::Vec3([x, y, z]) = *value {
                visual.set_offset(ferroui_base::Vector3D::new(x, y, z));
            }
        }
        CompositorProperty::ScaleX => {
            if let Some(v) = value.as_f64() {
                let mut s = visual.scale();
                s.x = v;
                visual.set_scale(s);
            }
        }
        CompositorProperty::ScaleY => {
            if let Some(v) = value.as_f64() {
                let mut s = visual.scale();
                s.y = v;
                visual.set_scale(s);
            }
        }
        CompositorProperty::ScaleZ => {
            if let Some(v) = value.as_f64() {
                let mut s = visual.scale();
                s.z = v;
                visual.set_scale(s);
            }
        }
        CompositorProperty::Scale => match *value {
            MotionValue::Vec3([x, y, z]) => {
                visual.set_scale(ferroui_base::Vector3D::new(x, y, z));
            }
            MotionValue::Number(s) => {
                visual.set_scale(ferroui_base::Vector3D::new(s, s, 1.0));
            }
            _ => {}
        },
        CompositorProperty::RotationAngleDeg => {
            if let Some(deg) = value.as_f64() {
                visual.set_rotation_angle((deg * PI / 180.0) as f32);
            }
        }
        CompositorProperty::Orientation => {
            if let MotionValue::Vec4([x, y, z, w]) = *value {
                visual.set_orientation(Quaternion::new(x as f32, y as f32, z as f32, w as f32));
            }
        }
        CompositorProperty::RotateXDeg => {
            if let Some(deg) = value.as_f64() {
                let half = (deg * PI / 360.0) as f32;
                visual.set_orientation(Quaternion::new(half.sin(), 0.0, 0.0, half.cos()));
            }
        }
        CompositorProperty::RotateYDeg => {
            if let Some(deg) = value.as_f64() {
                let half = (deg * PI / 360.0) as f32;
                visual.set_orientation(Quaternion::new(0.0, half.sin(), 0.0, half.cos()));
            }
        }
        CompositorProperty::SizeX => {
            if let Some(v) = value.as_f64() {
                let mut s = visual.size();
                s.x = v;
                visual.set_size(s);
            }
        }
        CompositorProperty::SizeY => {
            if let Some(v) = value.as_f64() {
                let mut s = visual.size();
                s.y = v;
                visual.set_size(s);
            }
        }
        CompositorProperty::Size => {
            if let MotionValue::Vec2([x, y]) = *value {
                visual.set_size(ferroui_base::Vector::new(x, y));
            }
        }
        CompositorProperty::CenterPoint => {
            if let MotionValue::Vec3([x, y, z]) = *value {
                visual.set_center_point(ferroui_base::Vector3D::new(x, y, z));
            }
        }
        CompositorProperty::AnchorPoint => {
            if let MotionValue::Vec2([x, y]) = *value {
                visual.set_anchor_point(ferroui_base::Vector::new(x, y));
            }
        }
        CompositorProperty::Custom(_) => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn compile_track_animation(
    compositor: &Rc<Compositor>,
    prop: &CompositorProperty,
    keys: &[crate::value::MotionKeyframe],
    duration_ms: f64,
    delay_ms: f64,
    default_ease: &MotionEase,
    loop_spec: LoopSpec,
    alternate: bool,
    reversed: bool,
) -> Option<Rc<dyn ICompositionAnimation>> {
    if keys.is_empty() {
        return None;
    }

    // Fast path: 2-keyframe non-looping spring compiles to native Spring*NaturalMotionAnimation.
    if keys.len() == 2 && matches!(loop_spec, LoopSpec::Once) && !reversed {
        let spring_cfg = match keys[1].ease.as_ref().unwrap_or(default_ease) {
            MotionEase::Spring(cfg) => Some(*cfg),
            _ => None,
        };
        if let Some(cfg) = spring_cfg {
            if let Some(spring_anim) = compile_natural_spring(compositor, prop, &keys[0].value, &keys[1].value, cfg, delay_ms) {
                return Some(spring_anim);
            }
        }
    }

    let duration = Duration::from_secs_f64((duration_ms / 1000.0).max(0.001));
    let delay = Duration::from_secs_f64((delay_ms / 1000.0).max(0.0));
    let direction = match (alternate, reversed) {
        (false, false) => PlaybackDirection::Normal,
        (false, true) => PlaybackDirection::Reverse,
        (true, false) => PlaybackDirection::Alternate,
        (true, true) => PlaybackDirection::AlternateReverse,
    };

    let configure_kf = |kf: &ferroui_base::rendering::composition::animations::KeyFrameAnimation| {
        kf.set_duration(duration);
        kf.set_delay_time(delay);
        kf.set_delay_behavior(AnimationDelayBehavior::SetInitialValueBeforeDelay);
        kf.set_direction(direction);
        kf.set_stop_behavior(AnimationStopBehavior::LeaveCurrentValue);
        match loop_spec {
            LoopSpec::Once => {
                kf.set_iteration_behavior(AnimationIterationBehavior::Count);
                kf.set_iteration_count(1);
            }
            LoopSpec::Count(extra) => {
                kf.set_iteration_behavior(AnimationIterationBehavior::Count);
                kf.set_iteration_count(extra.saturating_add(1).min(i32::MAX as u32) as i32);
            }
            LoopSpec::Infinite => {
                kf.set_iteration_behavior(AnimationIterationBehavior::Forever);
            }
        }
    };

    let deg_to_rad = prop.is_degrees_to_radians();
    if matches!(
        prop,
        CompositorProperty::Orientation
            | CompositorProperty::RotateXDeg
            | CompositorProperty::RotateYDeg
    ) {
        let anim = compositor.create_quaternion_key_frame_animation();
        configure_kf(&anim);
        for key in keys {
            let q = match (prop, &key.value) {
                (CompositorProperty::Orientation, MotionValue::Vec4([x, y, z, w])) => {
                    Quaternion::new(*x as f32, *y as f32, *z as f32, *w as f32)
                }
                (CompositorProperty::RotateXDeg, v) => {
                    let half = (v.as_f64().unwrap_or(0.0) * PI / 360.0) as f32;
                    Quaternion::new(half.sin(), 0.0, 0.0, half.cos())
                }
                (CompositorProperty::RotateYDeg, v) => {
                    let half = (v.as_f64().unwrap_or(0.0) * PI / 360.0) as f32;
                    Quaternion::new(0.0, half.sin(), 0.0, half.cos())
                }
                _ => Quaternion::IDENTITY,
            };
            let ease: Rc<dyn IEasing> =
                Rc::new(key.ease.clone().unwrap_or_else(|| default_ease.clone()));
            anim.insert_key_frame_with_easing(key.progress as f32, q, ease);
        }
        return Some(anim);
    }
    match &keys[0].value {
        MotionValue::Number(_) | MotionValue::Unit { .. } => {
            if matches!(prop, CompositorProperty::Scale) {
                let anim = compositor.create_vector3_key_frame_animation();
                configure_kf(&anim);
                for key in keys {
                    let s = key.value.as_f64().unwrap_or(1.0) as f32;
                    let ease: Rc<dyn IEasing> = Rc::new(key.ease.clone().unwrap_or_else(|| default_ease.clone()));
                    anim.insert_key_frame_with_easing(key.progress as f32, Vector3::new(s, s, 1.0), ease);
                }
                Some(anim)
            } else {
                let anim = compositor.create_scalar_key_frame_animation();
                configure_kf(&anim);
                for key in keys {
                    let mut v = key.value.as_f64().unwrap_or(0.0);
                    if deg_to_rad {
                        v = v * PI / 180.0;
                    }
                    let ease: Rc<dyn IEasing> = Rc::new(key.ease.clone().unwrap_or_else(|| default_ease.clone()));
                    anim.insert_key_frame_with_easing(key.progress as f32, v as f32, ease);
                }
                Some(anim)
            }
        }
        MotionValue::Vec2(_) => {
            let anim = compositor.create_vector2_key_frame_animation();
            configure_kf(&anim);
            for key in keys {
                if let MotionValue::Vec2([x, y]) = key.value {
                    let ease: Rc<dyn IEasing> = Rc::new(key.ease.clone().unwrap_or_else(|| default_ease.clone()));
                    anim.insert_key_frame_with_easing(key.progress as f32, Vector2::new(x as f32, y as f32), ease);
                }
            }
            Some(anim)
        }
        MotionValue::Vec3(_) => {
            let anim = compositor.create_vector3_key_frame_animation();
            configure_kf(&anim);
            for key in keys {
                if let MotionValue::Vec3([x, y, z]) = key.value {
                    let ease: Rc<dyn IEasing> = Rc::new(key.ease.clone().unwrap_or_else(|| default_ease.clone()));
                    anim.insert_key_frame_with_easing(key.progress as f32, Vector3::new(x as f32, y as f32, z as f32), ease);
                }
            }
            Some(anim)
        }
        MotionValue::Vec4(_) => {
            let anim = compositor.create_vector4_key_frame_animation();
            configure_kf(&anim);
            for key in keys {
                if let MotionValue::Vec4([x, y, z, w]) = key.value {
                    let ease: Rc<dyn IEasing> = Rc::new(key.ease.clone().unwrap_or_else(|| default_ease.clone()));
                    anim.insert_key_frame_with_easing(key.progress as f32, Vector4::new(x as f32, y as f32, z as f32, w as f32), ease);
                }
            }
            Some(anim)
        }
        MotionValue::Color(_) => {
            let anim = compositor.create_color_key_frame_animation();
            configure_kf(&anim);
            for key in keys {
                if let MotionValue::Color(c) = key.value {
                    let ease: Rc<dyn IEasing> = Rc::new(key.ease.clone().unwrap_or_else(|| default_ease.clone()));
                    anim.insert_key_frame_with_easing(key.progress as f32, c.to_ferroui_color(), ease);
                }
            }
            Some(anim)
        }
        MotionValue::Discrete(_) => None,
    }
}

fn compile_natural_spring(
    compositor: &Rc<Compositor>,
    prop: &CompositorProperty,
    from: &MotionValue,
    to: &MotionValue,
    cfg: SpringConfig,
    delay_ms: f64,
) -> Option<Rc<dyn ICompositionAnimation>> {
    let delay = Duration::from_secs_f64((delay_ms / 1000.0).max(0.0));
    let deg_to_rad = prop.is_degrees_to_radians();
    match (from, to) {
        (MotionValue::Number(_) | MotionValue::Unit { .. }, MotionValue::Number(_) | MotionValue::Unit { .. }) => {
            if matches!(prop, CompositorProperty::Scale) {
                let s0 = from.as_f64().unwrap_or(1.0) as f32;
                let s1 = to.as_f64().unwrap_or(1.0) as f32;
                let anim = compositor.create_spring_vector3_animation();
                anim.set_initial_value(Some(Vector3::new(s0, s0, 1.0)));
                anim.set_final_value(Some(Vector3::new(s1, s1, 1.0)));
                anim.set_damping_ratio(cfg.compositor_damping_ratio());
                anim.set_period(cfg.compositor_period());
                anim.set_delay_time(delay);
                Some(anim)
            } else {
                let mut a = from.as_f64().unwrap_or(0.0);
                let mut b = to.as_f64().unwrap_or(0.0);
                if deg_to_rad {
                    a = a * PI / 180.0;
                    b = b * PI / 180.0;
                }
                let anim = compositor.create_spring_scalar_animation();
                anim.set_initial_value(Some(a as f32));
                anim.set_final_value(Some(b as f32));
                anim.set_initial_velocity(cfg.velocity as f32);
                anim.set_damping_ratio(cfg.compositor_damping_ratio());
                anim.set_period(cfg.compositor_period());
                anim.set_delay_time(delay);
                Some(anim)
            }
        }
        (MotionValue::Vec2([x0, y0]), MotionValue::Vec2([x1, y1])) => {
            let anim = compositor.create_spring_vector2_animation();
            anim.set_initial_value(Some(Vector2::new(*x0 as f32, *y0 as f32)));
            anim.set_final_value(Some(Vector2::new(*x1 as f32, *y1 as f32)));
            anim.set_damping_ratio(cfg.compositor_damping_ratio());
            anim.set_period(cfg.compositor_period());
            anim.set_delay_time(delay);
            Some(anim)
        }
        (MotionValue::Vec3([x0, y0, z0]), MotionValue::Vec3([x1, y1, z1])) => {
            let anim = compositor.create_spring_vector3_animation();
            anim.set_initial_value(Some(Vector3::new(*x0 as f32, *y0 as f32, *z0 as f32)));
            anim.set_final_value(Some(Vector3::new(*x1 as f32, *y1 as f32, *z1 as f32)));
            anim.set_damping_ratio(cfg.compositor_damping_ratio());
            anim.set_period(cfg.compositor_period());
            anim.set_delay_time(delay);
            Some(anim)
        }
        _ => None,
    }
}

/// Builds a quick `PropertyTrack` for a named property with `from` and `to` scalar values.
pub fn scalar_track(property: impl Into<String>, from: f64, to: f64) -> PropertyTrack {
    PropertyTrack::from_to(property, MotionValue::Number(from), MotionValue::Number(to))
}
