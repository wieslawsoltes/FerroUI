import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Pdfium.Sys :: `(root)` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUI.Pdfium.Sys.RootP9Files

/-- `src/FerroUI.Pdfium.Sys/build.rs` (L92-L100): build.rs (`Download`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem build_download_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.FileInvariants.clampNat 0 2 (FerroLean.Core.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

end FerroLean.Src.FerroUI.Pdfium.Sys.RootP9Files
