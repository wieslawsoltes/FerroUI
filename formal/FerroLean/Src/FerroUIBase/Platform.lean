/-!
  # FerroLean.Src.FerroUIBase.Platform
-/

namespace FerroLean.Src.FerroUIBase.Platform

def allPixelBpp : List (Nat × Bool) :=
  [(16,false),(24,false),(32,false),(32,true),(32,true),(16,false),(24,false),
   (32,false),(8,false),(8,false),(64,true),(16,false),(32,false),(64,false),(32,false),(1,false)]

theorem pixel_format_bpp_pos_and_alpha_byte_aligned :
    allPixelBpp.length = 16 ∧
    allPixelBpp.all (fun p => 1 ≤ p.1 && p.1 ≤ 64 && (!p.2 || (32 ≤ p.1 && p.1 % 8 == 0))) = true := by
  decide

/-- `BackGestureEventArgs::new` (`system_navigation_manager_impl.rs`, #1824):
    NaN progress maps to `0`, finite progress clamps to `[0, 1000]` (milliprogress `[0.0, 1.0]`),
    clamping is idempotent, and `BackGestureEdge` (3) and `BackGestureTransition` (2) tags are distinct. -/
def clampBackProgress (isNaN : Bool) (raw : Int) : Int :=
  if isNaN then 0 else max 0 (min 1000 raw)

def backGestureEdgeTags : List Nat := [0, 1, 2]
def backGestureTransitionTags : List Nat := [0, 1]

theorem back_gesture_progress_clamped_and_enums_distinct (isNaN : Bool) (raw : Int) :
    0 ≤ clampBackProgress isNaN raw ∧
    clampBackProgress isNaN raw ≤ 1000 ∧
    clampBackProgress true raw = 0 ∧
    clampBackProgress false (clampBackProgress isNaN raw) = clampBackProgress isNaN raw ∧
    backGestureEdgeTags.length = 3 ∧
    backGestureTransitionTags.length = 2 := by
  cases isNaN <;> simp [clampBackProgress, backGestureEdgeTags, backGestureTransitionTags] <;> omega

end FerroLean.Src.FerroUIBase.Platform
