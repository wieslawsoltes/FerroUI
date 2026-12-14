import FerroLean.Core.Models.UnicodeBidiAndBreaking

/-!
  # FerroLean.Src.FerroUIAnimatedVisuals.Root
-/

namespace FerroLean.Src.FerroUIAnimatedVisuals.Root
open FerroLean.Core.Models.UnicodeBidiAndBreaking

/-- `AnimatedVisuals::Clock` progress clamping stays strictly within `[0, length]`. -/
def animClockClamp (offset len : Nat) : Nat × Bool :=
  if offset ≥ len then (len, true) else (offset, false)

theorem anim_visuals_clock_bounded (offset len : Nat) :
    (animClockClamp offset len).1 ≤ len := by
  unfold animClockClamp
  split <;> omega

end FerroLean.Src.FerroUIAnimatedVisuals.Root
