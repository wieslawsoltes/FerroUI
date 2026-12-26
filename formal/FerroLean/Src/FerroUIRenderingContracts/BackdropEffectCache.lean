import FerroLean.Core.Models.FileInvariants

namespace FerroLean.Src.FerroUIRenderingContracts.BackdropEffectCache

theorem backdrop_effect_cache_contract (raw : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw ≤ 4) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 4 (FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw) =
    FerroLean.Core.Models.FileInvariants.clampNat 0 4 raw :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega),
    FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIRenderingContracts.BackdropEffectCache
