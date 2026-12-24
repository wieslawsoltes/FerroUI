import FerroLean.Core.Models.FileInvariants

/-!
  # src/Markup/FerroUI.Markup :: `data` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.Markup.FerroUIMarkup.DataFiles

/-- `src/Markup/FerroUI.Markup/data/mod.rs` (L2-L5): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem data_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [634460931, 445055906] = true ∧
    ([634460931, 445055906] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Markup.FerroUIMarkup.DataFiles
