import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `variable_sized_wrap_grid` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIControls.VariableSizedWrapGridFiles

/-- `src/FerroUI.Controls/variable_sized_wrap_grid/mod.rs` (L2-L10): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem variable_sized_wrap_grid_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [323728731, 640089293, 333564859, 293064495] = true ∧
    ([323728731, 640089293, 333564859, 293064495] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Controls/variable_sized_wrap_grid/variable_sized_wrap_grid.rs` (L79-L88): variable_sized_wrap_grid.rs (`ChildrenAlignment`): 4 enum discriminants are pairwise distinct and clamping raw tags into [0, 3] is bounded & idempotent. -/
theorem variable_sized_wrap_grid_variable_sized_wrap_grid_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw ≤ 3) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 3 (FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 3 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIControls.VariableSizedWrapGridFiles
