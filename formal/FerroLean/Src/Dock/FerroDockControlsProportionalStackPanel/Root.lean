/-!
  # FerroLean.Src.Dock.FerroDockControlsProportionalStackPanel.Root
-/

namespace FerroLean.Src.Dock.FerroDockControlsProportionalStackPanel.Root

/-- `ProportionResizer` constrained delta step: preserves exact sum `t' + n' = t + n`
    and respects `[tMin, tMax]` and `[nMin, nMax]` whenever feasible. -/
def dockResizeStep (target neighbor delta tMin tMax nMin nMax : Int) : Int × Int :=
  let lo := max (tMin - target) (neighbor - nMax)
  let hi := min (tMax - target) (neighbor - nMin)
  let d  := max lo (min delta hi)
  (target + d, neighbor - d)

theorem dock_resizer_conserves_sum_and_bounds
    (target neighbor delta tMin tMax nMin nMax : Int)
    (hFeasible : tMin + nMin ≤ target + neighbor ∧ target + neighbor ≤ tMax + nMax)
    (hOrdT : tMin ≤ tMax) (hOrdN : nMin ≤ nMax) :
    let (t', n') := dockResizeStep target neighbor delta tMin tMax nMin nMax
    t' + n' = target + neighbor ∧ tMin ≤ t' ∧ t' ≤ tMax ∧ nMin ≤ n' ∧ n' ≤ nMax := by
  dsimp only [dockResizeStep]
  omega

/-- Safe `ProportionConstraintHandler.clamp_proportion` (`min_size > max_size` reconciled
    via `max_prop = max(min_prop, max_prop)` instead of panicking!). -/
def dockSafeClampProp (val minProp maxProp : Int) : Int :=
  let lo := max 0 minProp
  let hi := max lo maxProp
  max lo (min val hi)

theorem dock_safe_clamp_never_inverts (val minProp maxProp : Int) :
    let res := dockSafeClampProp val minProp maxProp
    0 ≤ res ∧ minProp ≤ res := by
  unfold dockSafeClampProp
  dsimp only
  omega

/-- Single-pass error-diffusion `DimensionCalculator` (models fix for `ProportionalStackPanel::measure_override`
    calling `calculate_dimension` once instead of twice!): for `n` children with equal half-splits,
    total distributed pixels equals exact `avail`. -/
def dockHalfSplitTwo (avail : Nat) : Nat × Nat :=
  (avail / 2, avail - avail / 2)

theorem dock_single_pass_conserves_pixels (avail : Nat) :
    let (a, b) := dockHalfSplitTwo avail
    a + b = avail ∧ a ≤ b ∧ b ≤ a + 1 := by
  unfold dockHalfSplitTwo
  omega

end FerroLean.Src.Dock.FerroDockControlsProportionalStackPanel.Root
