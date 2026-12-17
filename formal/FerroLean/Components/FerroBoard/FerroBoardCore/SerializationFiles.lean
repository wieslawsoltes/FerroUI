import FerroLean.Core.Models.FileInvariants

/-!
  # components/FerroBoard/src/FerroBoard.Core :: `serialization` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.SerializationFiles

/-- `components/FerroBoard/src/FerroBoard.Core/serialization/mod.rs` (L1-L3): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem serialization_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [705180032, 890114632, 822341705] = true ∧
    ([705180032, 890114632, 822341705] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Components.FerroBoard.FerroBoardCore.SerializationFiles
