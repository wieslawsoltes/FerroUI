//! Zero-allocation WGSL effect-graph uniform animation tracks & bindings for `ferroui-motion`.
//!
//! Drives named scalar (`f32`), `vec2<f32>`, `vec3<f32>`, `vec4<f32>`, and linear-interpolated
//! color uniforms on compiled multi-pass WGSL effect graphs (for example transition `progress`,
//! interactive pointer coordinates, or macOS 26 Liquid Glass `specular_angle_rad`) directly from
//! `MotionAnimation`, `MotionTimeline`, and `SpringConfig` timelines — with zero per-frame
//! `ImmutableCustomEffect` allocations and zero pipeline recompilations.

use crate::animation::{MotionAnimation, MotionTarget, PropertyTrack};
use crate::eases::MotionEase;
use crate::spring::SpringConfig;
use crate::timeline::{MotionTimeline, TimelineEntry};
use crate::timer::{
    evaluate_iteration_progress, AutoplayMode, LoopSpec, MotionDefaults, ParamValue,
    ResolvedPlaybackParams,
};
use crate::value::{CompositionMode, MotionColor, MotionValue};
use serde::{Deserialize, Serialize};

/// Typed GPU uniform payload written directly into a compiled WGSL pass uniform buffer.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum EffectUniformValue {
    /// Single `f32` uniform slot.
    Float(f32),
    /// Two-component `vec2<f32>` uniform slot (e.g. interactive pointer position or offset).
    Vec2([f32; 2]),
    /// Three-component `vec3<f32>` uniform slot.
    Vec3([f32; 3]),
    /// Four-component `vec4<f32>` uniform slot (e.g. RGBA tint color, corner radii, rect).
    Vec4([f32; 4]),
}

impl Default for EffectUniformValue {
    fn default() -> Self {
        Self::Float(0.0)
    }
}

impl EffectUniformValue {
    /// Number of contiguous `f32` components carried by this uniform value.
    #[inline]
    pub const fn component_count(&self) -> usize {
        match self {
            Self::Float(_) => 1,
            Self::Vec2(_) => 2,
            Self::Vec3(_) => 3,
            Self::Vec4(_) => 4,
        }
    }

    /// Zero-copy slice view of the float components to upload into a pass uniform buffer.
    #[inline]
    pub fn as_floats(&self) -> &[f32] {
        match self {
            Self::Float(v) => std::slice::from_ref(v),
            Self::Vec2(v) => v,
            Self::Vec3(v) => v,
            Self::Vec4(v) => v,
        }
    }

    /// Returns `true` when every float component is finite (no NaN / Inf).
    #[inline]
    pub fn is_finite(&self) -> bool {
        self.as_floats().iter().all(|v| v.is_finite())
    }

    /// Converts a [`MotionValue`] into an [`EffectUniformValue`] with zero heap allocation.
    #[inline]
    pub fn from_motion_value(value: &MotionValue) -> Option<Self> {
        match value {
            MotionValue::Number(v) | MotionValue::Unit { value: v, .. } => {
                Some(Self::Float(*v as f32))
            }
            MotionValue::Vec2([x, y]) => Some(Self::Vec2([*x as f32, *y as f32])),
            MotionValue::Vec3([x, y, z]) => Some(Self::Vec3([*x as f32, *y as f32, *z as f32])),
            MotionValue::Vec4([x, y, z, w]) => {
                Some(Self::Vec4([*x as f32, *y as f32, *z as f32, *w as f32]))
            }
            MotionValue::Color(c) => Some(Self::Vec4([
                c.r as f32, c.g as f32, c.b as f32, c.a as f32,
            ])),
            MotionValue::Discrete(_) => None,
        }
    }

    /// Converts this uniform value into a [`MotionValue`] for keyframe / track evaluation.
    #[inline]
    pub fn to_motion_value(&self) -> MotionValue {
        match *self {
            Self::Float(v) => MotionValue::Number(f64::from(v)),
            Self::Vec2([x, y]) => MotionValue::Vec2([f64::from(x), f64::from(y)]),
            Self::Vec3([x, y, z]) => MotionValue::Vec3([f64::from(x), f64::from(y), f64::from(z)]),
            Self::Vec4([x, y, z, w]) => {
                MotionValue::Vec4([f64::from(x), f64::from(y), f64::from(z), f64::from(w)])
            }
        }
    }

    /// Linearly interpolates between `self` and `other` at parameter `t`.
    #[inline]
    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        match (*self, *other) {
            (Self::Float(a), Self::Float(b)) => Self::Float(mix(a, b)),
            (Self::Vec2(a), Self::Vec2(b)) => Self::Vec2([mix(a[0], b[0]), mix(a[1], b[1])]),
            (Self::Vec3(a), Self::Vec3(b)) => {
                Self::Vec3([mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2])])
            }
            (Self::Vec4(a), Self::Vec4(b)) => Self::Vec4([
                mix(a[0], b[0]),
                mix(a[1], b[1]),
                mix(a[2], b[2]),
                mix(a[3], b[3]),
            ]),
            (_, b) => b,
        }
    }
}

/// Named uniform slot descriptor pointing into a specific pass and float offset of a compiled
/// WGSL effect graph (`CompiledWgslEffectGraph::uniform_bindings`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectUniformSlotRef {
    /// Logical uniform name (e.g. `"progress"`, `"pointer_pos"`, `"specular_angle_rad"`,
    /// `"TintColor.Color"`).
    pub name: String,
    /// Zero-based pass index inside the compiled WGSL effect graph.
    pub pass_index: usize,
    /// Zero-based `f32` offset inside that pass's uniform buffer.
    pub float_offset: usize,
    /// Maximum number of `f32` elements writable at this slot.
    pub float_count: usize,
}

impl EffectUniformSlotRef {
    /// Creates a new named uniform slot reference.
    pub fn new(
        name: impl Into<String>,
        pass_index: usize,
        float_offset: usize,
        float_count: usize,
    ) -> Self {
        Self {
            name: name.into(),
            pass_index,
            float_offset,
            float_count,
        }
    }
}

/// Target interface implemented by any compiled WGSL effect graph uniform buffer set or
/// GPU material instance that accepts zero-rebuild dynamic uniform writes.
pub trait EffectUniformTarget {
    /// Resolves a logical uniform name to `(pass_index, float_offset, float_count)` once at bind time.
    fn resolve_uniform_slot(&self, name: &str) -> Option<(usize, usize, usize)>;

    /// Writes `values` into `pass_index` starting at `float_offset` without rebuilding any shader
    /// or pipeline. Returns `true` if the write succeeded.
    fn write_uniform_floats(&mut self, pass_index: usize, float_offset: usize, values: &[f32]) -> bool;

    /// Structural pipeline hash of the underlying compiled effect graph (invariant across all
    /// uniform writes).
    fn structural_hash(&self) -> u64 {
        0
    }
}

/// Mutable per-pass uniform buffer table for a compiled WGSL effect graph with dirty-pass
/// bitmask tracking and zero per-frame allocations.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectUniformBufferSet {
    structural_hash: u64,
    pass_buffers: Vec<Vec<f32>>,
    slots: Vec<EffectUniformSlotRef>,
    dirty_pass_mask: u64,
    update_count: u64,
}

impl EffectUniformBufferSet {
    /// Creates a mutable uniform buffer set initialized from a compiled graph's `structural_hash`,
    /// per-pass initial float arrays, and named uniform slot descriptors.
    pub fn new(
        structural_hash: u64,
        pass_buffers: Vec<Vec<f32>>,
        slots: Vec<EffectUniformSlotRef>,
    ) -> Self {
        Self {
            structural_hash,
            pass_buffers,
            slots,
            dirty_pass_mask: 0,
            update_count: 0,
        }
    }

    /// Constructs an [`EffectUniformBufferSet`] from a compiled WGSL effect graph's
    /// `structural_hash`, per-pass initial uniform float slices, and raw `(name, pass_index,
    /// float_offset, float_count)` uniform slot descriptors (bridging
    /// `CompiledWgslEffectGraph::passes` / `uniform_bindings` with zero circular crate
    /// dependencies).
    ///
    /// Out-of-bounds or zero-length slot descriptors are safely filtered out so subsequent
    /// animated writes can never panic or overrun a pass buffer.
    pub fn from_slot_descriptors<'a, P, S>(
        structural_hash: u64,
        initial_pass_uniforms: P,
        slot_descriptors: S,
    ) -> Self
    where
        P: IntoIterator<Item = &'a [f32]>,
        S: IntoIterator<Item = (&'a str, usize, usize, usize)>,
    {
        let pass_buffers: Vec<Vec<f32>> = initial_pass_uniforms
            .into_iter()
            .map(|slice| slice.to_vec())
            .collect();
        let slots: Vec<EffectUniformSlotRef> = slot_descriptors
            .into_iter()
            .filter_map(|(name, pass_index, float_offset, float_count)| {
                let buf = pass_buffers.get(pass_index)?;
                if name.is_empty()
                    || float_count == 0
                    || float_offset.saturating_add(float_count) > buf.len()
                {
                    return None;
                }
                Some(EffectUniformSlotRef::new(name, pass_index, float_offset, float_count))
            })
            .collect();
        Self::new(structural_hash, pass_buffers, slots)
    }

    /// Returns all compiled uniform slot descriptors registered on this buffer set.
    #[inline]
    pub fn slots(&self) -> &[EffectUniformSlotRef] {
        &self.slots
    }

    /// Returns borrowed per-pass `&[f32]` slices ready to pass directly into
    /// `IDrawingContextImplWithEffectGraph::draw_compiled_effect_graph`.
    pub fn pass_slices(&self) -> Vec<&[f32]> {
        self.pass_buffers.iter().map(Vec::as_slice).collect()
    }

    /// Returns the structural pipeline cache hash (never changes when uniforms are updated).
    #[inline]
    pub const fn structural_hash(&self) -> u64 {
        self.structural_hash
    }

    /// Number of compiled passes backed by this buffer set.
    #[inline]
    pub fn pass_count(&self) -> usize {
        self.pass_buffers.len()
    }

    /// Borrows the current `f32` uniform slice for `pass_index`.
    #[inline]
    pub fn pass_floats(&self, pass_index: usize) -> Option<&[f32]> {
        self.pass_buffers.get(pass_index).map(Vec::as_slice)
    }

    /// Borrows the raw little-endian byte view for `pass_index` ready for GPU upload
    /// (`progpu_native_effect_graph_update_pass_uniforms` or `wgpu::Queue::write_buffer`).
    #[inline]
    pub fn pass_bytes(&self, pass_index: usize) -> Option<&[u8]> {
        let floats = self.pass_buffers.get(pass_index)?;
        // SAFETY: `f32` has no padding bytes and any bit pattern is valid to read as `&[u8]`.
        Some(unsafe {
            std::slice::from_raw_parts(
                floats.as_ptr().cast::<u8>(),
                std::mem::size_of_val(floats.as_slice()),
            )
        })
    }

    /// Bitmask of passes modified since the last [`Self::take_dirty_pass_mask`] call
    /// (bit `i` corresponds to `pass_index == i` for `i < 64`).
    #[inline]
    pub const fn dirty_pass_mask(&self) -> u64 {
        self.dirty_pass_mask
    }

    /// Returns and clears the dirty pass bitmask after uploading changed uniform buffers to the GPU.
    #[inline]
    pub fn take_dirty_pass_mask(&mut self) -> u64 {
        let mask = self.dirty_pass_mask;
        self.dirty_pass_mask = 0;
        mask
    }

    /// Total number of successful in-place uniform updates performed without pipeline rebuilds.
    #[inline]
    pub const fn update_count(&self) -> u64 {
        self.update_count
    }

    /// Looks up a named uniform slot descriptor.
    pub fn slot(&self, name: &str) -> Option<&EffectUniformSlotRef> {
        self.slots.iter().find(|s| s.name == name)
    }

    /// Writes `values` into the named slot in-place; returns `false` if unknown or non-finite.
    pub fn write_named_floats(&mut self, name: &str, values: &[f32]) -> bool {
        let Some((pass_index, float_offset, float_count)) = self.resolve_uniform_slot(name) else {
            return false;
        };
        if values.is_empty() || values.len() > float_count {
            return false;
        }
        self.write_uniform_floats(pass_index, float_offset, values)
    }

    /// Reads the current value of a named uniform slot.
    pub fn read_named(&self, name: &str) -> Option<EffectUniformValue> {
        let slot = self.slot(name)?;
        let buf = self.pass_buffers.get(slot.pass_index)?;
        let slice = buf.get(slot.float_offset..slot.float_offset + slot.float_count)?;
        match slice {
            [a] => Some(EffectUniformValue::Float(*a)),
            [a, b] => Some(EffectUniformValue::Vec2([*a, *b])),
            [a, b, c] => Some(EffectUniformValue::Vec3([*a, *b, *c])),
            [a, b, c, d, ..] => Some(EffectUniformValue::Vec4([*a, *b, *c, *d])),
            [] => None,
        }
    }
}

impl EffectUniformTarget for EffectUniformBufferSet {
    fn resolve_uniform_slot(&self, name: &str) -> Option<(usize, usize, usize)> {
        self.slots
            .iter()
            .find(|s| s.name == name)
            .map(|s| (s.pass_index, s.float_offset, s.float_count))
    }

    fn write_uniform_floats(
        &mut self,
        pass_index: usize,
        float_offset: usize,
        values: &[f32],
    ) -> bool {
        let Some(buf) = self.pass_buffers.get_mut(pass_index) else {
            return false;
        };
        if float_offset.saturating_add(values.len()) > buf.len() {
            return false;
        }
        if !values.iter().all(|v| v.is_finite()) {
            return false;
        }
        let dest = &mut buf[float_offset..float_offset + values.len()];
        if dest != values {
            dest.copy_from_slice(values);
            if pass_index < 64 {
                self.dirty_pass_mask |= 1u64 << pass_index;
            } else {
                self.dirty_pass_mask = u64::MAX;
            }
            self.update_count = self.update_count.saturating_add(1);
        }
        true
    }

    fn structural_hash(&self) -> u64 {
        self.structural_hash
    }
}

impl MotionTarget for EffectUniformBufferSet {
    fn target_id(&self) -> &str {
        "EffectUniformBufferSet"
    }

    fn read_property(&self, property: &str) -> Option<MotionValue> {
        self.read_named(property).map(|v| v.to_motion_value())
    }

    fn write_property(&mut self, property: &str, value: &MotionValue) {
        if let Some(u) = EffectUniformValue::from_motion_value(value) {
            let _ = self.write_named_floats(property, u.as_floats());
        }
    }
}

/// Declarative animation track targeting a single named uniform (`f32`, `vec2`, `vec3`, `vec4`,
/// or `MotionColor`) inside a compiled WGSL effect graph.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EffectUniformTrack {
    /// Logical uniform name resolved against the compiled effect graph's uniform slot table.
    pub uniform_name: String,
    /// Underlying `ferroui-motion` keyframe / from-to track.
    pub track: PropertyTrack,
    /// Baseline uniform value used when the track specifies relative or literal endpoints.
    pub base_value: EffectUniformValue,
    /// Active iteration duration in milliseconds.
    pub duration_ms: f64,
    /// Start delay in milliseconds.
    pub delay_ms: f64,
    /// Default easing or spring physics curve.
    pub ease: MotionEase,
    /// Loop specification (`Once`, `Count(n)`, `Infinite`).
    pub loop_spec: LoopSpec,
    /// Alternate direction on odd iterations.
    pub alternate: bool,
    /// Play reversed.
    pub reversed: bool,
}

impl EffectUniformTrack {
    /// Creates a scalar (`f32`) uniform track (e.g. transition `progress`, blur `radius`,
    /// Liquid Glass `specular_angle_rad`).
    pub fn scalar(
        uniform_name: impl Into<String>,
        from: f32,
        to: f32,
        duration_ms: f64,
    ) -> Self {
        let name = uniform_name.into();
        Self {
            track: PropertyTrack::from_to(
                name.clone(),
                MotionValue::Number(f64::from(from)),
                MotionValue::Number(f64::from(to)),
            ),
            uniform_name: name,
            base_value: EffectUniformValue::Float(from),
            duration_ms: duration_ms.max(1.0),
            delay_ms: 0.0,
            ease: MotionEase::default(),
            loop_spec: LoopSpec::Once,
            alternate: false,
            reversed: false,
        }
    }

    /// Creates a `vec2<f32>` uniform track (e.g. interactive pointer position or UV offset).
    pub fn vec2(
        uniform_name: impl Into<String>,
        from: [f32; 2],
        to: [f32; 2],
        duration_ms: f64,
    ) -> Self {
        let name = uniform_name.into();
        Self {
            track: PropertyTrack::from_to(
                name.clone(),
                MotionValue::Vec2([f64::from(from[0]), f64::from(from[1])]),
                MotionValue::Vec2([f64::from(to[0]), f64::from(to[1])]),
            ),
            uniform_name: name,
            base_value: EffectUniformValue::Vec2(from),
            duration_ms: duration_ms.max(1.0),
            delay_ms: 0.0,
            ease: MotionEase::default(),
            loop_spec: LoopSpec::Once,
            alternate: false,
            reversed: false,
        }
    }

    /// Creates a `vec4<f32>` uniform track (e.g. corner radii, shader rect, or RGBA parameters).
    pub fn vec4(
        uniform_name: impl Into<String>,
        from: [f32; 4],
        to: [f32; 4],
        duration_ms: f64,
    ) -> Self {
        let name = uniform_name.into();
        Self {
            track: PropertyTrack::from_to(
                name.clone(),
                MotionValue::Vec4(from.map(f64::from)),
                MotionValue::Vec4(to.map(f64::from)),
            ),
            uniform_name: name,
            base_value: EffectUniformValue::Vec4(from),
            duration_ms: duration_ms.max(1.0),
            delay_ms: 0.0,
            ease: MotionEase::default(),
            loop_spec: LoopSpec::Once,
            alternate: false,
            reversed: false,
        }
    }

    /// Creates a linear-light interpolated RGBA color uniform track.
    pub fn color(
        uniform_name: impl Into<String>,
        from: MotionColor,
        to: MotionColor,
        duration_ms: f64,
    ) -> Self {
        let name = uniform_name.into();
        Self {
            track: PropertyTrack::from_to(
                name.clone(),
                MotionValue::Color(from),
                MotionValue::Color(to),
            ),
            uniform_name: name,
            base_value: EffectUniformValue::Vec4([
                from.r as f32,
                from.g as f32,
                from.b as f32,
                from.a as f32,
            ]),
            duration_ms: duration_ms.max(1.0),
            delay_ms: 0.0,
            ease: MotionEase::default(),
            loop_spec: LoopSpec::Once,
            alternate: false,
            reversed: false,
        }
    }

    /// Creates a spring-physics scalar uniform track whose duration automatically matches the
    /// spring's analytical settling duration.
    pub fn spring_scalar(
        uniform_name: impl Into<String>,
        from: f32,
        to: f32,
        spring: SpringConfig,
    ) -> Self {
        let duration_ms = spring.settling_duration_ms().max(1.0);
        Self::scalar(uniform_name, from, to, duration_ms).with_ease(MotionEase::Spring(spring))
    }

    /// Creates a spring-physics `vec2<f32>` uniform track (ideal for damped pointer-tracking
    /// Liquid Glass specular highlights or ripple origins).
    pub fn spring_vec2(
        uniform_name: impl Into<String>,
        from: [f32; 2],
        to: [f32; 2],
        spring: SpringConfig,
    ) -> Self {
        let duration_ms = spring.settling_duration_ms().max(1.0);
        Self::vec2(uniform_name, from, to, duration_ms).with_ease(MotionEase::Spring(spring))
    }

    /// Wraps an existing `ferroui-motion` [`PropertyTrack`] as an [`EffectUniformTrack`].
    pub fn from_property_track(
        track: PropertyTrack,
        base_value: EffectUniformValue,
        duration_ms: f64,
        delay_ms: f64,
        ease: MotionEase,
    ) -> Self {
        let uniform_name = track.property.clone();
        Self {
            uniform_name,
            track,
            base_value,
            duration_ms: duration_ms.max(1.0),
            delay_ms: delay_ms.max(0.0),
            ease,
            loop_spec: LoopSpec::Once,
            alternate: false,
            reversed: false,
        }
    }

    /// Sets the easing or spring curve for this uniform track.
    pub fn with_ease(mut self, ease: MotionEase) -> Self {
        self.ease = ease;
        self
    }

    /// Sets the start delay in milliseconds.
    pub fn with_delay(mut self, delay_ms: f64) -> Self {
        self.delay_ms = delay_ms.max(0.0);
        self
    }

    /// Sets the loop specification.
    pub fn with_loop(mut self, loop_spec: LoopSpec) -> Self {
        self.loop_spec = loop_spec;
        self
    }

    /// Enables alternating direction on repeated iterations.
    pub fn with_alternate(mut self, alternate: bool) -> Self {
        self.alternate = alternate;
        self
    }

    /// Reverses playback direction.
    pub fn with_reversed(mut self, reversed: bool) -> Self {
        self.reversed = reversed;
        self
    }

    /// Total finite span (`delay_ms + duration_ms`) for one iteration.
    #[inline]
    pub fn single_span_ms(&self) -> f64 {
        self.delay_ms + self.duration_ms
    }

    /// Samples this track at `time_ms` with zero heap allocations on `FromTo`, `Literal`,
    /// and pre-sorted `Keyframes` tracks.
    pub fn sample_at(&self, time_ms: f64) -> EffectUniformValue {
        if !time_ms.is_finite() {
            return self.base_value;
        }
        let params = ResolvedPlaybackParams {
            duration_ms: self.duration_ms.max(1.0),
            delay_ms: self.delay_ms.max(0.0),
            ease: MotionEase::Linear(Vec::new()),
            loop_spec: self.loop_spec,
            loop_delay_ms: 0.0,
            alternate: self.alternate,
            muted: false,
            reversed: self.reversed,
            autoplay: AutoplayMode::True,
            playback_ease: None,
            playback_rate: 1.0,
            frame_rate: 240.0,
            composition: CompositionMode::Replace,
        };
        let (progress, _iter, _completed) = evaluate_iteration_progress(time_ms, &params);
        let base_mv = self.base_value.to_motion_value();
        let sampled = self
            .track
            .sample_progress(progress, &base_mv, &self.ease, 0, 1);
        EffectUniformValue::from_motion_value(&sampled).unwrap_or(self.base_value)
    }
}

/// Pre-resolved uniform track inside an [`AnimatedEffectUniformBinding`] so every frame tick
/// writes directly into `(pass_index, float_offset)` with `O(1)` cost and zero string hashing.
#[derive(Clone, Debug)]
struct BoundUniformTrack {
    track: EffectUniformTrack,
    pass_index: usize,
    float_offset: usize,
    float_count: usize,
    interactive_override: Option<EffectUniformValue>,
}

/// Live animation binding connecting `ferroui-motion` tracks, `MotionAnimation`s, or
/// `MotionTimeline`s to a compiled WGSL effect graph's dynamic uniform buffers.
///
/// Pre-resolves every uniform slot at creation time so per-frame sampling (`sample_into` /
/// `advance`) mutates GPU uniform buffers in place with **zero** heap allocations, **zero**
/// `ImmutableCustomEffect` clones, and **zero** shader/pipeline recompilations.
#[derive(Clone, Debug)]
pub struct AnimatedEffectUniformBinding {
    bound_tracks: Vec<BoundUniformTrack>,
    total_duration_ms: f64,
    current_time_ms: f64,
    playback_rate: f64,
    paused: bool,
    structural_hash: u64,
}

impl AnimatedEffectUniformBinding {
    /// Binds an explicit list of [`EffectUniformTrack`]s against `target`, pre-resolving each
    /// track's `(pass_index, float_offset, float_count)`. Tracks whose names do not exist on
    /// `target` are cleanly skipped.
    pub fn bind(
        tracks: impl IntoIterator<Item = EffectUniformTrack>,
        target: &dyn EffectUniformTarget,
    ) -> Self {
        let mut bound_tracks = Vec::new();
        let mut total_duration_ms = 1.0_f64;
        for track in tracks {
            if track.track.muted {
                continue;
            }
            if let Some((pass_index, float_offset, float_count)) =
                target.resolve_uniform_slot(&track.uniform_name)
            {
                if track.base_value.component_count() <= float_count {
                    total_duration_ms = total_duration_ms.max(track.single_span_ms());
                    bound_tracks.push(BoundUniformTrack {
                        track,
                        pass_index,
                        float_offset,
                        float_count,
                        interactive_override: None,
                    });
                }
            }
        }
        Self {
            bound_tracks,
            total_duration_ms,
            current_time_ms: 0.0,
            playback_rate: 1.0,
            paused: false,
            structural_hash: target.structural_hash(),
        }
    }

    /// Compiles a [`MotionAnimation`]'s tracks directly onto matching named uniform slots on `target`.
    pub fn from_animation(
        animation: &MotionAnimation,
        defaults: &MotionDefaults,
        target: &dyn EffectUniformTarget,
    ) -> Self {
        let resolved = animation.params.resolve(defaults, 0, 1);
        if resolved.muted {
            return Self::bind(std::iter::empty(), target);
        }
        let mut tracks = Vec::with_capacity(animation.tracks.len());
        for track in &animation.tracks {
            if track.muted {
                continue;
            }
            let Some((_, _, float_count)) = target.resolve_uniform_slot(&track.property) else {
                continue;
            };
            let base = default_uniform_for_count(float_count);
            let duration_ms = match &track.duration {
                ParamValue::Override(t) => t.evaluate(0, 1).max(1.0),
                ParamValue::Inherited => resolved.duration_ms.max(1.0),
            };
            let delay_ms = match &track.delay {
                ParamValue::Override(t) => t.evaluate(0, 1).max(0.0),
                ParamValue::Inherited => resolved.delay_ms.max(0.0),
            };
            let ease = track.ease.resolve(&resolved.ease).clone();
            let uniform_track =
                EffectUniformTrack::from_property_track(track.clone(), base, duration_ms, delay_ms, ease)
                    .with_loop(resolved.loop_spec)
                    .with_alternate(resolved.alternate)
                    .with_reversed(resolved.reversed);
            tracks.push(uniform_track);
        }
        let mut binding = Self::bind(tracks, target);
        binding.playback_rate = resolved.playback_rate;
        binding
    }

    /// Compiles an entire [`MotionTimeline`] onto matching named uniform slots on `target`,
    /// preserving staggered offsets, labels, easings, and springs across all entries.
    pub fn from_timeline(
        timeline: &MotionTimeline,
        target: &dyn EffectUniformTarget,
    ) -> Self {
        let spans = timeline.resolve_spans();
        let mut tracks = Vec::new();
        for (entry, span) in timeline.entries.iter().zip(spans.iter()) {
            let TimelineEntry::Animation { animation, .. } = entry else {
                continue;
            };
            if span.muted {
                continue;
            }
            let resolved = animation.params.resolve(&timeline.defaults, 0, 1);
            if resolved.muted {
                continue;
            }
            for track in &animation.tracks {
                if track.muted {
                    continue;
                }
                let Some((_, _, float_count)) = target.resolve_uniform_slot(&track.property) else {
                    continue;
                };
                let base = default_uniform_for_count(float_count);
                let duration_ms = match &track.duration {
                    ParamValue::Override(t) => t.evaluate(0, 1).max(1.0),
                    ParamValue::Inherited => resolved.duration_ms.max(1.0),
                };
                let delay_ms = span.start_ms
                    + match &track.delay {
                        ParamValue::Override(t) => t.evaluate(0, 1).max(0.0),
                        ParamValue::Inherited => resolved.delay_ms.max(0.0),
                    };
                let ease = track.ease.resolve(&resolved.ease).clone();
                let uniform_track = EffectUniformTrack::from_property_track(
                    track.clone(),
                    base,
                    duration_ms,
                    delay_ms,
                    ease,
                )
                .with_loop(resolved.loop_spec)
                .with_alternate(resolved.alternate)
                .with_reversed(resolved.reversed);
                tracks.push(uniform_track);
            }
        }
        let mut binding = Self::bind(tracks, target);
        binding.total_duration_ms = binding.total_duration_ms.max(timeline.total_duration_ms());
        binding
    }

    /// Number of bound uniform tracks actively driving slots on the effect graph.
    #[inline]
    pub fn bound_track_count(&self) -> usize {
        self.bound_tracks.len()
    }

    /// Structural pipeline hash captured at bind time.
    #[inline]
    pub const fn structural_hash(&self) -> u64 {
        self.structural_hash
    }

    /// Total duration of all bound uniform tracks in milliseconds.
    #[inline]
    pub const fn total_duration_ms(&self) -> f64 {
        self.total_duration_ms
    }

    /// Current playback time in milliseconds.
    #[inline]
    pub const fn current_time_ms(&self) -> f64 {
        self.current_time_ms
    }

    /// Normalized playback progress in `[0.0, 1.0]`.
    #[inline]
    pub fn progress(&self) -> f64 {
        (self.current_time_ms / self.total_duration_ms.max(1.0)).clamp(0.0, 1.0)
    }

    /// Resumes playback.
    #[inline]
    pub fn play(&mut self) {
        self.paused = false;
    }

    /// Pauses playback.
    #[inline]
    pub fn pause(&mut self) {
        self.paused = true;
    }

    /// Returns `true` when paused.
    #[inline]
    pub const fn is_paused(&self) -> bool {
        self.paused
    }

    /// Sets the playback rate multiplier (clamped to finite non-negative values).
    #[inline]
    pub fn set_playback_rate(&mut self, rate: f64) {
        if rate.is_finite() && rate >= 0.0 {
            self.playback_rate = rate;
        }
    }

    /// Returns the current playback rate multiplier.
    #[inline]
    pub const fn playback_rate(&self) -> f64 {
        self.playback_rate
    }

    /// Returns `true` if all non-infinite tracks have reached or passed their end time.
    pub fn is_complete(&self) -> bool {
        self.bound_tracks.iter().all(|b| {
            !matches!(b.track.loop_spec, LoopSpec::Infinite)
                && self.current_time_ms >= b.track.single_span_ms()
        })
    }

    /// Sets an immediate interactive override on a bound uniform (e.g. pointer coordinates or
    /// interactive Liquid Glass `specular_angle_rad` tilt) without reallocating or recompiling.
    pub fn set_interactive_override(&mut self, uniform_name: &str, value: Option<EffectUniformValue>) -> bool {
        let mut updated = false;
        for bound in &mut self.bound_tracks {
            if bound.track.uniform_name == uniform_name {
                if let Some(v) = value {
                    if v.component_count() <= bound.float_count && v.is_finite() {
                        bound.interactive_override = Some(v);
                        updated = true;
                    }
                } else {
                    bound.interactive_override = None;
                    updated = true;
                }
            }
        }
        updated
    }

    /// Seeks to `time_ms` and writes all bound uniforms into `target` in-place with zero heap
    /// allocations. Returns the number of uniform slots written.
    pub fn seek_into(&mut self, time_ms: f64, target: &mut dyn EffectUniformTarget) -> usize {
        self.current_time_ms = time_ms.max(0.0);
        self.sample_into(self.current_time_ms, target)
    }

    /// Advances playback by `dt_ms` (when not paused) and writes all bound uniforms into `target`
    /// in-place with zero heap allocations. Returns the number of uniform slots written.
    pub fn advance(&mut self, dt_ms: f64, target: &mut dyn EffectUniformTarget) -> usize {
        if !self.paused && dt_ms.is_finite() && dt_ms > 0.0 {
            self.current_time_ms += dt_ms * self.playback_rate;
        }
        self.sample_into(self.current_time_ms, target)
    }

    /// Samples every bound track at `time_ms` and writes directly into `target`'s pre-resolved
    /// pass uniform buffers without allocating or triggering shader recompilation.
    pub fn sample_into(&self, time_ms: f64, target: &mut dyn EffectUniformTarget) -> usize {
        let mut written = 0usize;
        for bound in &self.bound_tracks {
            let value = bound
                .interactive_override
                .unwrap_or_else(|| bound.track.sample_at(time_ms));
            let floats = value.as_floats();
            if floats.len() <= bound.float_count
                && target.write_uniform_floats(bound.pass_index, bound.float_offset, floats)
            {
                written += 1;
            }
        }
        written
    }
}

fn default_uniform_for_count(float_count: usize) -> EffectUniformValue {
    match float_count {
        1 => EffectUniformValue::Float(0.0),
        2 => EffectUniformValue::Vec2([0.0; 2]),
        3 => EffectUniformValue::Vec3([0.0; 3]),
        _ => EffectUniformValue::Vec4([0.0; 4]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::TimePosition;

    fn sample_effect_buffer_set() -> EffectUniformBufferSet {
        // Simulates a 2-pass compiled WGSL effect graph:
        // Pass 0: transition / pointer uniform buffer (12 floats = 3 vec4s)
        //   slot "progress"           at pass 0, float_offset 5, count 1
        //   slot "pointer_pos"        at pass 0, float_offset 6, count 2
        //   slot "tint_color"         at pass 0, float_offset 8, count 4
        // Pass 1: Liquid Glass pass uniform buffer (44 floats = 11 vec4s)
        //   slot "specular_angle_rad" at pass 1, float_offset 20, count 1
        EffectUniformBufferSet::new(
            0xA1B2_C3D4_E5F6_0718,
            vec![vec![0.0_f32; 12], vec![0.0_f32; 44]],
            vec![
                EffectUniformSlotRef::new("progress", 0, 5, 1),
                EffectUniformSlotRef::new("pointer_pos", 0, 6, 2),
                EffectUniformSlotRef::new("tint_color", 0, 8, 4),
                EffectUniformSlotRef::new("specular_angle_rad", 1, 20, 1),
            ],
        )
    }

    #[test]
    fn transition_progress_and_spring_specular_update_uniforms_without_rebuilds() {
        let mut buffers = sample_effect_buffer_set();
        let initial_hash = buffers.structural_hash();

        let progress_track = EffectUniformTrack::scalar("progress", 0.0, 1.0, 400.0)
            .with_ease(MotionEase::LinearSimple());
        let specular_track = EffectUniformTrack::spring_scalar(
            "specular_angle_rad",
            -1.1,
            0.8,
            SpringConfig::perceived(0.35, 500.0),
        );

        let mut binding = AnimatedEffectUniformBinding::bind([progress_track, specular_track], &buffers);
        assert_eq!(binding.bound_track_count(), 2);
        assert_eq!(binding.structural_hash(), initial_hash);

        // Scrub to midpoint of transition (200 ms -> progress == 0.5).
        let written = binding.seek_into(200.0, &mut buffers);
        assert_eq!(written, 2);
        assert!((buffers.pass_floats(0).unwrap()[5] - 0.5).abs() < 1e-4);
        assert_eq!(buffers.dirty_pass_mask(), 0b11);
        assert_eq!(buffers.take_dirty_pass_mask(), 0b11);
        assert_eq!(buffers.dirty_pass_mask(), 0);

        // Advance to end so both transition and spring settle.
        binding.seek_into(binding.total_duration_ms() + 100.0, &mut buffers);
        assert!((buffers.pass_floats(0).unwrap()[5] - 1.0).abs() < 1e-4);
        assert!((buffers.pass_floats(1).unwrap()[20] - 0.8).abs() < 1e-3);
        assert!(binding.is_complete());

        // Structural hash stays strictly invariant across all uniform animations.
        assert_eq!(buffers.structural_hash(), initial_hash);
        assert_eq!(buffers.pass_bytes(0).unwrap().len(), 12 * 4);
        assert_eq!(buffers.pass_bytes(1).unwrap().len(), 44 * 4);
    }

    #[test]
    fn timeline_drives_vec2_pointer_and_vec4_color_uniforms_with_overrides() {
        let mut buffers = sample_effect_buffer_set();
        let mut tl = MotionTimeline::new("GlassInteraction");
        tl.add_animation(
            MotionAnimation::new("PointerSweep", "Glass")
                .with_duration(300.0)
                .with_ease(MotionEase::LinearSimple())
                .with_track(PropertyTrack::from_to(
                    "pointer_pos",
                    MotionValue::Vec2([0.0, 0.0]),
                    MotionValue::Vec2([200.0, 100.0]),
                )),
            TimePosition::Absolute(0.0),
        )
        .add_animation(
            MotionAnimation::new("TintShift", "Glass")
                .with_duration(200.0)
                .with_ease(MotionEase::LinearSimple())
                .with_track(PropertyTrack::from_to(
                    "tint_color",
                    MotionValue::Vec4([0.2, 0.4, 0.6, 0.5]),
                    MotionValue::Vec4([0.8, 0.6, 0.4, 1.0]),
                )),
            TimePosition::Absolute(100.0),
        );

        let mut binding = AnimatedEffectUniformBinding::from_timeline(&tl, &buffers);
        assert_eq!(binding.bound_track_count(), 2);

        // At t = 150ms: pointer_pos is halfway ([100, 50]); tint_color is 25% through [100..300ms].
        binding.seek_into(150.0, &mut buffers);
        let p0 = buffers.pass_floats(0).unwrap();
        assert!((p0[6] - 100.0).abs() < 1e-3);
        assert!((p0[7] - 50.0).abs() < 1e-3);
        assert!((p0[8] - 0.35).abs() < 1e-3);
        assert!((p0[11] - 0.625).abs() < 1e-3);

        // Live interactive pointer override takes precedence immediately without rebuilding.
        assert!(binding.set_interactive_override(
            "pointer_pos",
            Some(EffectUniformValue::Vec2([320.0, 240.0]))
        ));
        binding.advance(16.0, &mut buffers);
        let p0 = buffers.pass_floats(0).unwrap();
        assert_eq!(p0[6], 320.0);
        assert_eq!(p0[7], 240.0);

        // Clearing override returns control to the timeline smoothly.
        assert!(binding.set_interactive_override("pointer_pos", None));
        binding.seek_into(300.0, &mut buffers);
        let p0 = buffers.pass_floats(0).unwrap();
        assert!((p0[6] - 200.0).abs() < 1e-3);
        assert!((p0[7] - 100.0).abs() < 1e-3);
    }

    #[test]
    fn rejects_non_finite_writes_and_out_of_range_slots() {
        let mut buffers = sample_effect_buffer_set();
        assert!(!buffers.write_named_floats("progress", &[f32::NAN]));
        assert!(!buffers.write_named_floats("progress", &[1.0, 2.0]));
        assert!(!buffers.write_named_floats("nonexistent", &[1.0]));
        assert_eq!(buffers.update_count(), 0);
        assert_eq!(buffers.dirty_pass_mask(), 0);
    }

    #[test]
    fn from_slot_descriptors_constructs_buffer_set_and_filters_invalid_bindings() {
        let pass0 = [1.0_f32, 0.0, 0.0, 0.0, 0.5, 0.25, 0.0, 1.0];
        let pass1 = [0.0_f32; 12];
        let mut buffers = EffectUniformBufferSet::from_slot_descriptors(
            0xDEAD_BEEF_1234_5678,
            [pass0.as_slice(), pass1.as_slice()],
            [
                ("Blur.Amount", 0, 4, 1),
                ("Tint.Color", 1, 4, 4),
                ("Bad.OutOfRangePass", 9, 0, 1),
                ("Bad.OutOfRangeOffset", 0, 6, 4),
                ("Bad.ZeroCount", 0, 0, 0),
                ("", 0, 0, 1),
            ],
        );
        assert_eq!(buffers.structural_hash(), 0xDEAD_BEEF_1234_5678);
        assert_eq!(buffers.pass_count(), 2);
        assert_eq!(buffers.slots().len(), 2);
        assert_eq!(buffers.read_named("Blur.Amount"), Some(EffectUniformValue::Float(0.5)));

        let track = EffectUniformTrack::scalar("Blur.Amount", 0.5, 12.5, 200.0)
            .with_ease(MotionEase::LinearSimple());
        let mut binding = AnimatedEffectUniformBinding::bind([track], &buffers);
        binding.seek_into(100.0, &mut buffers);
        let slices = buffers.pass_slices();
        assert_eq!(slices.len(), 2);
        assert!((slices[0][4] - 6.5).abs() < 1e-4);
        assert_eq!(buffers.take_dirty_pass_mask(), 0b01);
    }
}
