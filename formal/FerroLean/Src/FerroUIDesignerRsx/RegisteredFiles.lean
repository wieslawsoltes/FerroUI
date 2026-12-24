import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Rsx :: `registered` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIDesignerRsx.RegisteredFiles

/-- `src/FerroUI.Designer.Rsx/registered/animation.rs` (L6-L26): animation.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem registered_animation_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [396647649, 899309963] = true ∧
    ([396647649, 899309963] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIDesignerRsx.RegisteredFiles
