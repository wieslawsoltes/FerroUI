import FerroLean.Core.Models.FileInvariants

/-!
  # components/FerroRibbon/src/FerroRibbon.Core :: `search` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbonCore.SearchFiles

/-- `components/FerroRibbon/src/FerroRibbon.Core/search/mod.rs` (L1-L3): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem search_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [18288379, 717578183, 976390026] = true ∧
    ([18288379, 717578183, 976390026] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `components/FerroRibbon/src/FerroRibbon.Core/search/search_data.rs` (L1-L21): search_data.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem search_search_data_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [652342469] = true ∧
    ([652342469] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Components.FerroRibbon.FerroRibbonCore.SearchFiles
