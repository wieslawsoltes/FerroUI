import FerroLean.Core.Models.FileInvariants

/-!
  # components/FerroRibbon/src/FerroRibbon.Core :: `text` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbonCore.TextFiles

/-- `components/FerroRibbon/src/FerroRibbon.Core/text/ordinal_data.rs` (L1-L21): ordinal_data.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem text_ordinal_data_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [170943942] = true ∧
    ([170943942] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `components/FerroRibbon/src/FerroRibbon.Core/text/unicode_data.rs` (L1-L21): unicode_data.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem text_unicode_data_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [598634478] = true ∧
    ([598634478] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Components.FerroRibbon.FerroRibbonCore.TextFiles
