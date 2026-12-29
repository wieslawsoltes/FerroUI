import FerroLean.Core.Models.FileInvariants

namespace FerroLean.Src.FerroUIBase.Upstream122

theorem font_variation_settings_animator_contract (raw : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) =
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega),
    FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

theorem font_variation_settings_transition_contract (raw : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) =
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega),
    FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩


end FerroLean.Src.FerroUIBase.Upstream122
