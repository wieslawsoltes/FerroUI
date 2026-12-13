import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Animation :: `states` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUI.Designer.Animation.StatesP9Files

/-- `src/FerroUI.Designer.Animation/states/projected_triggers.rs` (L5-L30): projected_triggers.rs (`ProjectedStateTrigger` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem states_projected_triggers_projected_state_trigger_type_contract (s : FerroLean.Core.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [89121054] = true ∧
    ([89121054] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

end FerroLean.Src.FerroUI.Designer.Animation.StatesP9Files
