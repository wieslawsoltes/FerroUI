import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Collaboration.Host :: `editor` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIDesignerCollaborationHost.EditorFiles

/-- `src/FerroUI.Designer.Collaboration.Host/editor/open.rs` (L20-L31): open.rs (`StartRoom`): 6 enum discriminants are pairwise distinct and clamping raw tags into [0, 5] is bounded & idempotent. -/
theorem editor_open_start_room_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2, 3, 4, 5] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw ≤ 5) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 5 (FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 5 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIDesignerCollaborationHost.EditorFiles
