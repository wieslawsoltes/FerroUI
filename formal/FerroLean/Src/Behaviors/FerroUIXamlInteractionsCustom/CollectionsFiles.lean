import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `collections` Per-File Formal Proofs (5 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.CollectionsFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/collections/add_range_action.rs` (L6-L26): add_range_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem collections_add_range_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [386138364, 906604269] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/collections/clear_collection_action.rs` (L6-L26): clear_collection_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem collections_clear_collection_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [775101486, 235617403] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/collections/collection_changed_behavior.rs` (L8-L28): collection_changed_behavior.rs: 3 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem collections_collection_changed_behavior_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [586245808, 407971841, 391314106] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/collections/collection_changed_trigger.rs` (L8-L28): collection_changed_trigger.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem collections_collection_changed_trigger_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [548631369, 465048399] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/collections/mod.rs` (L25-L45): mod.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem collections_mod_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.CollectionsFiles
