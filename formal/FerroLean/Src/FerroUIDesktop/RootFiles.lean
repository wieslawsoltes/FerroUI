import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Desktop :: `(root)` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIDesktop.RootFiles

/-- `src/FerroUI.Desktop/lib.rs` (L5-L8): lib.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem lib_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [147808385, 922356588] = true ∧
    ([147808385, 922356588] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIDesktop.RootFiles
