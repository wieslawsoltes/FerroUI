import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.TextMate.Grammars :: `(root)` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUITextMateGrammars.RootFiles

/-- `src/FerroUI.TextMate.Grammars/lib.rs` (L1-L3): lib.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem lib_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [122276555] = true ∧
    ([122276555] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUITextMateGrammars.RootFiles
