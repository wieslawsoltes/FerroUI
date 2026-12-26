//! UI-layer simulation targets, per-property ownership leases, and the built-in
//! [`HarmonicWaveSimulation`] bridging `ferroui-compositor`'s simulation engine
//! with FerroUI UI-tree [`Visual`]s.

use super::{
    CompositionSimulationContext, CompositionVisual, ElementComposition, HarmonicEffectDriver, ICompositionSimulation,
    ISimulationLease, ISimulationTarget, ISimulationVisual, SimulationEffectUpdate, SimulationMode,
    SimulationStepResult, SimulationVisualPatch,
};
use crate::{Ref, Vector, Visual, WeakRef};
use std::rc::{Rc, Weak};

// ---------------------------------------------------------------------------
// ISimulationVisual bridge for UI-tree Visuals
// ---------------------------------------------------------------------------

impl ISimulationVisual for Visual {
    #[inline]
    fn simulation_composition_visual(&self) -> Option<Rc<CompositionVisual>> {
        ElementComposition::get_element_visual(self)
    }

    #[inline]
    fn simulation_styled_effect(&self) -> Option<Rc<dyn crate::media::effects::IEffect>> {
        self.effect()
    }

    #[inline]
    fn update_simulation_restore_patch(&self, restore: &mut SimulationVisualPatch) {
        Visual::update_simulation_restore_patch(self, restore);
    }
}

impl ISimulationVisual for Ref<Visual> {
    #[inline]
    fn simulation_composition_visual(&self) -> Option<Rc<CompositionVisual>> {
        ElementComposition::get_element_visual(self)
    }

    #[inline]
    fn simulation_styled_effect(&self) -> Option<Rc<dyn crate::media::effects::IEffect>> {
        self.effect()
    }

    #[inline]
    fn update_simulation_restore_patch(&self, restore: &mut SimulationVisualPatch) {
        Visual::update_simulation_restore_patch(self, restore);
    }
}

// ---------------------------------------------------------------------------
// SimulationTarget (pure CompositionVisual or UI-tree Visual)
// ---------------------------------------------------------------------------

/// Target visual driven by an [`ICompositionSimulation`].
///
/// Supports both pure [`CompositionVisual`] nodes (`SpriteVisual`, `ShapeVisual`,
/// `CompositionContainerVisual`, etc.) and any UI-tree [`Visual`] (`Border`,
/// `Button`, `StackPanel`, custom controls).
#[derive(Clone)]
pub enum SimulationTarget {
    /// A direct composition-layer visual.
    Composition(Rc<CompositionVisual>),
    /// A FerroUI UI-tree visual whose backing [`CompositionVisual`] is resolved
    /// lazily via [`ElementComposition::get_element_visual`].
    Visual(Ref<Visual>),
}

impl SimulationTarget {
    /// Creates a target wrapping a pure [`CompositionVisual`].
    #[inline]
    pub fn composition(visual: Rc<CompositionVisual>) -> Self {
        Self::Composition(visual)
    }

    /// Creates a target wrapping a UI-tree [`Visual`].
    #[inline]
    pub fn visual(visual: Ref<Visual>) -> Self {
        Self::Visual(visual)
    }

    /// Resolves the backing [`CompositionVisual`], if currently attached.
    #[inline]
    pub fn composition_visual(&self) -> Option<Rc<CompositionVisual>> {
        match self {
            Self::Composition(cv) => Some(cv.clone()),
            Self::Visual(v) => ElementComposition::get_element_visual(v),
        }
    }

    /// Returns the visual's current size in DIPs, if available.
    pub fn size(&self) -> Option<Vector> {
        match self {
            Self::Composition(cv) => Some(cv.size()),
            Self::Visual(v) => {
                let bounds = v.bounds();
                if bounds.width > 0.0 || bounds.height > 0.0 {
                    Some(Vector::new(bounds.width, bounds.height))
                } else {
                    ElementComposition::get_element_visual(v).map(|cv| cv.size())
                }
            }
        }
    }

    /// Applies `patch` to this target, returning `true` when the visual is
    /// attached and updated.
    pub fn apply(&self, patch: &SimulationVisualPatch) -> bool {
        match self {
            Self::Composition(cv) => {
                patch.apply_to_composition_visual(cv);
                true
            }
            Self::Visual(v) => patch.apply_to_visual(v),
        }
    }

    /// Releases properties written by the unleased UI patch API, restoring handoff
    /// and current styled/facade values only when not subsequently replaced.
    /// Independent [`SimulationVisualLease`] ownership is left intact. Pure
    /// composition targets retain their explicit identity-reset semantics.
    /// `clear_effect` also releases the unleased effect override on a UI target.
    pub fn reset_to_identity(&self, clear_effect: bool) {
        if let Self::Visual(visual) = self {
            if let Some(comp) = ElementComposition::get_element_visual(visual) {
                let mask = if clear_effect {
                    CompositionVisual::SIMULATION_ALL
                } else {
                    CompositionVisual::SIMULATION_ALL & !CompositionVisual::SIMULATION_EFFECT
                };
                comp.restore_simulation_properties_with(0, mask, |restore| {
                    visual.update_simulation_restore_patch(restore);
                });
            }
            return;
        }
        let mut patch = SimulationVisualPatch::new()
            .with_translation(0.0, 0.0, 0.0)
            .with_rotation_angle(0.0)
            .with_scale(1.0, 1.0, 1.0)
            .with_opacity(1.0);
        if clear_effect {
            patch = patch.without_effect();
        }
        let _ = self.apply(&patch);
    }
}

impl ISimulationTarget for SimulationTarget {
    #[inline]
    fn apply_simulation_patch(&self, patch: &SimulationVisualPatch) -> bool {
        self.apply(patch)
    }
}

// ---------------------------------------------------------------------------
// SimulationVisualLease
// ---------------------------------------------------------------------------

struct LeasedTarget {
    composition: Weak<CompositionVisual>,
    visual: Option<WeakRef<Visual>>,
}

/// A reversible, per-property simulation override of a composition or UI visual.
///
/// Keep one lease for each simulated target and use [`Self::apply`] (or
/// [`CompositionSimulationContext::apply_leased`]) to write sparse patches.
/// [`Self::release`] and `Drop` restore the handoff values of only the properties
/// this lease still owns. UI targets restore the current layout, styled effect,
/// opacity and explicitly assigned composition facades. A later direct write
/// whose value differs from the last simulated value is left intact.
///
/// Multiple leases can drive different fields of the same visual. When they
/// write the same field, the last lease to write owns it, even if the values are
/// equal. Releasing an older lease cannot release a newer lease's override.
/// There is no stack of animations to resume: the final owner restores the
/// original application value, or the current UI facade value.
///
/// A lease holds only weak references to the target and its backing visual.
/// Replacing the backing releases the old one before claiming the new one.
/// Repeated applications allocate no ownership metadata after the first claim.
pub struct SimulationVisualLease {
    // The live allocation is an identity token, never dereferenced through the
    // stored usize. Keeping it alive prevents address reuse by another lease.
    owner: Rc<()>,
    target: Option<LeasedTarget>,
}

impl Default for SimulationVisualLease {
    fn default() -> Self {
        Self::new()
    }
}

impl SimulationVisualLease {
    pub fn new() -> Self {
        Self {
            owner: Rc::new(()),
            target: None,
        }
    }

    fn owner_id(&self) -> usize {
        Rc::as_ptr(&self.owner) as usize
    }

    /// Applies a patch, returning false when the target has no live backing.
    /// `Keep` leaves effect ownership unchanged; `Clear` releases this lease's
    /// effect and restores the underlying application/UI effect.
    pub fn apply(&mut self, target: &SimulationTarget, patch: &SimulationVisualPatch) -> bool {
        let Some(composition) = target.composition_visual().filter(|visual| !visual.is_disposed()) else {
            self.release();
            return false;
        };
        let same = self.target.as_ref().is_some_and(|bound| {
            bound
                .composition
                .upgrade()
                .is_some_and(|old| Rc::ptr_eq(&old, &composition))
                && match (&bound.visual, target) {
                    (None, SimulationTarget::Composition(_)) => true,
                    (Some(old), SimulationTarget::Visual(visual)) => {
                        old.upgrade().is_some_and(|old| old.ptr_eq(visual))
                    }
                    _ => false,
                }
        });
        if !same {
            self.release();
            self.target = Some(LeasedTarget {
                composition: Rc::downgrade(&composition),
                visual: match target {
                    SimulationTarget::Composition(_) => None,
                    SimulationTarget::Visual(visual) => Some(visual.downgrade()),
                },
            });
        }

        let mut applied = patch.clone();
        if matches!(applied.effect, SimulationEffectUpdate::Clear) {
            self.release_fields(CompositionVisual::SIMULATION_EFFECT);
            applied.effect = SimulationEffectUpdate::Keep;
        }
        let effect = applied.prepare_effect_update(&composition);
        if composition.is_disposed() {
            self.release();
            return false;
        }
        composition.claim_simulation_properties(&applied, self.owner_id());
        applied.apply_prepared_to_composition_visual(&composition, &effect);
        composition.record_simulation_properties(&applied, self.owner_id());
        true
    }

    /// Releases owned fields without retaining the UI tree or resetting values
    /// another simulation or the application has since replaced. Idempotent.
    pub fn release(&mut self) {
        self.release_fields(CompositionVisual::SIMULATION_ALL);
        self.target = None;
    }

    fn release_fields(&self, mask: u8) {
        let Some(target) = &self.target else { return };
        let Some(composition) = target.composition.upgrade() else {
            return;
        };
        let visual = target.visual.as_ref().and_then(WeakRef::upgrade).filter(|visual| {
            // Do not materialize a new backing just to release the old one. An
            // obsolete backing restores its own baseline, not the new layout.
            visual
                .own_composition_visual()
                .is_some_and(|current| Rc::ptr_eq(&current, &composition))
        });
        composition.restore_simulation_properties_with(self.owner_id(), mask, |restore| {
            if let Some(visual) = visual.as_deref() {
                visual.update_simulation_restore_patch(restore);
            }
        });
    }
}

impl ISimulationLease<SimulationTarget> for SimulationVisualLease {
    #[inline]
    fn apply_leased_patch(&mut self, target: &SimulationTarget, patch: &SimulationVisualPatch) -> bool {
        self.apply(target, patch)
    }
}

impl Drop for SimulationVisualLease {
    fn drop(&mut self) {
        self.release();
    }
}

// ---------------------------------------------------------------------------
// Built-in non-physics reference mode: HarmonicWaveSimulation
// ---------------------------------------------------------------------------

/// Built-in, zero-physics [`ICompositionSimulation`] (`SimulationMode::Harmonic`)
/// that drives a set of [`SimulationTarget`]s with smooth phase-staggered harmonic
/// waves directly on the [`super::Compositor`].
///
/// Serves both as a ready-to-use UI choreography mode and as a reference proving
/// that the composition simulation contract is completely decoupled from physics.
pub struct HarmonicWaveSimulation {
    name: String,
    targets: Vec<SimulationTarget>,
    leases: Vec<SimulationVisualLease>,
    amplitude_y: f64,
    amplitude_x: f64,
    tilt_radians: f32,
    pulse_scale: f64,
    frequency_hz: f64,
    phase_step: f64,
    time: f64,
    effect_driver: Option<HarmonicEffectDriver>,
}

impl HarmonicWaveSimulation {
    /// Creates a harmonic wave simulation targeting `targets`.
    pub fn new(name: impl Into<String>, targets: Vec<SimulationTarget>) -> Self {
        let leases = targets.iter().map(|_| SimulationVisualLease::new()).collect();
        Self {
            name: name.into(),
            targets,
            leases,
            amplitude_y: 26.0,
            amplitude_x: 10.0,
            tilt_radians: 0.08,
            pulse_scale: 0.045,
            frequency_hz: 0.55,
            phase_step: 0.85,
            time: 0.0,
            effect_driver: None,
        }
    }

    /// Configures X/Y wave amplitudes in DIPs.
    pub fn with_amplitudes(mut self, amplitude_x: f64, amplitude_y: f64) -> Self {
        self.amplitude_x = amplitude_x;
        self.amplitude_y = amplitude_y;
        self
    }

    /// Configures rotation tilt amplitude in radians and breathing scale factor.
    pub fn with_tilt_and_pulse(mut self, tilt_radians: f32, pulse_scale: f64) -> Self {
        self.tilt_radians = tilt_radians;
        self.pulse_scale = pulse_scale;
        self
    }

    /// Configures wave frequency (Hz) and per-visual phase offset (radians).
    pub fn with_frequency(mut self, frequency_hz: f64, phase_step: f64) -> Self {
        self.frequency_hz = frequency_hz;
        self.phase_step = phase_step;
        self
    }

    /// Attaches an optional per-visual effect/shader generator receiving
    /// `(visual_index, phase_radians, normalized_velocity_y, energy_0_to_1)`.
    pub fn with_effect_driver(
        mut self,
        driver: impl Fn(usize, f32, f32, f32) -> SimulationEffectUpdate + 'static,
    ) -> Self {
        self.effect_driver = Some(Box::new(driver));
        self
    }
}

impl ICompositionSimulation for HarmonicWaveSimulation {
    fn mode(&self) -> SimulationMode {
        SimulationMode::Harmonic
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn on_detached(&mut self) {
        for lease in &mut self.leases {
            lease.release();
        }
    }

    fn step(&mut self, ctx: &mut CompositionSimulationContext<'_>) -> SimulationStepResult {
        if self.targets.is_empty() {
            return SimulationStepResult::Idle;
        }
        self.time += ctx.frame().dt;
        let omega = std::f64::consts::TAU * self.frequency_hz;

        for (idx, (target, lease)) in self.targets.iter().zip(&mut self.leases).enumerate() {
            let phase = self.time * omega + idx as f64 * self.phase_step;
            let s = phase.sin();
            let c = phase.cos();

            let tx = c * self.amplitude_x;
            let ty = s * self.amplitude_y;
            let rot = (c as f32) * self.tilt_radians;
            let scale = 1.0 + s * self.pulse_scale;

            let mut patch = SimulationVisualPatch::new()
                .with_translation_2d(tx, ty)
                .with_rotation_angle(rot)
                .with_scale_2d(scale, scale);

            if let Some(size) = target.size() {
                if size.x > 0.0 && size.y > 0.0 {
                    patch = patch.with_center_point(size.x * 0.5, size.y * 0.5, 0.0);
                }
            }

            if let Some(driver) = &self.effect_driver {
                let vel_norm = c as f32;
                let energy = ((s * 0.5 + 0.5) as f32).clamp(0.0, 1.0);
                patch.effect = driver(idx, phase as f32, vel_norm, energy);
            }

            ctx.apply_leased(lease, target, &patch);
        }

        SimulationStepResult::Active
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::effects::{
        BlurEffect, IBlurEffect, IEffect, IImmutableEffect, IMutableEffect, ImmutableBlurEffect,
    };
    use crate::numerics::Vector3;
    use crate::rendering::composition::test_compositor::TestCompositor;
    use crate::{Rect, Vector3D};
    use std::any::Any;
    use std::cell::RefCell;
    use std::sync::Arc;

    fn blur(radius: f64) -> Arc<dyn IImmutableEffect> {
        Arc::new(ImmutableBlurEffect::new(radius))
    }

    crate::ferro_thread_local! {
        static EFFECT_CALLBACK: RefCell<Option<Box<dyn FnOnce()>>> = RefCell::new(None);
    }

    fn run_effect_callback() {
        let callback = EFFECT_CALLBACK.with(|slot| slot.borrow_mut().take());
        if let Some(callback) = callback {
            callback();
        }
    }

    // Immutable effects are Send + Sync, but their user-defined equality can
    // still call thread-local UI code. No cross-thread UI handles are needed.
    struct CallbackEffect {
        equal: bool,
    }

    impl IEffect for CallbackEffect {
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl IImmutableEffect for CallbackEffect {
        fn equals(&self, _: Option<&dyn IEffect>) -> bool {
            run_effect_callback();
            self.equal
        }
    }

    struct CallbackMutableEffect {
        radius: f64,
    }

    impl IEffect for CallbackMutableEffect {
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_blur_effect(&self) -> Option<&dyn IBlurEffect> {
            Some(self)
        }
        fn as_mutable_effect(&self) -> Option<&dyn IMutableEffect> {
            Some(self)
        }
    }

    impl IBlurEffect for CallbackMutableEffect {
        fn radius(&self) -> f64 {
            self.radius
        }
    }

    impl IMutableEffect for CallbackMutableEffect {
        fn to_immutable(&self) -> Arc<dyn IImmutableEffect> {
            run_effect_callback();
            blur(self.radius)
        }
    }

    #[test]
    fn effect_equality_finishes_before_a_lease_claims_and_records_its_write() {
        let services = TestCompositor::new();
        let comp = services.compositor.create_container_visual();
        let baseline: Arc<dyn IImmutableEffect> = Arc::new(CallbackEffect { equal: false });
        comp.set_effect(Some(baseline.clone()));
        let target = SimulationTarget::composition(comp.clone());
        let nested = Rc::new(RefCell::new(SimulationVisualLease::new()));
        let inner = nested.clone();
        let nested_target = target.clone();
        EFFECT_CALLBACK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                inner
                    .borrow_mut()
                    .apply(&nested_target, &SimulationVisualPatch::new().with_effect(blur(9.0)));
            }));
        });
        let outer_effect = blur(6.0);
        let mut outer = SimulationVisualLease::new();
        outer.apply(&target, &SimulationVisualPatch::new().with_effect(outer_effect.clone()));
        assert!(Arc::ptr_eq(&comp.effect().unwrap(), &outer_effect));
        nested.borrow_mut().release();
        assert!(Arc::ptr_eq(&comp.effect().unwrap(), &outer_effect));
        outer.release();
        assert!(Arc::ptr_eq(&comp.effect().unwrap(), &baseline));
    }

    #[test]
    fn effect_equality_is_discarded_when_its_callback_replaces_the_compared_value() {
        let services = TestCompositor::new();
        let comp = services.compositor.create_container_visual();
        comp.set_effect(Some(Arc::new(CallbackEffect { equal: true })));
        let replacement = blur(9.0);
        let reentrant_comp = comp.clone();
        let reentrant_effect = replacement.clone();
        EFFECT_CALLBACK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                reentrant_comp.set_effect(Some(reentrant_effect));
            }));
        });
        let requested = blur(6.0);
        let mut lease = SimulationVisualLease::new();
        lease.apply(
            &SimulationTarget::composition(comp.clone()),
            &SimulationVisualPatch::new().with_effect(requested.clone()),
        );
        assert!(Arc::ptr_eq(&comp.effect().unwrap(), &requested));
        lease.release();
        // The callback's direct application write preceded the lease's claim.
        assert!(Arc::ptr_eq(&comp.effect().unwrap(), &replacement));
    }

    #[test]
    fn release_equality_preserves_a_nested_owner_and_its_original_baseline() {
        let services = TestCompositor::new();
        let comp = services.compositor.create_container_visual();
        let baseline = blur(2.0);
        comp.set_effect(Some(baseline.clone()));
        let target = SimulationTarget::composition(comp.clone());
        let mut first = SimulationVisualLease::new();
        first.apply(
            &target,
            &SimulationVisualPatch::new().with_effect(Arc::new(CallbackEffect { equal: false })),
        );
        let nested = Rc::new(RefCell::new(SimulationVisualLease::new()));
        let inner = nested.clone();
        let nested_target = target.clone();
        let replacement = blur(9.0);
        let nested_effect = replacement.clone();
        EFFECT_CALLBACK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                inner
                    .borrow_mut()
                    .apply(&nested_target, &SimulationVisualPatch::new().with_effect(nested_effect));
            }));
        });
        first.release();
        assert!(Arc::ptr_eq(&comp.effect().unwrap(), &replacement));
        nested.borrow_mut().release();
        assert!(Arc::ptr_eq(&comp.effect().unwrap(), &baseline));
    }

    #[test]
    fn styled_effect_snapshot_cannot_overwrite_a_nested_effect_or_transform_owner() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        visual.set_translation(Vector3D::new(2.0, 3.0, 0.0));
        visual.set_effect(Some(Rc::new(CallbackMutableEffect { radius: 2.0 })));
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        let target = SimulationTarget::visual(visual.clone());
        let mut first = SimulationVisualLease::new();
        first.apply(
            &target,
            &SimulationVisualPatch::new()
                .with_translation_2d(10.0, 20.0)
                .with_effect(blur(6.0)),
        );
        let nested = Rc::new(RefCell::new(SimulationVisualLease::new()));
        let inner = nested.clone();
        let nested_target = target.clone();
        let replacement = blur(9.0);
        let nested_effect = replacement.clone();
        EFFECT_CALLBACK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                inner.borrow_mut().apply(
                    &nested_target,
                    &SimulationVisualPatch::new()
                        .with_translation_2d(30.0, 40.0)
                        .with_effect(nested_effect),
                );
            }));
        });
        first.release();
        assert!(Arc::ptr_eq(&comp.effect().unwrap(), &replacement));
        assert_eq!(comp.translation(), Vector3D::new(30.0, 40.0, 0.0));
        nested.borrow_mut().release();
        assert!(comp.effect().unwrap().equals(Some(blur(2.0).as_ref())));
        assert_eq!(comp.translation(), Vector3D::new(2.0, 3.0, 0.0));
    }

    #[test]
    fn legacy_effect_write_claims_after_reentrant_equality() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        comp.set_effect(Some(Arc::new(CallbackEffect { equal: false })));
        let target = SimulationTarget::visual(visual.clone());
        let nested = Rc::new(RefCell::new(SimulationVisualLease::new()));
        let inner = nested.clone();
        let nested_target = target.clone();
        EFFECT_CALLBACK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                inner
                    .borrow_mut()
                    .apply(&nested_target, &SimulationVisualPatch::new().with_effect(blur(9.0)));
            }));
        });
        let requested = blur(6.0);
        SimulationVisualPatch::new()
            .with_effect(requested.clone())
            .apply_to_visual(&visual);
        nested.borrow_mut().release();
        assert!(Arc::ptr_eq(&comp.effect().unwrap(), &requested));
        target.reset_to_identity(true);
        assert!(comp.effect().is_none());
    }

    #[test]
    fn legacy_unowned_effect_clear_preserves_a_lease_claimed_during_style_snapshot() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        visual.set_effect(Some(Rc::new(CallbackMutableEffect { radius: 2.0 })));
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        comp.set_effect(Some(blur(6.0)));
        let target = SimulationTarget::visual(visual.clone());
        let nested = Rc::new(RefCell::new(SimulationVisualLease::new()));
        let inner = nested.clone();
        let replacement = blur(9.0);
        let nested_effect = replacement.clone();
        EFFECT_CALLBACK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                inner
                    .borrow_mut()
                    .apply(&target, &SimulationVisualPatch::new().with_effect(nested_effect));
            }));
        });
        SimulationVisualPatch::new().without_effect().apply_to_visual(&visual);
        assert!(Arc::ptr_eq(&comp.effect().unwrap(), &replacement));
        nested.borrow_mut().release();
        assert!(comp.effect().unwrap().equals(Some(blur(2.0).as_ref())));
    }

    #[test]
    fn ui_synchronization_preserves_a_lease_claimed_during_effect_equality() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        let styled = BlurEffect::new();
        styled.set_radius(2.0);
        visual.set_effect(Some((&styled).into()));
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        comp.set_effect(Some(Arc::new(CallbackEffect { equal: false })));
        let target = SimulationTarget::visual(visual.clone());
        let nested = Rc::new(RefCell::new(SimulationVisualLease::new()));
        let inner = nested.clone();
        let replacement = blur(9.0);
        let nested_effect = replacement.clone();
        EFFECT_CALLBACK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                inner
                    .borrow_mut()
                    .apply(&target, &SimulationVisualPatch::new().with_effect(nested_effect));
            }));
        });
        visual.synchronize_composition_properties();
        assert!(Arc::ptr_eq(&comp.effect().unwrap(), &replacement));
        nested.borrow_mut().release();
        assert!(comp.effect().unwrap().equals(Some(blur(2.0).as_ref())));
    }

    #[test]
    fn ui_synchronization_preserves_a_lease_claimed_during_styled_effect_snapshot() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        visual.set_effect(Some(Rc::new(CallbackMutableEffect { radius: 2.0 })));
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        comp.set_effect(Some(blur(6.0)));
        let target = SimulationTarget::visual(visual.clone());
        let nested = Rc::new(RefCell::new(SimulationVisualLease::new()));
        let inner = nested.clone();
        let replacement = blur(9.0);
        let nested_effect = replacement.clone();
        EFFECT_CALLBACK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                inner
                    .borrow_mut()
                    .apply(&target, &SimulationVisualPatch::new().with_effect(nested_effect));
            }));
        });
        visual.synchronize_composition_properties();
        assert!(Arc::ptr_eq(&comp.effect().unwrap(), &replacement));
        nested.borrow_mut().release();
        assert!(comp.effect().unwrap().equals(Some(blur(2.0).as_ref())));
    }

    #[test]
    fn last_writer_owns_equal_values_and_old_release_cannot_clear_new_lease() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        visual.set_translation(Vector3D::new(2.0, 3.0, 0.0));
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        let target = SimulationTarget::visual(visual.clone());
        let mut first = SimulationVisualLease::new();
        let mut second = SimulationVisualLease::new();
        let patch = SimulationVisualPatch::new().with_translation_2d(20.0, 30.0);
        assert!(first.apply(&target, &patch));
        assert!(second.apply(&target, &patch));
        first.release();
        assert_eq!(comp.translation(), Vector3D::new(20.0, 30.0, 0.0));
        assert!(comp.has_simulation_override(CompositionVisual::SIMULATION_TRANSLATION));
        visual.set_translation(Vector3D::new(7.0, 8.0, 0.0));
        visual.synchronize_composition_properties();
        assert_eq!(comp.translation(), Vector3D::new(20.0, 30.0, 0.0));
        second.release();
        assert_eq!(comp.translation(), Vector3D::new(7.0, 8.0, 0.0));
        assert!(!comp.has_simulation_property_baselines());
    }

    #[test]
    fn separate_properties_release_independently_and_restore_late_facades() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        visual.set_bounds(Rect::new(1.0, 2.0, 40.0, 50.0));
        visual.set_opacity(0.8);
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        comp.set_scale(Vector3D::new(1.2, 1.3, 1.0));
        let target = SimulationTarget::visual(visual.clone());
        let mut motion = SimulationVisualLease::new();
        let mut opacity = SimulationVisualLease::new();
        motion.apply(
            &target,
            &SimulationVisualPatch::new()
                .with_offset(10.0, 20.0, 0.0)
                .with_scale_2d(2.0, 2.0),
        );
        opacity.apply(&target, &SimulationVisualPatch::new().with_opacity(0.4));
        visual.set_bounds(Rect::new(11.0, 12.0, 40.0, 50.0));
        visual.set_opacity(0.9);
        motion.release();
        assert_eq!(comp.offset(), Vector3D::new(11.0, 12.0, 0.0));
        assert_eq!(comp.scale(), Vector3D::new(1.2, 1.3, 1.0));
        assert_eq!(comp.opacity(), 0.4);
        opacity.release();
        assert_eq!(comp.opacity(), 0.9);
    }

    #[test]
    fn releasing_ui_lease_preserves_direct_overrides_without_resynchronizing_other_fields() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        visual.set_translation(Vector3D::new(1.0, 2.0, 0.0));
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        let mut lease = SimulationVisualLease::new();
        lease.apply(
            &SimulationTarget::visual(visual.clone()),
            &SimulationVisualPatch::new()
                .with_translation_2d(20.0, 30.0)
                .with_opacity(0.4),
        );
        comp.set_translation(Vector3D::new(90.0, 91.0, 0.0));
        comp.set_opacity(0.2);
        comp.set_scale(Vector3D::new(3.0, 4.0, 1.0));
        visual.set_translation(Vector3D::new(8.0, 9.0, 0.0));
        visual.set_opacity(0.7);
        lease.release();
        assert_eq!(comp.translation(), Vector3D::new(90.0, 91.0, 0.0));
        assert_eq!(comp.opacity(), 0.2);
        assert_eq!(comp.scale(), Vector3D::new(3.0, 4.0, 1.0));
        assert!(!comp.has_simulation_property_baselines());
    }

    #[test]
    fn pure_composition_effect_release_restores_baseline_and_keeps_motion_owned() {
        let services = TestCompositor::new();
        let comp = services.compositor.create_container_visual();
        let base = blur(2.0);
        comp.set_effect(Some(base.clone()));
        comp.set_translation(Vector3D::new(3.0, 4.0, 0.0));
        let target = SimulationTarget::composition(comp.clone());
        let mut lease = SimulationVisualLease::new();
        lease.apply(
            &target,
            &SimulationVisualPatch::new()
                .with_translation_2d(30.0, 40.0)
                .with_effect(blur(8.0)),
        );
        lease.apply(&target, &SimulationVisualPatch::new().without_effect());
        assert!(Arc::ptr_eq(&comp.effect().unwrap(), &base));
        assert_eq!(comp.translation(), Vector3D::new(30.0, 40.0, 0.0));
        assert!(comp.has_simulation_override(CompositionVisual::SIMULATION_TRANSLATION));
        lease.release();
        assert_eq!(comp.translation(), Vector3D::new(3.0, 4.0, 0.0));
    }

    #[test]
    fn ui_effect_release_restores_current_style_and_respects_other_effect_owner() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        let target = SimulationTarget::visual(visual.clone());
        let mut first = SimulationVisualLease::new();
        let mut second = SimulationVisualLease::new();
        let effect = blur(4.0);
        let patch = SimulationVisualPatch::new().with_effect(effect.clone());
        first.apply(&target, &patch);
        second.apply(&target, &patch);
        first.apply(&target, &SimulationVisualPatch::new().without_effect());
        assert!(Arc::ptr_eq(&comp.effect().unwrap(), &effect));
        assert!(comp.has_simulation_effect_override());
        let styled = BlurEffect::new();
        styled.set_radius(7.0);
        let styled: Rc<dyn IEffect> = (&styled).into();
        visual.set_effect(Some(styled));
        second.release();
        assert!(comp.effect().unwrap().equals(Some(blur(7.0).as_ref())));
        assert!(!comp.has_simulation_effect_override());
    }

    #[test]
    fn external_effect_replacement_survives_clear_and_drop() {
        let services = TestCompositor::new();
        let comp = services.compositor.create_container_visual();
        let target = SimulationTarget::composition(comp.clone());
        let mut lease = SimulationVisualLease::new();
        lease.apply(&target, &SimulationVisualPatch::new().with_effect(blur(3.0)));
        let replacement = blur(9.0);
        comp.set_effect(Some(replacement.clone()));
        lease.apply(&target, &SimulationVisualPatch::new().without_effect());
        drop(lease);
        assert!(Arc::ptr_eq(&comp.effect().unwrap(), &replacement));
    }

    #[test]
    fn changing_backing_releases_previous_values_and_retains_neither_visual() {
        let services = TestCompositor::new();
        let first = services.compositor.create_container_visual();
        let second = services.compositor.create_container_visual();
        first.set_translation(Vector3D::new(1.0, 2.0, 0.0));
        second.set_translation(Vector3D::new(3.0, 4.0, 0.0));
        let mut lease = SimulationVisualLease::new();
        let patch = SimulationVisualPatch::new().with_translation_2d(10.0, 20.0);
        let before = Rc::strong_count(&first);
        lease.apply(&SimulationTarget::composition(first.clone()), &patch);
        assert_eq!(Rc::strong_count(&first), before);
        lease.apply(&SimulationTarget::composition(second.clone()), &patch);
        assert_eq!(first.translation(), Vector3D::new(1.0, 2.0, 0.0));
        drop(lease);
        assert_eq!(second.translation(), Vector3D::new(3.0, 4.0, 0.0));
    }

    #[test]
    fn legacy_reset_cannot_release_a_lease_and_keeps_external_legacy_overrides() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        let target = SimulationTarget::visual(visual.clone());
        let mut lease = SimulationVisualLease::new();
        lease.apply(&target, &SimulationVisualPatch::new().with_translation_2d(10.0, 20.0));
        SimulationVisualPatch::new().with_opacity(0.4).apply_to_visual(&visual);
        comp.set_opacity(0.6);
        target.reset_to_identity(true);
        assert_eq!(comp.translation(), Vector3D::new(10.0, 20.0, 0.0));
        assert_eq!(comp.opacity(), 0.6);
        assert!(comp.has_simulation_override(CompositionVisual::SIMULATION_TRANSLATION));
    }

    #[test]
    fn disposing_a_retained_backing_releases_captured_effect_resources() {
        let services = TestCompositor::new();
        let comp = services.compositor.create_container_visual();
        let baseline = blur(2.0);
        comp.set_effect(Some(baseline.clone()));
        let mut lease = SimulationVisualLease::new();
        lease.apply(
            &SimulationTarget::composition(comp.clone()),
            &SimulationVisualPatch::new().with_effect(blur(8.0)),
        );
        assert_eq!(Arc::strong_count(&baseline), 2);
        comp.dispose();
        lease.release();
        assert_eq!(Arc::strong_count(&baseline), 1);
        assert!(!comp.has_simulation_property_baselines());
    }

    #[test]
    fn simulation_owned_properties_survive_repaint_and_restore_current_facades() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        visual.set_bounds(Rect::new(10.0, 20.0, 100.0, 50.0));
        visual.set_opacity(0.7);
        visual.set_translation(Vector3D::new(1.0, 2.0, 0.0));
        visual.set_rotation(30.0);
        visual.set_scale(Vector3::new(1.1, 1.2, 1.0));
        visual.set_center_point(Vector3::new(3.0, 4.0, 0.0));
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        let patch = SimulationVisualPatch::new()
            .with_offset(50.0, 60.0, 0.0)
            .with_translation(11.0, 12.0, 0.0)
            .with_rotation_angle(1.2)
            .with_scale(1.8, 1.9, 1.0)
            .with_center_point(7.0, 8.0, 0.0)
            .with_opacity(0.3);
        assert!(patch.apply_to_visual(&visual));

        // Hover/focus invalidation and concurrent layout/style changes must not clobber
        // an active simulation's claimed fields, but their new base values remain stored.
        visual.set_bounds(Rect::new(70.0, 80.0, 120.0, 60.0));
        visual.set_opacity(0.9);
        visual.set_translation(Vector3D::new(21.0, 22.0, 0.0));
        visual.set_rotation(60.0);
        visual.set_scale(Vector3::new(2.0, 3.0, 1.0));
        visual.set_center_point(Vector3::new(13.0, 14.0, 0.0));
        visual.synchronize_composition_properties();
        assert_eq!(comp.offset(), Vector3D::new(50.0, 60.0, 0.0));
        assert_eq!(comp.translation(), Vector3D::new(11.0, 12.0, 0.0));
        assert_eq!(comp.rotation_angle(), 1.2);
        assert_eq!(comp.scale(), Vector3D::new(1.8, 1.9, 1.0));
        assert_eq!(comp.center_point(), Vector3D::new(7.0, 8.0, 0.0));
        assert_eq!(comp.opacity(), 0.3);
        assert_eq!(comp.size(), crate::Vector::new(120.0, 60.0));

        SimulationTarget::visual(visual.clone()).reset_to_identity(false);
        assert_eq!(comp.offset(), Vector3D::new(70.0, 80.0, 0.0));
        assert_eq!(comp.translation(), Vector3D::new(21.0, 22.0, 0.0));
        assert!((comp.rotation_angle() - 60_f32.to_radians()).abs() < 1e-6);
        assert_eq!(comp.scale(), Vector3D::new(2.0, 3.0, 1.0));
        assert_eq!(comp.center_point(), Vector3D::new(13.0, 14.0, 0.0));
        assert_eq!(comp.opacity(), 0.9);
        assert_eq!(comp.simulation_property_overrides(), 0);
    }

    #[test]
    fn scrolling_leaves_an_offset_of_a_simulation_alone() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        visual.set_bounds(Rect::new(0.0, 0.0, 100.0, 500.0));
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        let patch = SimulationVisualPatch::new().with_offset(5.0, 6.0, 0.0);
        assert!(patch.apply_to_visual(&visual));

        assert!(visual.apply_scroll_offset_fast_path(Rect::new(0.0, -40.0, 100.0, 500.0)));
        assert_eq!(comp.offset(), Vector3D::new(5.0, 6.0, 0.0));

        SimulationTarget::visual(visual.clone()).reset_to_identity(false);
        assert_eq!(comp.offset(), Vector3D::new(0.0, -40.0, 0.0));
        assert!(visual.apply_scroll_offset_fast_path(Rect::new(0.0, -80.0, 100.0, 500.0)));
        assert_eq!(comp.offset(), Vector3D::new(0.0, -80.0, 0.0));
    }

    #[test]
    fn partial_simulation_leaves_other_properties_live_and_restores_handoff_values() {
        let services = TestCompositor::new();
        let visual = Visual::new();
        visual.set_bounds(Rect::new(10.0, 20.0, 100.0, 50.0));
        let comp = visual.attach_to_compositor(&services.compositor);
        visual.synchronize_composition_properties();
        // These properties have never been claimed by a UI facade.
        comp.set_translation(Vector3D::new(3.0, 4.0, 0.0));
        comp.set_scale(Vector3D::new(2.0, 2.0, 1.0));
        SimulationVisualPatch::new()
            .with_translation_2d(40.0, 50.0)
            .apply_to_visual(&visual);
        visual.set_bounds(Rect::new(30.0, 40.0, 100.0, 50.0));
        visual.set_opacity(0.6);
        visual.synchronize_composition_properties();
        assert_eq!(comp.offset(), Vector3D::new(30.0, 40.0, 0.0));
        assert_eq!(comp.opacity(), 0.6);
        assert_eq!(comp.scale(), Vector3D::new(2.0, 2.0, 1.0));
        assert!(comp.has_simulation_override(CompositionVisual::SIMULATION_TRANSLATION));
        assert!(!comp.has_simulation_override(CompositionVisual::SIMULATION_OPACITY));

        // Claiming another field later captures its value at that time, not the start of
        // the unrelated translation simulation. Repeated updates do not overwrite it.
        comp.set_scale(Vector3D::new(4.0, 4.0, 1.0));
        SimulationVisualPatch::new()
            .with_scale_2d(1.2, 1.2)
            .apply_to_visual(&visual);
        SimulationVisualPatch::new()
            .with_scale_2d(1.5, 1.5)
            .apply_to_visual(&visual);
        SimulationTarget::visual(visual.clone()).reset_to_identity(false);
        assert_eq!(comp.translation(), Vector3D::new(3.0, 4.0, 0.0));
        assert_eq!(comp.scale(), Vector3D::new(4.0, 4.0, 1.0));
        assert_eq!(comp.opacity(), 0.6);
        assert!(!comp.has_simulation_property_baselines());
        // A second reset has no owned properties to clear.
        SimulationTarget::visual(visual).reset_to_identity(false);
        assert_eq!(comp.scale(), Vector3D::new(4.0, 4.0, 1.0));
    }

    #[test]
    fn pure_composition_target_keeps_existing_identity_reset_semantics() {
        let services = TestCompositor::new();
        let comp = services.compositor.create_container_visual();
        SimulationVisualPatch::new()
            .with_translation_2d(30.0, 40.0)
            .with_scale_2d(1.3, 1.4)
            .with_opacity(0.5)
            .apply_to_composition_visual(&comp);
        assert_eq!(comp.simulation_property_overrides(), 0);
        assert!(!comp.has_simulation_property_baselines());
        SimulationTarget::composition(comp.clone()).reset_to_identity(false);
        assert_eq!(comp.translation(), Vector3D::default());
        assert_eq!(comp.scale(), Vector3D::new(1.0, 1.0, 1.0));
        assert_eq!(comp.opacity(), 1.0);
    }
}
