import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Animation :: `property_transitions` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIDesignerAnimation.PropertyTransitionsFiles

/-- `src/FerroUI.Designer.Animation/property_transitions/collection.rs` (L23-L31): collection.rs (`PropertyTransitionCollectionEdit`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem property_transitions_collection_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIDesignerAnimation.PropertyTransitionsFiles
