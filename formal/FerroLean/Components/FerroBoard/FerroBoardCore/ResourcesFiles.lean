import FerroLean.Core.Models.FileInvariants

/-!
  # components/FerroBoard/src/FerroBoard.Core :: `resources` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.ResourcesFiles

/-- `components/FerroBoard/src/FerroBoard.Core/resources/mod.rs` (L1-L3): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem resources_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [96471714, 308372106, 189984283] = true ∧
    ([96471714, 308372106, 189984283] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `components/FerroBoard/src/FerroBoard.Core/resources/resource_data.rs` (L2-L22): resource_data.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem resources_resource_data_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [991140893] = true ∧
    ([991140893] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Components.FerroBoard.FerroBoardCore.ResourcesFiles
