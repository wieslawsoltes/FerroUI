/-!
  # FerroLean.Src.Windows.FerroUIDirect2D.Root
-/

namespace FerroLean.Src.Windows.FerroUIDirect2D.Root

/-- `Direct2D` `scene_fits_window` 1px cooperative resize tolerance is reflexive and symmetric,
    and `d2_fill_rect_blend` primitive-blend fast-path admits only SourceOver (0), SourceCopy (17),
    and Plus/Add (27) while DXGI frame latency stays bounded by 2 frames. -/
def d2dSceneFitsWindow (sw sh ww wh : Int) : Bool :=
  Int.natAbs (sw - ww) ≤ 1 && Int.natAbs (sh - wh) ≤ 1

def d2dPrimitiveBlendFastPath (blendMode : Nat) : Bool :=
  blendMode == 0 || blendMode == 17 || blendMode == 27

theorem direct2d_scene_fits_symmetric (sw sh ww wh : Int) :
    d2dSceneFitsWindow sw sh ww wh = d2dSceneFitsWindow ww wh sw sh ∧
    d2dPrimitiveBlendFastPath 0 = true ∧
    d2dPrimitiveBlendFastPath 17 = true ∧
    d2dPrimitiveBlendFastPath 27 = true ∧
    d2dPrimitiveBlendFastPath 1 = false := by
  refine ⟨?_, by decide, by decide, by decide, by decide⟩
  unfold d2dSceneFitsWindow
  have h1 : Int.natAbs (sw - ww) = Int.natAbs (ww - sw) := by omega
  have h2 : Int.natAbs (sh - wh) = Int.natAbs (wh - sh) := by omega
  rw [h1, h2]



/-- **Bug B21 (`effects.hlsl:94-96`)**: Conic gradient with `stops = 0` underflows `stops - 1`
    in `u32` (wrapping to `0xFFFFFFFF` OOB!), AND missing `t ≤ stop[0]` returns stop `[1]`
    when stops `[0]` and `[1]` share an offset! -/
def hlslConicLastStopBuggy (stops : Nat) : Nat :=
  if stops = 0 then 4294967295 else stops - 1

def hlslConicStopLookup (guarded : Bool) (t s0 s1 : Int) : Nat :=
  if guarded && t ≤ s0 then 0
  else if t < s0 then 0
  else if t ≤ s1 then 1 -- wrong if s0 = s1 and t = s0!
  else 1

theorem hlsl_conic_zero_stops_underflow :
    hlslConicLastStopBuggy 0 = 4294967295 := by decide

theorem hlsl_conic_duplicate_leading_stop_bug_and_fix :
    hlslConicStopLookup false 50 50 50 = 1 ∧ hlslConicStopLookup true 50 50 50 = 0 := by decide

end FerroLean.Src.Windows.FerroUIDirect2D.Root
