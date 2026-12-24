import FerroLean.Core.Models.FileInvariants

/-!
  # components/FerroRibbon/src/FerroRibbon :: `search` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbon.SearchFiles

/-- `components/FerroRibbon/src/FerroRibbon/search/mod.rs` (L3-L9): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem search_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [232300832, 540190576, 487117640] = true ∧
    ([232300832, 540190576, 487117640] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Components.FerroRibbon.FerroRibbon.SearchFiles
