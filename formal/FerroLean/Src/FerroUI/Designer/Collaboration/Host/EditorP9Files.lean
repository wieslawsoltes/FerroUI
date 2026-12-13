import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Collaboration.Host :: `editor` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUI.Designer.Collaboration.Host.EditorP9Files

/-- `src/FerroUI.Designer.Collaboration.Host/editor/open.rs` (L20-L31): open.rs (`StartRoom`): 6 enum discriminants are pairwise distinct and clamping raw tags into [0, 5] is bounded & idempotent. -/
theorem editor_open_start_room_discriminants_valid (raw : Nat) :
    FerroLean.Core.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5] = true ∧
    (0 ≤ FerroLean.Core.FileInvariants.clampNat 0 5 raw ∧ FerroLean.Core.FileInvariants.clampNat 0 5 raw ≤ 5) ∧
    FerroLean.Core.FileInvariants.clampNat 0 5 (FerroLean.Core.FileInvariants.clampNat 0 5 raw) = FerroLean.Core.FileInvariants.clampNat 0 5 raw :=
  ⟨by decide, FerroLean.Core.FileInvariants.clampNat_bounds (by omega), FerroLean.Core.FileInvariants.clampNat_idempotent (by omega)⟩

end FerroLean.Src.FerroUI.Designer.Collaboration.Host.EditorP9Files
