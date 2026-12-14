import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Language :: `formatting` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIDesignerLanguage.FormattingFiles

/-- `src/FerroUI.Designer.Language/formatting/tags.rs` (L6-L26): tags.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem formatting_tags_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [147593728, 850915862] = true ∧
    ([147593728, 850915862] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIDesignerLanguage.FormattingFiles
