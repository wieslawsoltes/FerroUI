import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Fonts.Web.Core :: `sfnt` Per-File Formal Proofs (5 source files)
-/

namespace FerroLean.Src.FerroUIFontsWebCore.SfntFiles

/-- `src/FerroUI.Fonts.Web.Core/sfnt/deep.rs` (L38-L49): deep.rs: 5 extracted bitflag masks are pairwise disjoint (m_i &&& m_j = 0) and pairwise distinct. -/
theorem sfnt_deep_bitflags_pairwise_disjoint :
    FerroLean.Core.Models.FileInvariants.pairwiseDisjointMasks [1048576, 16, 32768, 16384, 8192] = true ∧
    FerroLean.Core.Models.FileInvariants.allDistinctNat [1048576, 16, 32768, 16384, 8192] = true ∧
    ([1048576, 16, 32768, 16384, 8192] : List Nat).length = 5 :=
  by decide

/-- `src/FerroUI.Fonts.Web.Core/sfnt/glyf.rs` (L7-L22): glyf.rs: 9 extracted bitflag masks are pairwise disjoint (m_i &&& m_j = 0) and pairwise distinct. -/
theorem sfnt_glyf_bitflags_pairwise_disjoint :
    FerroLean.Core.Models.FileInvariants.pairwiseDisjointMasks [1, 8, 32, 64, 128, 256, 2, 4, 16] = true ∧
    FerroLean.Core.Models.FileInvariants.allDistinctNat [1, 8, 32, 64, 128, 256, 2, 4, 16] = true ∧
    ([1, 8, 32, 64, 128, 256, 2, 4, 16] : List Nat).length = 9 :=
  by decide

/-- `src/FerroUI.Fonts.Web.Core/sfnt/metrics.rs` (L115-L130): metrics.rs: clamping into [16, 16384] (scale 1x) preserves interval bounds, idempotence, and monotonicity. -/
theorem sfnt_metrics_clamp_bounds_and_mono (x y : Int) (hxy : x ≤ y) :
    (16 ≤ FerroLean.Core.Models.FileInvariants.clampInt 16 16384 x ∧ FerroLean.Core.Models.FileInvariants.clampInt 16 16384 x ≤ 16384) ∧
    FerroLean.Core.Models.FileInvariants.clampInt 16 16384 (FerroLean.Core.Models.FileInvariants.clampInt 16 16384 x) = FerroLean.Core.Models.FileInvariants.clampInt 16 16384 x ∧
    FerroLean.Core.Models.FileInvariants.clampInt 16 16384 x ≤ FerroLean.Core.Models.FileInvariants.clampInt 16 16384 y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_idempotent (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_mono (by omega) hxy⟩

/-- `src/FerroUI.Fonts.Web.Core/sfnt/palette.rs` (L41-L56): palette.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem sfnt_palette_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `src/FerroUI.Fonts.Web.Core/sfnt/sanitize.rs` (L56-L64): sanitize.rs (`Output`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem sfnt_sanitize_output_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIFontsWebCore.SfntFiles
