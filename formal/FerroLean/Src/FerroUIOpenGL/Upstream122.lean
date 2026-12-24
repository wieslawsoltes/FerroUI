import FerroLean.Core.Models.FileInvariants

namespace FerroLean.Src.FerroUIOpenGL.Upstream122

theorem egl_partial_presentation_contract (raw : Nat) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) =
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega),
    FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

end FerroLean.Src.FerroUIOpenGL.Upstream122
