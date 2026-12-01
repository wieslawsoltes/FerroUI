//! Per-property ownership for simulations that temporarily drive a visual.

use super::{CompositionVisual, SimulationEffectUpdate, SimulationTarget, SimulationVisualPatch};
use crate::{Visual, WeakRef};
use std::rc::{Rc, Weak};
use std::sync::Arc;

const EFFECT: u8 = 1 << 6;
const ALL: u8 = (1 << 7) - 1;

/// Allocated only while a composition visual has simulated properties. A shared
/// baseline survives handoffs between simulations; only the last writer owns a
/// field. Ordinary composition visuals carry no per-property ownership arrays.
#[derive(Default)]
pub(super) struct SimulationPropertyState {
    baseline: SimulationVisualPatch,
    last: SimulationVisualPatch,
    owners: [usize; 7],
}

struct LeasedTarget {
    composition: Weak<CompositionVisual>,
    visual: Option<WeakRef<Visual>>,
}

/// A reversible, per-property simulation override of a composition or UI visual.
///
/// Keep one lease for each simulated target and use [`Self::apply`] (or
/// [`super::CompositionSimulationContext::apply_leased`]) to write sparse patches.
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
            self.release_fields(EFFECT);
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
        self.release_fields(ALL);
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
        composition.restore_simulation_properties(self.owner_id(), mask, visual.as_deref());
    }
}

impl Drop for SimulationVisualLease {
    fn drop(&mut self) {
        self.release();
    }
}

impl CompositionVisual {
    pub(super) const SIMULATION_EFFECT: u8 = EFFECT;
    pub(super) const SIMULATION_ALL: u8 = ALL;

    /// Keep the shared handoff baseline alive while effect snapshot/equality
    /// callbacks run. A nested lease can take over even without changing the
    /// value; only fields still owned and untouched after those callbacks restore.
    pub(super) fn restore_simulation_properties(&self, owner: usize, mask: u8, visual: Option<&Visual>) {
        if self.is_disposed() {
            // Release captured effects even when an inspector retains the backing.
            self.take_simulation_properties(owner, mask);
            return;
        }
        let mut restore = self.collect_simulation_properties(owner, mask, false);
        if let Some(visual) = visual {
            visual.update_simulation_restore_patch(&mut restore);
        }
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

    /// Normal UI synchronization and compatibility `Clear` both follow the
    /// styled effect when unowned. A callback can claim it or replace its value;
    /// either change takes precedence over this unowned synchronization.
    pub(crate) fn restore_unowned_simulation_effect(&self, styled: Option<Rc<dyn crate::media::effects::IEffect>>) {
        use crate::media::effects::EffectExtensions;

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

    pub(super) fn claim_simulation_properties(&self, patch: &SimulationVisualPatch, owner: usize) {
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
            requested |= EFFECT;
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
        if requested & EFFECT != 0 {
            if matches!(state.baseline.effect, SimulationEffectUpdate::Keep) {
                state.baseline.effect = snapshot_effect(self);
            }
            state.owners[6] = owner;
            self.simulation_effect_override.set(true);
        }
        self.simulation_property_baselines.set(Some(state));
        self.simulation_property_overrides
            .set(self.simulation_property_overrides.get() | (requested & !EFFECT));
    }

    pub(super) fn record_simulation_properties(&self, patch: &SimulationVisualPatch, owner: usize) {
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
    pub(super) fn take_simulation_properties(&self, owner: usize, mask: u8) -> SimulationVisualPatch {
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
        if mask & EFFECT != 0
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
                self.simulation_effect_override.set(false);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::effects::{
        BlurEffect, IBlurEffect, IEffect, IImmutableEffect, IMutableEffect, ImmutableBlurEffect,
    };
    use crate::rendering::composition::test_compositor::TestCompositor;
    use crate::{Rect, Vector3D};
    use std::any::Any;
    use std::cell::RefCell;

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
        assert!(!comp.simulation_property_baselines.is_some());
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
        assert!(!comp.simulation_property_baselines.is_some());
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
        assert!(!comp.simulation_property_baselines.is_some());
    }
}
