import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Rendering3D :: `cpu` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIRendering3D.CpuFiles

/-- `src/FerroUI.Rendering3D/cpu/mod.rs` (L700-L715): mod.rs: clamping into [0, 1] (scale 1x) preserves interval bounds, idempotence, and monotonicity. -/
theorem cpu_mod_clamp_bounds_and_mono (x y : Int) (hxy : x ≤ y) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampInt 0 1 x ∧ FerroLean.Core.Models.FileInvariants.clampInt 0 1 x ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampInt 0 1 (FerroLean.Core.Models.FileInvariants.clampInt 0 1 x) = FerroLean.Core.Models.FileInvariants.clampInt 0 1 x ∧
    FerroLean.Core.Models.FileInvariants.clampInt 0 1 x ≤ FerroLean.Core.Models.FileInvariants.clampInt 0 1 y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_idempotent (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_mono (by omega) hxy⟩

end FerroLean.Src.FerroUIRendering3D.CpuFiles
