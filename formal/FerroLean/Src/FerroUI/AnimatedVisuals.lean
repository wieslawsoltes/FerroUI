import FerroLean.Core.Models.UnicodeBidiAndBreaking

/-!
  # FerroLean.Src.FerroUI.AnimatedVisuals
-/

namespace FerroLean.Data

/-- `AnimatedVisuals::Clock` progress clamping stays strictly within `[0, length]`. -/
def animClockClamp (offset len : Nat) : Nat × Bool :=
  if offset ≥ len then (len, true) else (offset, false)

theorem anim_visuals_clock_bounded (offset len : Nat) :
    (animClockClamp offset len).1 ≤ len := by
  unfold animClockClamp
  split <;> omega

end FerroLean.Data
