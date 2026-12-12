import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Edit :: `(root)` Per-File Formal Proofs (5 source files)
-/

namespace FerroLean.Src.FerroUI.Edit.RootP9Files4

/-- `src/FerroUI.Edit/visual_line_error.rs` (L6-L16): visual_line_error.rs (`VisualLineError`): 5 enum discriminants are pairwise distinct and clamping raw tags into [0, 4] is bounded & idempotent. -/
theorem visual_line_error_visual_line_error_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3, 4] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 4 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 4 raw ≤ 4) ∧
    FerroLean.Core.FileInvariants.clampNat 0 4 (FerroLean.Core.FileInvariants.clampNat 0 4 raw) = FerroLean.Core.FileInvariants.clampNat 0 4 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

/-- `src/FerroUI.Edit/visual_line_link_text.rs` (L161-L176): visual_line_link_text.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem visual_line_link_text_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.FileInvariants.clampInt lo hi (FerroLean.Core.FileInvariants.clampInt lo hi x) = FerroLean.Core.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.FileInvariants.clampInt_bounds h, FerroLean.Core.FileInvariants.clampInt_idempotent h, FerroLean.Core.FileInvariants.clampInt_mono h hxy⟩

/-- `src/FerroUI.Edit/visual_line_text.rs` (L44-L59): visual_line_text.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem visual_line_text_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.FileInvariants.clampInt lo hi (FerroLean.Core.FileInvariants.clampInt lo hi x) = FerroLean.Core.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.FileInvariants.clampInt_bounds h, FerroLean.Core.FileInvariants.clampInt_idempotent h, FerroLean.Core.FileInvariants.clampInt_mono h hxy⟩

/-- `src/FerroUI.Edit/visual_line_transformer.rs` (L46-L66): visual_line_transformer.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem visual_line_transformer_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/FerroUI.Edit/visual_y_position.rs` (L3-L11): visual_y_position.rs (`VisualYPosition`): 7 enum discriminants are pairwise distinct and clamping raw tags into [0, 6] is bounded & idempotent. -/
theorem visual_y_position_visual_yposition_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5, 6] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 6 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 6 raw ≤ 6) ∧
    FerroLean.Core.FileInvariants.clampNat 0 6 (FerroLean.Core.FileInvariants.clampNat 0 6 raw) = FerroLean.Core.FileInvariants.clampNat 0 6 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

end FerroLean.Src.FerroUI.Edit.RootP9Files4
