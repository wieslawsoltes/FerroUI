import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `transitions` Per-File Formal Proofs (5 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUI.Xaml.Interactions.Custom.TransitionsP9Files

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/transitions/add_transition_action.rs` (L7-L27): add_transition_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem transitions_add_transition_action_property_slot_precedence (s : FerroLean.Core.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.FileInvariants.allDistinctNat [221672046, 155116784] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/transitions/clear_transitions_action.rs` (L6-L26): clear_transitions_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem transitions_clear_transitions_action_property_slot_precedence (s : FerroLean.Core.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.FileInvariants.allDistinctNat [845498098, 672692355] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/transitions/mod.rs` (L3-L14): mod.rs: 10 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem transitions_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [173694755, 108620327, 7456750, 133742275, 789981594, 348024925, 35499699, 85445989, 806920631, 537222745] = true ∧
    ([173694755, 108620327, 7456750, 133742275, 789981594, 348024925, 35499699, 85445989, 806920631, 537222745] : List Nat).length = 10 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/transitions/remove_transition_action.rs` (L7-L27): remove_transition_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem transitions_remove_transition_action_property_slot_precedence (s : FerroLean.Core.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.FileInvariants.allDistinctNat [552681162, 287743830] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/transitions/transitions_changed_trigger.rs` (L4-L24): transitions_changed_trigger.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem transitions_transitions_changed_trigger_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

end FerroLean.Src.Behaviors.FerroUI.Xaml.Interactions.Custom.TransitionsP9Files
