/-!
  # FerroLean.Src.FerroUILiveCharts.Motion
-/

namespace FerroLean.Src.FerroUILiveCharts.Motion

def stepRepeat (repeatCount count floorProgress : Nat) : Nat × Nat :=
  let remaining := count - repeatCount
  let cycles := min floorProgress remaining
  (repeatCount + cycles, cycles)

theorem motion_property_finite_repeat_budget_never_overshoots
    (repeatCount count floorProgress startTime delta : Nat) (hle : repeatCount ≤ count) :
    let (nextRepeat, cycles) := stepRepeat repeatCount count floorProgress
    nextRepeat ≤ count ∧
    repeatCount ≤ nextRepeat ∧
    (delta > 0 → (startTime + cycles * delta) % delta = startTime % delta) := by
  dsimp only [stepRepeat]
  refine ⟨by omega, by omega, ?_⟩
  intro _
  rw [Nat.add_mul_mod_self_right]

end FerroLean.Src.FerroUILiveCharts.Motion
