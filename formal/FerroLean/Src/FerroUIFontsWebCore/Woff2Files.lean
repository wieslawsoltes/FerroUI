import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Fonts.Web.Core :: `woff2` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIFontsWebCore.Woff2Files

/-- `src/FerroUI.Fonts.Web.Core/woff2/glyf.rs` (L9-L24): glyf.rs: 9 extracted bitflag masks are pairwise disjoint (m_i &&& m_j = 0) and pairwise distinct. -/
theorem woff2_glyf_bitflags_pairwise_disjoint :
    FerroLean.Core.Models.FileInvariants.pairwiseDisjointMasks [1, 2, 4, 8, 16, 32, 64, 128, 256] = true ∧
    FerroLean.Core.Models.FileInvariants.allDistinctNat [1, 2, 4, 8, 16, 32, 64, 128, 256] = true ∧
    ([1, 2, 4, 8, 16, 32, 64, 128, 256] : List Nat).length = 9 :=
  by decide

/-- `src/FerroUI.Fonts.Web.Core/woff2/testing.rs` (L30-L37): testing.rs (`Outline`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem woff2_testing_outline_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIFontsWebCore.Woff2Files
