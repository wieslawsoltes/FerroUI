import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Rendering3D :: `cpu` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUI.Rendering3D.CpuP9Files

/-- `src/FerroUI.Rendering3D/cpu/mod.rs` (L700-L715): mod.rs: clamping into [0, 1] (scale 1x) preserves interval bounds, idempotence, and monotonicity. -/
theorem cpu_mod_clamp_bounds_and_mono (x y : Int) (hxy : x ≤ y) :
    (0 ≤ FerroLean.Core.FileInvariants.clampInt 0 1 x ∧ FerroLean.Core.FileInvariants.clampInt 0 1 x ≤ 1) ∧
    FerroLean.Core.FileInvariants.clampInt 0 1 (FerroLean.Core.FileInvariants.clampInt 0 1 x) = FerroLean.Core.FileInvariants.clampInt 0 1 x ∧
    FerroLean.Core.FileInvariants.clampInt 0 1 x ≤ FerroLean.Core.FileInvariants.clampInt 0 1 y :=
  ⟨FerroLean.Core.FileInvariants.clampInt_bounds (by omega), FerroLean.Core.FileInvariants.clampInt_idempotent (by omega), FerroLean.Core.FileInvariants.clampInt_mono (by omega) hxy⟩

end FerroLean.Src.FerroUI.Rendering3D.CpuP9Files
