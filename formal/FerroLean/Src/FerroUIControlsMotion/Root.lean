/-!
  # FerroLean.Src.FerroUIControlsMotion.Root
-/

namespace FerroLean.Src.FerroUIControlsMotion.Root

-- 15. src/FerroUI.Controls.Motion (`implicit_transitions.rs:L24-26`)
def ticksToNanosSaturating (ticks : Int) (maxU64 : Nat) : Nat :=
  if ticks < 0 then 0 else min maxU64 (ticks.toNat * 100)

theorem controls_motion_ticks_nonneg_and_monotone (t1 t2 : Int) (maxU64 : Nat) (hle : t1 ≤ t2) :
    ticksToNanosSaturating t1 maxU64 ≤ ticksToNanosSaturating t2 maxU64 ∧
    (t1 < 0 → ticksToNanosSaturating t1 maxU64 = 0) := by
  unfold ticksToNanosSaturating
  constructor
  · split <;> split <;> omega
  · intro h; simp [h]

end FerroLean.Src.FerroUIControlsMotion.Root
