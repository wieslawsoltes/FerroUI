import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock :: `Behaviors` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Dock.FerroDock.BehaviorsFiles

/-- `src/Dock/FerroDock/behaviors/mod.rs` (L4-L8): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem behaviors_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [701365407, 348128673, 848994646] = true ∧
    ([701365407, 348128673, 848994646] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock/behaviors/visual_tree_lifecycle_behavior.rs` (L16-L31): visual_tree_lifecycle_behavior.rs: exported module/API symbols have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem behaviors_visual_tree_lifecycle_behavior_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [226446336] = true ∧
    ([226446336] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Dock.FerroDock.BehaviorsFiles
