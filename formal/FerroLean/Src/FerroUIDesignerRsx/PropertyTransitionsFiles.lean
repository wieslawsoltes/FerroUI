import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Rsx :: `property_transitions` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIDesignerRsx.PropertyTransitionsFiles

/-- `src/FerroUI.Designer.Rsx/property_transitions/syntax.rs` (L34-L42): syntax.rs (`EasingOperand`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem property_transitions_syntax_easing_operand_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIDesignerRsx.PropertyTransitionsFiles
