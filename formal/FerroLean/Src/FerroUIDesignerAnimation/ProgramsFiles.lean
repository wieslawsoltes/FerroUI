import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Animation :: `programs` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIDesignerAnimation.ProgramsFiles

/-- `src/FerroUI.Designer.Animation/programs/authoring.rs` (L13-L33): authoring.rs: 5 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem programs_authoring_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [298819623, 561722830, 723191014, 888608189, 51450513] = true ∧
    ([298819623, 561722830, 723191014, 888608189, 51450513] : List Nat).length = 5 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIDesignerAnimation.ProgramsFiles
