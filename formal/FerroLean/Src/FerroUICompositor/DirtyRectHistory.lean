import FerroLean.Core.Models.FileInvariants

namespace FerroLean.Src.FerroUICompositor.DirtyRectHistory

theorem partial_presentation_dirty_rect_history_contract (raw : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 6 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 6 raw ≤ 6) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 6 (FerroLean.Core.Models.FileInvariants.clampNat 0 6 raw) =
    FerroLean.Core.Models.FileInvariants.clampNat 0 6 raw :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega),
    FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUICompositor.DirtyRectHistory
