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

/-- Active gating for `ProgressRingVisualHost`: plays iff both `is_active` and `is_effectively_visible`. -/
def ringHostActive (isActive isEffectivelyVisible : Bool) : Bool :=
  isActive && isEffectivelyVisible

/-- Background brush alpha resolution: `none` yields transparent (`0`), `some a` preserves bounded alpha. -/
def ringHostBackgroundAlpha (bg : Option Nat) : Nat :=
  match bg with
  | none => 0
  | some a => min a 255

/-- `src/FerroUI.AnimatedVisuals/progress_ring_host.rs`: hidden or inactive rings pause their
    compositor loop, and an absent background brush maps to transparent alpha `0`. -/
theorem progress_ring_host_active_and_brush_alpha_sound
    (isActive isEffectivelyVisible : Bool) (bg : Option Nat) :
    ringHostActive false isEffectivelyVisible = false ∧
    ringHostActive isActive false = false ∧
    ringHostActive true true = true ∧
    ringHostBackgroundAlpha none = 0 ∧
    ringHostBackgroundAlpha bg ≤ 255 := by
  refine ⟨?_, ?_, rfl, rfl, ?_⟩
  · simp [ringHostActive]
  · simp [ringHostActive]
  · cases bg with
    | none => simp [ringHostBackgroundAlpha]
    | some a => simp [ringHostBackgroundAlpha]; omega

end FerroLean.Src.FerroUIAnimatedVisuals.Root
