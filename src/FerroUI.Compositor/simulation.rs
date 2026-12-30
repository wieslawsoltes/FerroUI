//! Public composition-engine simulation contract.
//!
//! This module defines a domain-agnostic simulation pipeline integrated directly
//! into FerroUI's [`Compositor`] and visual/effect pipeline:
//!
//! - [`ICompositionSimulation`] is implemented by any simulation engine — rigid-body
//!   or soft-body physics (such as `ferroui-physics`), spring/inertia choreography,
//!   harmonic wave fields, audio-reactive visualizers, particle systems, or custom
//!   procedural simulations.
//! - [`Compositor::register_simulation`] binds a simulation to the compositor's frame
//!   clock (`MediaContext` animation frames), stepping right before each composition
//!   batch commit and automatically idling when all simulations report
//!   [`SimulationStepResult::Idle`].
//! - [`SimulationVisualPatch`] applies per-frame transform, opacity, and GPU
//!   shader/effect updates ([`IImmutableEffect`] / [`ImmutableCustomEffect`]) directly
//!   to either a pure [`CompositionVisual`] or any UI-tree [`Visual`] (via
//!   [`ElementComposition::get_element_visual`]) without triggering layout passes.
//! - [`HarmonicWaveSimulation`] ships as a built-in, zero-physics reference mode
//!   demonstrating multi-mode extensibility directly inside `ferroui-base`.

use super::{CompositionVisual, Compositor};
use crate::media::effects::{CustomEffect, EffectExtensions, IImmutableEffect, ImmutableCustomEffect};
use crate::Vector3D;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

/// Unique identifier for a simulation registered with a [`Compositor`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SimulationId(u64);

impl SimulationId {
    /// Raw numeric identifier.
    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

impl fmt::Display for SimulationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "sim#{}", self.0)
    }
}

/// High-level simulation mode tag reported by an [`ICompositionSimulation`].
///
/// The composition simulation contract is intentionally open-ended: physics is one
/// first-class mode alongside spring choreography, harmonic wave fields, audio
/// reactivity, particle systems, and arbitrary custom modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SimulationMode {
    /// Rigid-body, soft-body, cloth, fluid, or constraint physics simulation.
    Physics,
    /// Spring, damper, and inertial UI choreography.
    SpringDynamics,
    /// Procedural harmonic / wave / orbital visual motion.
    Harmonic,
    /// Audio-reactive visual and shader modulation.
    AudioReactive,
    /// Particle, flocking, or field-driven simulation.
    Particles,
    /// Domain-specific custom mode provided by an external crate or application.
    Custom(&'static str),
}

impl SimulationMode {
    /// Human-readable label for telemetry, tooling, and diagnostics.
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Physics => "Physics",
            Self::SpringDynamics => "Spring Dynamics",
            Self::Harmonic => "Harmonic Wave",
            Self::AudioReactive => "Audio Reactive",
            Self::Particles => "Particles",
            Self::Custom(name) => name,
        }
    }
}

impl fmt::Display for SimulationMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Timing metadata for a single composition simulation step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SimulationFrame {
    /// Clamped frame delta time in seconds (`> 0.0`).
    pub dt: f64,
    /// Total elapsed time on the compositor clock.
    pub elapsed: Duration,
    /// Monotonically increasing simulation frame counter for this compositor.
    pub frame_index: u64,
}

/// Lifecycle hint returned by [`ICompositionSimulation::step`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimulationStepResult {
    /// The simulation is still in motion; keep scheduling compositor frames.
    Active,
    /// The simulation has reached equilibrium; stop scheduling frames until
    /// woken via [`CompositionSimulationHandle::wake`] or
    /// [`Compositor::wake_simulations`].
    Idle,
}

/// How a [`SimulationVisualPatch`] updates the visual's effect / GPU shader slot.
#[derive(Clone, Default)]
pub enum SimulationEffectUpdate {
    /// Leave the visual's current effect untouched.
    #[default]
    Keep,
    /// Clear the visual's effect (`None`).
    Clear,
    /// Apply or update an immutable effect (including GPU WGSL/SkSL [`ImmutableCustomEffect`]).
    Set(Arc<dyn IImmutableEffect>),
}

impl fmt::Debug for SimulationEffectUpdate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Keep => f.write_str("Keep"),
            Self::Clear => f.write_str("Clear"),
            Self::Set(_) => f.write_str("Set(<IImmutableEffect>)"),
        }
    }
}

/// Per-frame visual & shader state written by an [`ICompositionSimulation`] to a
/// [`CompositionVisual`] or UI-tree [`Visual`].
///
/// Only populated (`Some`) fields are written, allowing multiple properties or
/// layout-managed properties (such as `offset`) to compose cleanly without fighting
/// FerroUI's layout engine.
#[derive(Clone, Debug, Default)]
pub struct SimulationVisualPatch {
    /// Composition-layer translation in DIPs (additive with layout `offset`, zero layout cost).
    pub translation: Option<Vector3D>,
    /// Composition-layer offset in DIPs (useful for pure `CompositionVisual` trees).
    pub offset: Option<Vector3D>,
    /// Rotation angle around Z in radians (rotates around `center_point`).
    pub rotation_angle: Option<f32>,
    /// Scale vector around `center_point`.
    pub scale: Option<Vector3D>,
    /// Transform pivot in local coordinates.
    pub center_point: Option<Vector3D>,
    /// Visual opacity (`0.0..=1.0`).
    pub opacity: Option<f32>,
    /// Optional effect / GPU shader update for this visual.
    pub effect: SimulationEffectUpdate,
}

impl SimulationVisualPatch {
    /// Creates an empty patch (no-op until fields are configured).
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets 2D/3D composition translation (additive with layout position).
    #[inline]
    pub fn with_translation(mut self, x: f64, y: f64, z: f64) -> Self {
        self.translation = Some(Vector3D::new(x, y, z));
        self
    }

    /// Sets 2D composition translation (`z = 0`).
    #[inline]
    pub fn with_translation_2d(self, x: f64, y: f64) -> Self {
        self.with_translation(x, y, 0.0)
    }

    /// Sets composition offset directly (typically for pure `CompositionVisual` nodes).
    #[inline]
    pub fn with_offset(mut self, x: f64, y: f64, z: f64) -> Self {
        self.offset = Some(Vector3D::new(x, y, z));
        self
    }

    /// Sets rotation angle in radians around the visual's center point.
    #[inline]
    pub fn with_rotation_angle(mut self, radians: f32) -> Self {
        self.rotation_angle = Some(radians);
        self
    }

    /// Sets scale around the visual's center point.
    #[inline]
    pub fn with_scale(mut self, sx: f64, sy: f64, sz: f64) -> Self {
        self.scale = Some(Vector3D::new(sx, sy, sz));
        self
    }

    /// Sets 2D scale (`sz = 1.0`).
    #[inline]
    pub fn with_scale_2d(self, sx: f64, sy: f64) -> Self {
        self.with_scale(sx, sy, 1.0)
    }

    /// Sets the transform pivot in local visual coordinates.
    #[inline]
    pub fn with_center_point(mut self, x: f64, y: f64, z: f64) -> Self {
        self.center_point = Some(Vector3D::new(x, y, z));
        self
    }

    /// Sets visual opacity (`0.0..=1.0`).
    #[inline]
    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = Some(opacity.clamp(0.0, 1.0));
        self
    }

    /// Sets an immutable effect (including GPU shaders) on the visual.
    #[inline]
    pub fn with_effect(mut self, effect: Arc<dyn IImmutableEffect>) -> Self {
        self.effect = SimulationEffectUpdate::Set(effect);
        self
    }

    /// Convenience helper wrapping any [`CustomEffect`] value into an
    /// [`ImmutableCustomEffect`] snapshot for GPU/CPU shader execution.
    #[inline]
    pub fn with_custom_effect<E: CustomEffect>(self, effect: E) -> Self {
        crate::ensure_compositor_hooks();
        let immutable: Arc<dyn IImmutableEffect> = Arc::new(ImmutableCustomEffect::new(effect));
        self.with_effect(immutable)
    }

    /// Clears any effect currently attached to the visual.
    #[inline]
    pub fn without_effect(mut self) -> Self {
        self.effect = SimulationEffectUpdate::Clear;
        self
    }

    /// Applies this patch directly to a [`CompositionVisual`].
    pub fn apply_to_composition_visual(&self, target: &CompositionVisual) {
        let effect = self.prepare_effect_update(target);
        self.apply_prepared_to_composition_visual(target, &effect);
    }

    /// Structural effect equality is application code and can reenter another
    /// simulation. Evaluate it before claiming any fields, and do not reuse its
    /// answer if that callback replaced the effect it compared.
    pub fn prepare_effect_update(&self, target: &CompositionVisual) -> SimulationEffectUpdate {
        let SimulationEffectUpdate::Set(effect) = &self.effect else {
            return self.effect.clone();
        };
        let current = target.effect();
        if current.as_ref().is_some_and(|current| Arc::ptr_eq(current, effect)) {
            return SimulationEffectUpdate::Keep;
        }
        let equal = EffectExtensions::effect_equals(current.as_deref(), Some(effect.as_ref()));
        let after = target.effect();
        let unchanged = match (&current, &after) {
            (Some(before), Some(after)) => Arc::ptr_eq(before, after),
            (None, None) => true,
            _ => false,
        };
        if (equal && unchanged) || after.as_ref().is_some_and(|after| Arc::ptr_eq(after, effect)) {
            SimulationEffectUpdate::Keep
        } else {
            SimulationEffectUpdate::Set(effect.clone())
        }
    }

    /// All effect callbacks have finished. The generated composition setters
    /// compare effect identity, so claim/write/record can now run together.
    pub fn apply_prepared_to_composition_visual(
        &self,
        target: &CompositionVisual,
        effect: &SimulationEffectUpdate,
    ) {
        if let Some(center) = self.center_point {
            if target.center_point() != center {
                target.set_center_point(center);
            }
        }
        if let Some(offset) = self.offset {
            if target.offset() != offset {
                target.set_offset(offset);
            }
        }
        if let Some(translation) = self.translation {
            if target.translation() != translation {
                target.set_translation(translation);
            }
        }
        if let Some(angle) = self.rotation_angle {
            if (target.rotation_angle() - angle).abs() > 1e-6 {
                target.set_rotation_angle(angle);
            }
        }
        if let Some(scale) = self.scale {
            if target.scale() != scale {
                target.set_scale(scale);
            }
        }
        if let Some(opacity) = self.opacity {
            if (target.opacity() - opacity).abs() > 1e-5 {
                target.set_opacity(opacity);
            }
        }
        match effect {
            SimulationEffectUpdate::Keep => {}
            SimulationEffectUpdate::Clear => {
                if target.visual_props().has_effect() {
                    target.set_effect(None);
                }
            }
            SimulationEffectUpdate::Set(effect) => {
                target.set_effect(Some(effect.clone()));
            }
        }
    }

    /// Applies this patch to a UI-layer visual implementing [`ISimulationVisual`]:
    ///
    /// - Composition transforms (`center_point`, `translation`, `rotation_angle`,
    ///   `scale`, `offset`, `opacity`) are written directly to the backing
    ///   [`CompositionVisual`] so no UI layout pass is triggered.
    /// - Effect / GPU shader updates are written directly to the backing
    ///   [`CompositionVisual`] with `simulation_effect_override` enabled, avoiding
    ///   UI-thread draw-list re-recording and property-store allocations while
    ///   preventing unrelated control repaints from clobbering the simulation's
    ///   live shader. Clearing restores the visual's styled effect.
    ///
    /// Returns `true` if the visual currently has a backing [`CompositionVisual`].
    pub fn apply_to_visual(&self, visual: &dyn ISimulationVisual) -> bool {
        let Some(comp) = visual.simulation_composition_visual() else {
            return false;
        };

        let mut applied = self.clone();
        if matches!(applied.effect, SimulationEffectUpdate::Clear) {
            let had_override = comp.has_simulation_effect_override();
            comp.restore_simulation_properties_with(0, CompositionVisual::SIMULATION_EFFECT, |restore| {
                visual.update_simulation_restore_patch(restore);
            });
            if !had_override {
                comp.restore_unowned_simulation_effect(visual.simulation_styled_effect());
            }
            applied.effect = SimulationEffectUpdate::Keep;
        }

        // Equal values still transfer ownership. Prepare user effect callbacks
        // first, then claim/write/record only the supplied fields together.
        let effect = applied.prepare_effect_update(&comp);
        if comp.is_disposed() {
            return false;
        }
        comp.claim_simulation_property_overrides(&applied);
        applied.apply_prepared_to_composition_visual(&comp, &effect);
        comp.record_simulation_properties(&applied, 0);
        true
    }
}

/// Bridge implemented by UI-layer visuals (`ferroui_base::Visual`) so
/// [`SimulationVisualPatch::apply_to_visual`] and [`CompositionSimulationContext::apply_visual`]
/// can drive UI visuals without `ferroui-compositor` depending on `ferroui-base`.
pub trait ISimulationVisual {
    /// Returns the backing [`CompositionVisual`] for this UI visual, if attached.
    fn simulation_composition_visual(&self) -> Option<Rc<CompositionVisual>>;
    /// Returns the current styled effect on this UI visual, if any.
    fn simulation_styled_effect(&self) -> Option<Rc<dyn crate::media::effects::IEffect>>;
    /// Updates `restore` with the visual's current layout/facade/styled values
    /// before releasing simulation-owned properties.
    fn update_simulation_restore_patch(&self, restore: &mut SimulationVisualPatch);
}

/// Target that can accept a [`SimulationVisualPatch`] inside [`CompositionSimulationContext::apply`].
pub trait ISimulationTarget {
    /// Applies `patch` to this target, returning `true` when the visual is
    /// attached and updated.
    fn apply_simulation_patch(&self, patch: &SimulationVisualPatch) -> bool;
}

impl ISimulationTarget for CompositionVisual {
    #[inline]
    fn apply_simulation_patch(&self, patch: &SimulationVisualPatch) -> bool {
        patch.apply_to_composition_visual(self);
        true
    }
}

impl ISimulationTarget for Rc<CompositionVisual> {
    #[inline]
    fn apply_simulation_patch(&self, patch: &SimulationVisualPatch) -> bool {
        patch.apply_to_composition_visual(self);
        true
    }
}

/// Reversible per-property simulation lease that can apply patches to target `T`
/// inside [`CompositionSimulationContext::apply_leased`].
pub trait ISimulationLease<T: ?Sized> {
    /// Applies `patch` to `target` under this lease, returning `true` when updated.
    fn apply_leased_patch(&mut self, target: &T, patch: &SimulationVisualPatch) -> bool;
}

const SIMULATION_EFFECT_BIT: u8 = 1 << 6;
const SIMULATION_ALL_BITS: u8 = (1 << 7) - 1;

/// Allocated only while a composition visual has simulated properties. A shared
/// baseline survives handoffs between simulations; only the last writer owns a
/// field. Ordinary composition visuals carry no per-property ownership arrays.
#[derive(Default)]
pub struct SimulationPropertyState {
    baseline: SimulationVisualPatch,
    last: SimulationVisualPatch,
    owners: [usize; 7],
}

impl CompositionVisual {
    pub const SIMULATION_EFFECT: u8 = SIMULATION_EFFECT_BIT;
    pub const SIMULATION_ALL: u8 = SIMULATION_ALL_BITS;

    /// Keep the shared handoff baseline alive while effect snapshot/equality
    /// callbacks run. A nested lease can take over even without changing the
    /// value; only fields still owned and untouched after those callbacks restore.
    pub fn restore_simulation_properties_with(
        &self,
        owner: usize,
        mask: u8,
        customize: impl FnOnce(&mut SimulationVisualPatch),
    ) {
        if self.is_disposed() {
            // Release captured effects even when an inspector retains the backing.
            self.take_simulation_properties(owner, mask);
            return;
        }
        let mut restore = self.collect_simulation_properties(owner, mask, false);
        customize(&mut restore);
        let effect = restore.prepare_effect_update(self);
        let released = self.take_simulation_properties(owner, mask);
        if self.is_disposed() {
            return;
        }
        macro_rules! retain_released {
            ($($field:ident),* $(,)?) => {$(
                if released.$field.is_none() {
                    restore.$field = None;
                }
            )*};
        }
        retain_released!(offset, translation, rotation_angle, scale, center_point, opacity);
        let effect = if matches!(released.effect, SimulationEffectUpdate::Keep) {
            SimulationEffectUpdate::Keep
        } else {
            effect
        };
        restore.apply_prepared_to_composition_visual(self, &effect);
    }

    /// Releases simulation-owned properties back to their captured handoff baseline.
    #[inline]
    pub fn restore_simulation_properties_baseline(&self, owner: usize, mask: u8) {
        self.restore_simulation_properties_with(owner, mask, |_| {});
    }

    /// Normal UI synchronization and compatibility `Clear` both follow the
    /// styled effect when unowned. A callback can claim it or replace its value;
    /// either change takes precedence over this unowned synchronization.
    pub fn restore_unowned_simulation_effect(&self, styled: Option<Rc<dyn crate::media::effects::IEffect>>) {
        let current = self.effect();
        // Keep the existing no-snapshot path when the styled effect already
        // matches. Both equality and snapshot creation can invoke user code.
        if EffectExtensions::effect_equals(current.as_deref(), styled.as_deref()) {
            return;
        }
        let unchanged = || match (&current, self.effect()) {
            (Some(before), Some(after)) => Arc::ptr_eq(before, &after),
            (None, None) => true,
            _ => false,
        };
        if !unchanged() || self.has_simulation_effect_override() || self.is_disposed() {
            return;
        }
        let effect = styled.as_ref().map(EffectExtensions::to_immutable);
        if unchanged() && !self.has_simulation_effect_override() && !self.is_disposed() {
            self.set_effect(effect);
        }
    }

    /// Claims ownership of the fields present in `patch` for `owner`.
    pub fn claim_simulation_properties(&self, patch: &SimulationVisualPatch, owner: usize) {
        let mut requested = 0;
        macro_rules! request {
            ($field:ident, $flag:ident) => {
                if patch.$field.is_some() {
                    requested |= Self::$flag;
                }
            };
        }
        request!(offset, SIMULATION_OFFSET);
        request!(translation, SIMULATION_TRANSLATION);
        request!(rotation_angle, SIMULATION_ROTATION);
        request!(scale, SIMULATION_SCALE);
        request!(center_point, SIMULATION_CENTER);
        request!(opacity, SIMULATION_OPACITY);
        if matches!(patch.effect, SimulationEffectUpdate::Set(_)) {
            requested |= Self::SIMULATION_EFFECT;
        }
        if requested == 0 {
            return;
        }

        // Getters and Rc/Arc clones do not invoke application callbacks. Effect
        // equality/snapshot callbacks have already finished before this claim.
        let mut state = self.simulation_property_baselines.take().unwrap_or_default();
        macro_rules! claim {
            ($field:ident, $flag:ident, $index:expr) => {
                if requested & Self::$flag != 0 {
                    if state.baseline.$field.is_none() {
                        state.baseline.$field = Some(self.$field());
                    }
                    state.owners[$index] = owner;
                }
            };
        }
        claim!(offset, SIMULATION_OFFSET, 0);
        claim!(translation, SIMULATION_TRANSLATION, 1);
        claim!(rotation_angle, SIMULATION_ROTATION, 2);
        claim!(scale, SIMULATION_SCALE, 3);
        claim!(center_point, SIMULATION_CENTER, 4);
        claim!(opacity, SIMULATION_OPACITY, 5);
        if requested & Self::SIMULATION_EFFECT != 0 {
            if matches!(state.baseline.effect, SimulationEffectUpdate::Keep) {
                state.baseline.effect = snapshot_effect(self);
            }
            state.owners[6] = owner;
            self.set_simulation_effect_override(true);
        }
        self.simulation_property_baselines.set(Some(state));
        self.simulation_property_overrides
            .set(self.simulation_property_overrides.get() | (requested & !Self::SIMULATION_EFFECT));
    }

    /// Records the actual written values for fields owned by `owner`.
    pub fn record_simulation_properties(&self, patch: &SimulationVisualPatch, owner: usize) {
        let Some(mut state) = self.simulation_property_baselines.take() else {
            return;
        };
        macro_rules! record {
            ($field:ident, $index:expr) => {
                if patch.$field.is_some() && state.owners[$index] == owner {
                    state.last.$field = Some(self.$field());
                }
            };
        }
        record!(offset, 0);
        record!(translation, 1);
        record!(rotation_angle, 2);
        record!(scale, 3);
        record!(center_point, 4);
        record!(opacity, 5);
        if matches!(patch.effect, SimulationEffectUpdate::Set(_)) && state.owners[6] == owner {
            state.last.effect = snapshot_effect(self);
        }
        self.simulation_property_baselines.set(Some(state));
    }

    /// Removes only matching ownership tokens. Compare against the actual values
    /// written (including epsilon-suppressed writes), not the requested values.
    pub fn take_simulation_properties(&self, owner: usize, mask: u8) -> SimulationVisualPatch {
        self.collect_simulation_properties(owner, mask, true)
    }

    fn collect_simulation_properties(&self, owner: usize, mask: u8, take: bool) -> SimulationVisualPatch {
        let mut restore = SimulationVisualPatch::new();
        let Some(mut state) = self.simulation_property_baselines.take() else {
            return restore;
        };
        let mut released = 0;
        macro_rules! release {
            ($field:ident, $flag:ident, $index:expr) => {
                if mask & Self::$flag != 0 && state.owners[$index] == owner && state.baseline.$field.is_some() {
                    if state.last.$field == Some(self.$field()) {
                        restore.$field = state.baseline.$field;
                    }
                    if take {
                        state.baseline.$field = None;
                        state.last.$field = None;
                        released |= Self::$flag;
                    }
                }
            };
        }
        release!(offset, SIMULATION_OFFSET, 0);
        release!(translation, SIMULATION_TRANSLATION, 1);
        release!(rotation_angle, SIMULATION_ROTATION, 2);
        release!(scale, SIMULATION_SCALE, 3);
        release!(center_point, SIMULATION_CENTER, 4);
        release!(opacity, SIMULATION_OPACITY, 5);
        if mask & Self::SIMULATION_EFFECT != 0
            && state.owners[6] == owner
            && !matches!(state.baseline.effect, SimulationEffectUpdate::Keep)
        {
            let unchanged = match (&state.last.effect, self.effect()) {
                (SimulationEffectUpdate::Clear, None) => true,
                (SimulationEffectUpdate::Set(last), Some(current)) => Arc::ptr_eq(last, &current),
                _ => false,
            };
            if unchanged {
                restore.effect = state.baseline.effect.clone();
            }
            if take {
                state.baseline.effect = SimulationEffectUpdate::Keep;
                state.last.effect = SimulationEffectUpdate::Keep;
                self.set_simulation_effect_override(false);
            }
        }
        let remaining = self.simulation_property_overrides.get() & !released;
        self.simulation_property_overrides.set(remaining);
        if remaining != 0 || !matches!(state.baseline.effect, SimulationEffectUpdate::Keep) {
            self.simulation_property_baselines.set(Some(state));
        }
        restore
    }
}

fn snapshot_effect(visual: &CompositionVisual) -> SimulationEffectUpdate {
    visual
        .effect()
        .map_or(SimulationEffectUpdate::Clear, SimulationEffectUpdate::Set)
}

/// Execution context handed to [`ICompositionSimulation::step`] on each compositor frame.
pub struct CompositionSimulationContext<'a> {
    compositor: &'a Rc<Compositor>,
    frame: SimulationFrame,
    applied_updates: usize,
}

impl<'a> CompositionSimulationContext<'a> {
    #[inline]
    pub(crate) fn new(compositor: &'a Rc<Compositor>, frame: SimulationFrame) -> Self {
        Self {
            compositor,
            frame,
            applied_updates: 0,
        }
    }

    /// Frame timing metadata (`dt`, `elapsed`, `frame_index`).
    #[inline]
    pub fn frame(&self) -> SimulationFrame {
        self.frame
    }

    /// The owning [`Compositor`].
    #[inline]
    pub fn compositor(&self) -> &'a Rc<Compositor> {
        self.compositor
    }

    /// Applies `patch` to `target` and records the update.
    #[inline]
    pub fn apply<T: ISimulationTarget + ?Sized>(&mut self, target: &T, patch: &SimulationVisualPatch) -> bool {
        if target.apply_simulation_patch(patch) {
            self.applied_updates += 1;
            true
        } else {
            false
        }
    }

    /// Applies a reversible per-property patch and records the update. Keep the
    /// lease with the simulation entry and release it when that entry detaches.
    #[inline]
    pub fn apply_leased<T: ?Sized, L: ISimulationLease<T>>(
        &mut self,
        lease: &mut L,
        target: &T,
        patch: &SimulationVisualPatch,
    ) -> bool {
        if lease.apply_leased_patch(target, patch) {
            self.applied_updates += 1;
            true
        } else {
            false
        }
    }

    /// Applies `patch` directly to a [`CompositionVisual`].
    #[inline]
    pub fn apply_composition(&mut self, visual: &CompositionVisual, patch: &SimulationVisualPatch) {
        patch.apply_to_composition_visual(visual);
        self.applied_updates += 1;
    }

    /// Applies `patch` to a UI-tree visual implementing [`ISimulationVisual`].
    #[inline]
    pub fn apply_visual(&mut self, visual: &dyn ISimulationVisual, patch: &SimulationVisualPatch) -> bool {
        if patch.apply_to_visual(visual) {
            self.applied_updates += 1;
            true
        } else {
            false
        }
    }

    /// Number of visual patches applied during this simulation step.
    #[inline]
    pub fn applied_updates(&self) -> usize {
        self.applied_updates
    }
}

/// Public simulation contract integrated into FerroUI's [`Compositor`].
///
/// Any simulation engine (rigid-body/soft-body physics, spring choreography,
/// harmonic wave fields, audio visualizers, particle systems, etc.) implements
/// this trait and registers with [`Compositor::register_simulation`].
pub trait ICompositionSimulation: 'static {
    /// Semantic mode of this simulation.
    fn mode(&self) -> SimulationMode;

    /// Human-readable name used in diagnostics and developer tooling.
    fn name(&self) -> &str;

    /// Called once when registered on a [`Compositor`].
    fn on_attached(&mut self, _compositor: &Rc<Compositor>) {}

    /// Called once when unregistered or dropped from a [`Compositor`].
    fn on_detached(&mut self) {}

    /// Advances the simulation for the current composition frame and writes visual
    /// / shader updates through `ctx`.
    ///
    /// Return [`SimulationStepResult::Active`] while work remains, or
    /// [`SimulationStepResult::Idle`] to let the compositor sleep with zero CPU usage
    /// until woken via [`CompositionSimulationHandle::wake`].
    fn step(&mut self, ctx: &mut CompositionSimulationContext<'_>) -> SimulationStepResult;
}

struct RegisteredSimulation {
    id: SimulationId,
    mode: Cell<SimulationMode>,
    paused: Cell<bool>,
    awake: Cell<bool>,
    registered: Cell<bool>,
    wake_version: Cell<u64>,
    simulation: RefCell<Option<Box<dyn ICompositionSimulation>>>,
}

impl RegisteredSimulation {
    fn reported_mode(&self) -> SimulationMode {
        // Query outside both registry and callback borrows. A mode provider may
        // inspect its own handle, unregister itself, or query other simulations.
        // A nested query while its callback is on the stack uses the last mode.
        let simulation = self.simulation.borrow_mut().take();
        let running = RunningSimulation {
            entry: self,
            simulation,
        };
        if let Some(simulation) = running.simulation.as_ref() {
            self.mode.set(simulation.mode());
        }
        self.mode.get()
    }

    fn wake(&self) {
        self.awake.set(true);
        self.wake_version.set(self.wake_version.get().wrapping_add(1));
    }

    fn detach(&self) {
        self.registered.set(false);
        // A simulation may unregister itself while its step is on the stack.
        // In that case RunningSimulation invokes on_detached after step returns.
        let simulation = self.simulation.borrow_mut().take();
        if let Some(mut simulation) = simulation {
            simulation.on_detached();
        }
    }
}

/// Keeps callback ownership sound on both normal return and unwinding.
struct RunningSimulation<'a> {
    entry: &'a RegisteredSimulation,
    simulation: Option<Box<dyn ICompositionSimulation>>,
}

impl Drop for RunningSimulation<'_> {
    fn drop(&mut self) {
        if self.entry.registered.get() {
            *self.entry.simulation.borrow_mut() = self.simulation.take();
        } else if let Some(mut simulation) = self.simulation.take() {
            simulation.on_detached();
        }
    }
}

struct SteppingGuard<'a>(&'a Cell<bool>);

impl Drop for SteppingGuard<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

/// RAII handle returned by [`Compositor::register_simulation`].
///
/// Dropping the handle unregisters the simulation unless [`detach`](Self::detach)
/// was called.
pub struct CompositionSimulationHandle {
    compositor: Weak<Compositor>,
    id: SimulationId,
    mode: SimulationMode,
    detached: bool,
}

impl CompositionSimulationHandle {
    /// Unique identifier of this simulation registration.
    #[inline]
    pub fn id(&self) -> SimulationId {
        self.id
    }

    /// The simulation's current reported [`SimulationMode`]. During its own
    /// callback, returns the last observed mode; after unregistration, the
    /// registration mode is returned.
    #[inline]
    pub fn mode(&self) -> SimulationMode {
        self.compositor
            .upgrade()
            .and_then(|compositor| compositor.simulations().mode(self.id))
            .unwrap_or(self.mode)
    }

    /// Returns `true` if this simulation is still registered on its compositor.
    pub fn is_registered(&self) -> bool {
        self.compositor
            .upgrade()
            .is_some_and(|c| c.simulations().contains(self.id))
    }

    /// Returns `true` if this simulation is currently paused.
    pub fn is_paused(&self) -> bool {
        self.compositor
            .upgrade()
            .is_some_and(|c| c.simulations().is_paused(self.id))
    }

    /// Pauses stepping for this simulation without unregistering it.
    pub fn pause(&self) {
        self.set_paused(true);
    }

    /// Resumes stepping for this simulation and wakes the compositor loop.
    pub fn resume(&self) {
        self.set_paused(false);
    }

    /// Sets the paused state of this simulation.
    pub fn set_paused(&self, paused: bool) {
        if let Some(compositor) = self.compositor.upgrade() {
            compositor.simulations().set_paused(&compositor, self.id, paused);
        }
    }

    /// Wakes an idle simulation so it steps on the next composition frame.
    pub fn wake(&self) {
        if let Some(compositor) = self.compositor.upgrade() {
            compositor.simulations().wake_one(&compositor, self.id);
        }
    }

    /// Unregisters this simulation immediately and invokes [`ICompositionSimulation::on_detached`].
    pub fn unregister(&mut self) {
        self.detached = true;
        if let Some(compositor) = self.compositor.upgrade() {
            compositor.simulations().unregister(self.id);
        }
    }

    /// Detaches the handle so the simulation remains registered for the lifetime
    /// of the compositor even after the handle is dropped.
    pub fn detach(mut self) {
        self.detached = true;
    }
}

impl Drop for CompositionSimulationHandle {
    fn drop(&mut self) {
        if !self.detached {
            if let Some(compositor) = self.compositor.upgrade() {
                compositor.simulations().unregister(self.id);
            }
        }
    }
}

/// Internal simulation scheduler owned by [`Compositor`].
pub struct CompositionSimulationHost {
    next_id: Cell<u64>,
    entries: RefCell<Vec<Rc<RegisteredSimulation>>>,
    frame_entries: RefCell<Vec<Rc<RegisteredSimulation>>>,
    frame_scheduled: Cell<bool>,
    stepping: Cell<bool>,
    last_frame_time: Cell<Option<Duration>>,
    frame_index: Cell<u64>,
}

impl CompositionSimulationHost {
    /// Maximum frame delta clamped into simulations so debugger breaks or window
    /// drags never destabilize integrators (50 ms = 20 FPS floor).
    const MAX_DT_SECONDS: f64 = 1.0 / 20.0;

    pub(crate) fn new() -> Self {
        Self {
            next_id: Cell::new(1),
            entries: RefCell::new(Vec::new()),
            frame_entries: RefCell::new(Vec::new()),
            frame_scheduled: Cell::new(false),
            stepping: Cell::new(false),
            last_frame_time: Cell::new(None),
            frame_index: Cell::new(0),
        }
    }

    pub(crate) fn register(
        &self,
        compositor: &Rc<Compositor>,
        mut simulation: Box<dyn ICompositionSimulation>,
    ) -> CompositionSimulationHandle {
        let id = SimulationId(self.next_id.get());
        self.next_id.set(id.0 + 1);
        let mode = simulation.mode();
        simulation.on_attached(compositor);

        self.entries.borrow_mut().push(Rc::new(RegisteredSimulation {
            id,
            mode: Cell::new(mode),
            paused: Cell::new(false),
            awake: Cell::new(true),
            registered: Cell::new(true),
            wake_version: Cell::new(0),
            simulation: RefCell::new(Some(simulation)),
        }));
        self.ensure_frame_scheduled(compositor);

        CompositionSimulationHandle {
            compositor: Rc::downgrade(compositor),
            id,
            mode,
            detached: false,
        }
    }

    pub(crate) fn unregister(&self, id: SimulationId) {
        let removed = {
            let mut entries = self.entries.borrow_mut();
            entries.iter().position(|e| e.id == id).map(|idx| entries.remove(idx))
        };
        if let Some(entry) = removed {
            entry.detach();
        }
    }

    pub(crate) fn contains(&self, id: SimulationId) -> bool {
        self.entries.borrow().iter().any(|e| e.id == id)
    }

    pub(crate) fn is_paused(&self, id: SimulationId) -> bool {
        self.entries
            .borrow()
            .iter()
            .find(|e| e.id == id)
            .is_some_and(|e| e.paused.get())
    }

    pub(crate) fn count(&self) -> usize {
        self.entries.borrow().len()
    }

    fn mode(&self, id: SimulationId) -> Option<SimulationMode> {
        let entry = self.entries.borrow().iter().find(|entry| entry.id == id).cloned()?;
        Some(entry.reported_mode())
    }

    pub(crate) fn active_modes(&self) -> Vec<SimulationMode> {
        let entries = self.entries.borrow().clone();
        entries
            .iter()
            .filter(|e| e.registered.get() && !e.paused.get())
            .map(|e| e.reported_mode())
            .collect()
    }

    pub(crate) fn set_paused(&self, compositor: &Rc<Compositor>, id: SimulationId, paused: bool) {
        let was_idle = !self.has_awake_simulations();
        let entry = self.entries.borrow().iter().find(|e| e.id == id).cloned();
        if let Some(entry) = entry {
            entry.paused.set(paused);
            if !paused {
                entry.wake();
                if was_idle {
                    self.last_frame_time.set(None);
                }
                self.ensure_frame_scheduled(compositor);
            }
        }
    }

    pub(crate) fn wake_one(&self, compositor: &Rc<Compositor>, id: SimulationId) {
        let was_idle = !self.has_awake_simulations();
        let entry = self.entries.borrow().iter().find(|e| e.id == id).cloned();
        if let Some(entry) = entry {
            entry.wake();
            if !entry.paused.get() {
                if was_idle {
                    self.last_frame_time.set(None);
                }
                self.ensure_frame_scheduled(compositor);
            }
        }
    }

    pub(crate) fn wake_all(&self, compositor: &Rc<Compositor>) {
        let was_idle = !self.has_awake_simulations();
        for entry in self.entries.borrow().iter() {
            entry.wake();
        }
        if was_idle {
            self.last_frame_time.set(None);
        }
        self.ensure_frame_scheduled(compositor);
    }

    pub(crate) fn has_awake_simulations(&self) -> bool {
        self.entries.borrow().iter().any(|e| !e.paused.get() && e.awake.get())
    }

    /// Manually steps all non-paused awake simulations by `dt_seconds`.
    /// Invalid or non-positive deltas do not advance simulation time.
    pub(crate) fn step_all(
        &self,
        compositor: &Rc<Compositor>,
        dt_seconds: f64,
        elapsed: Duration,
    ) -> SimulationStepResult {
        if self.stepping.get() || !dt_seconds.is_finite() || dt_seconds <= 0.0 {
            return if self.has_awake_simulations() {
                SimulationStepResult::Active
            } else {
                SimulationStepResult::Idle
            };
        }
        self.stepping.set(true);
        let _stepping = SteppingGuard(&self.stepping);
        // Preserve high-refresh-rate and deterministic substeps below 1/240 s.
        let dt = dt_seconds.min(Self::MAX_DT_SECONDS);
        let frame_index = self.frame_index.get().wrapping_add(1);
        self.frame_index.set(frame_index);
        let frame = SimulationFrame {
            dt,
            elapsed,
            frame_index,
        };

        // Snapshot registrations, not simulations. Handles remain live during callbacks:
        // unregister/pause/wake immediately affect entries still awaiting their step.
        // Reuse the snapshot allocation after the first frame.
        let mut frame_entries = std::mem::take(&mut *self.frame_entries.borrow_mut());
        frame_entries.extend(self.entries.borrow().iter().cloned());
        let mut total_updates = 0usize;
        for entry in &frame_entries {
            if !entry.registered.get() || entry.paused.get() || !entry.awake.get() {
                continue;
            }
            let simulation = entry.simulation.borrow_mut().take();
            let mut running = RunningSimulation { entry, simulation };
            let wake_version = entry.wake_version.get();
            let mut ctx = CompositionSimulationContext::new(compositor, frame);
            let result = running
                .simulation
                .as_mut()
                .expect("registered simulation")
                .step(&mut ctx);
            entry
                .mode
                .set(running.simulation.as_ref().expect("running simulation").mode());
            total_updates += ctx.applied_updates();
            // A wake issued from inside step must survive an Idle return value.
            entry
                .awake
                .set(result == SimulationStepResult::Active || entry.wake_version.get() != wake_version);
        }
        frame_entries.clear();
        *self.frame_entries.borrow_mut() = frame_entries;

        if total_updates > 0 {
            compositor.ensure_commit_requested();
        }
        if self.has_awake_simulations() {
            SimulationStepResult::Active
        } else {
            SimulationStepResult::Idle
        }
    }

    pub(crate) fn ensure_frame_scheduled(&self, compositor: &Rc<Compositor>) {
        if self.frame_scheduled.get() || !self.has_awake_simulations() {
            return;
        }

        self.frame_scheduled.set(true);
        let weak_compositor = Rc::downgrade(compositor);
        compositor.request_animation_frame(move |now| {
            let Some(compositor) = weak_compositor.upgrade() else {
                return;
            };
            let host = compositor.simulations();
            host.frame_scheduled.set(false);

            if !host.has_awake_simulations() {
                host.last_frame_time.set(None);
                return;
            }

            let dt = match host.last_frame_time.get() {
                Some(prev) => {
                    let secs = now.saturating_sub(prev).as_secs_f64();
                    if secs > 0.0 && secs.is_finite() {
                        secs
                    } else {
                        1.0 / 60.0
                    }
                }
                None => 1.0 / 60.0,
            };
            host.last_frame_time.set(Some(now));

            let result = host.step_all(&compositor, dt, compositor.clock_elapsed());
            if result == SimulationStepResult::Active || host.has_awake_simulations() {
                host.ensure_frame_scheduled(&compositor);
            } else {
                host.last_frame_time.set(None);
            }
        });
    }
}

impl Drop for CompositionSimulationHost {
    fn drop(&mut self) {
        for entry in self.entries.get_mut().drain(..) {
            entry.detach();
        }
    }
}

/// Optional callback invoked by `HarmonicWaveSimulation` per target per frame
/// to synthesize an effect/shader (for example, a velocity- or phase-reactive
/// [`ImmutableCustomEffect`]).
pub type HarmonicEffectDriver = Box<dyn Fn(usize, f32, f32, f32) -> SimulationEffectUpdate>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::effects::ImmutableBlurEffect;
    use crate::test_compositor::TestCompositor;
    use crate::Vector;
    use std::cell::Cell;

    struct CountingSimulation {
        mode: SimulationMode,
        target: Rc<CompositionVisual>,
        steps: Rc<Cell<u32>>,
        max_steps: u32,
        apply_blur: bool,
    }

    impl ICompositionSimulation for CountingSimulation {
        fn mode(&self) -> SimulationMode {
            self.mode
        }

        fn name(&self) -> &str {
            "counting-test"
        }

        fn step(&mut self, ctx: &mut CompositionSimulationContext<'_>) -> SimulationStepResult {
            let n = self.steps.get() + 1;
            self.steps.set(n);
            let mut patch = SimulationVisualPatch::new()
                .with_translation_2d(n as f64 * 12.0, n as f64 * -4.0)
                .with_rotation_angle(n as f32 * 0.1)
                .with_scale_2d(1.0 + n as f64 * 0.05, 1.0);
            if self.apply_blur {
                let blur: Arc<dyn IImmutableEffect> = Arc::new(ImmutableBlurEffect::new(n as f64 * 2.0));
                patch = patch.with_effect(blur);
            }
            ctx.apply(&self.target, &patch);
            if n >= self.max_steps {
                SimulationStepResult::Idle
            } else {
                SimulationStepResult::Active
            }
        }
    }

    #[test]
    fn compositor_simulation_drives_visual_and_effect_and_idles() {
        let test = TestCompositor::new();
        let compositor = &test.compositor;
        let visual = compositor.create_solid_color_visual();
        visual.set_size(Vector::new(120.0, 80.0));

        let steps = Rc::new(Cell::new(0));
        let handle = compositor.register_simulation(CountingSimulation {
            mode: SimulationMode::Custom("TestMode"),
            target: (*visual).clone(),
            steps: steps.clone(),
            max_steps: 3,
            apply_blur: true,
        });

        assert_eq!(compositor.simulation_count(), 1);
        assert_eq!(
            compositor.active_simulation_modes(),
            vec![SimulationMode::Custom("TestMode")]
        );
        assert!(handle.is_registered());

        assert_eq!(compositor.step_simulations(1.0 / 60.0), SimulationStepResult::Active);
        assert_eq!(compositor.step_simulations(1.0 / 60.0), SimulationStepResult::Active);
        assert_eq!(compositor.step_simulations(1.0 / 60.0), SimulationStepResult::Idle);
        assert_eq!(steps.get(), 3);

        // Idle simulation does not step again until woken.
        assert_eq!(compositor.step_simulations(1.0 / 60.0), SimulationStepResult::Idle);
        assert_eq!(steps.get(), 3);

        assert!((visual.translation().x - 36.0).abs() < 1e-6);
        assert!((visual.translation().y - (-12.0)).abs() < 1e-6);
        assert!((visual.rotation_angle() - 0.3).abs() < 1e-5);
        assert!(visual.effect().is_some());

        // Waking resumes stepping immediately.
        handle.wake();
        assert_eq!(compositor.step_simulations(1.0 / 60.0), SimulationStepResult::Idle);
        assert_eq!(steps.get(), 4);

        // Dropping the handle unregisters cleanly.
        drop(handle);
        assert_eq!(compositor.simulation_count(), 0);
    }

    #[test]
    fn simulation_effect_override_toggles_cleanly_on_composition_visual() {
        let test = TestCompositor::new();
        let compositor = &test.compositor;
        let visual = compositor.create_solid_color_visual();

        assert!(!visual.has_simulation_effect_override());
        visual.set_simulation_effect_override(true);
        let blur: Arc<dyn IImmutableEffect> = Arc::new(ImmutableBlurEffect::new(6.0));
        SimulationVisualPatch::new()
            .with_effect(blur)
            .apply_to_composition_visual(&visual);
        assert!(visual.has_simulation_effect_override());
        assert!(visual.effect().is_some());

        visual.set_simulation_effect_override(false);
        SimulationVisualPatch::new()
            .without_effect()
            .apply_to_composition_visual(&visual);
        assert!(!visual.has_simulation_effect_override());
        assert!(visual.effect().is_none());
    }

    struct CallbackSimulation {
        action: Box<dyn FnMut(&Rc<Compositor>, f64) -> SimulationStepResult>,
        detached: Rc<Cell<usize>>,
    }

    impl ICompositionSimulation for CallbackSimulation {
        fn mode(&self) -> SimulationMode {
            SimulationMode::Custom("callback")
        }
        fn name(&self) -> &str {
            "callback"
        }
        fn step(&mut self, ctx: &mut CompositionSimulationContext<'_>) -> SimulationStepResult {
            (self.action)(ctx.compositor(), ctx.frame().dt)
        }
        fn on_detached(&mut self) {
            self.detached.set(self.detached.get() + 1);
        }
    }

    #[test]
    fn reentrant_unregister_detaches_self_once_without_resurrection() {
        let test = TestCompositor::new();
        let handle = Rc::new(RefCell::new(None::<CompositionSimulationHandle>));
        let detached = Rc::new(Cell::new(0));
        let inside = handle.clone();
        *handle.borrow_mut() = Some(test.compositor.register_simulation(CallbackSimulation {
            action: Box::new(move |compositor, _| {
                assert_eq!(compositor.simulation_count(), 1);
                let mut handle = inside.borrow_mut().take().unwrap();
                assert!(handle.is_registered());
                handle.unregister();
                assert!(!handle.is_registered());
                SimulationStepResult::Active
            }),
            detached: detached.clone(),
        }));
        assert_eq!(test.compositor.step_simulations(0.016), SimulationStepResult::Idle);
        assert_eq!(test.compositor.simulation_count(), 0);
        assert_eq!(detached.get(), 1);
        test.compositor.step_simulations(0.016);
        assert_eq!(detached.get(), 1);
    }

    #[test]
    fn reentrant_pause_prevents_a_later_simulation_from_stepping() {
        let test = TestCompositor::new();
        let other = Rc::new(RefCell::new(None::<CompositionSimulationHandle>));
        let other_inside = other.clone();
        let first = test.compositor.register_simulation(CallbackSimulation {
            action: Box::new(move |_, _| {
                let other = other_inside.borrow();
                let handle = other.as_ref().unwrap();
                handle.pause();
                assert!(handle.is_paused());
                SimulationStepResult::Idle
            }),
            detached: Rc::new(Cell::new(0)),
        });
        let steps = Rc::new(Cell::new(0));
        let steps_inside = steps.clone();
        *other.borrow_mut() = Some(test.compositor.register_simulation(CallbackSimulation {
            action: Box::new(move |_, _| {
                steps_inside.set(steps_inside.get() + 1);
                SimulationStepResult::Idle
            }),
            detached: Rc::new(Cell::new(0)),
        }));
        assert_eq!(test.compositor.step_simulations(0.016), SimulationStepResult::Idle);
        assert_eq!(steps.get(), 0);
        other.borrow().as_ref().unwrap().resume();
        test.compositor.step_simulations(0.016);
        assert_eq!(steps.get(), 1);
        drop(first);
    }

    #[test]
    fn reentrant_wake_survives_idle_result() {
        let test = TestCompositor::new();
        let handle = Rc::new(RefCell::new(None::<CompositionSimulationHandle>));
        let inside = handle.clone();
        let steps = Rc::new(Cell::new(0));
        let steps_inside = steps.clone();
        *handle.borrow_mut() = Some(test.compositor.register_simulation(CallbackSimulation {
            action: Box::new(move |_, _| {
                let step = steps_inside.get() + 1;
                steps_inside.set(step);
                if step == 1 {
                    inside.borrow().as_ref().unwrap().wake();
                }
                SimulationStepResult::Idle
            }),
            detached: Rc::new(Cell::new(0)),
        }));
        assert_eq!(test.compositor.step_simulations(0.016), SimulationStepResult::Active);
        assert_eq!(test.compositor.step_simulations(0.016), SimulationStepResult::Idle);
        assert_eq!(steps.get(), 2);
        handle.borrow_mut().take();
    }

    #[test]
    fn tiny_steps_are_preserved_and_invalid_steps_do_not_advance() {
        let test = TestCompositor::new();
        let elapsed = Rc::new(Cell::new(0.0));
        let inside = elapsed.clone();
        let _handle = test.compositor.register_simulation(CallbackSimulation {
            action: Box::new(move |_, dt| {
                inside.set(inside.get() + dt);
                SimulationStepResult::Active
            }),
            detached: Rc::new(Cell::new(0)),
        });
        for dt in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            test.compositor.step_simulations(dt);
        }
        assert_eq!(elapsed.get(), 0.0);
        for _ in 0..10 {
            test.compositor.step_simulations(0.001);
        }
        assert!((elapsed.get() - 0.01).abs() < 1e-12);
    }
}
