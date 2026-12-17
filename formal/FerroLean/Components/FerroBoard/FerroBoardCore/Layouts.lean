/-!
  # FerroLean.Components.FerroBoard.FerroBoardCore.Layouts
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.Layouts

structure KRect where
  x : Int
  y : Int
  w : Int
  h : Int

def KRect.deflate (r : KRect) (l t ri b : Int) : KRect :=
  ⟨r.x + l, r.y + t, max 0 (r.w - l - ri), max 0 (r.h - t - b)⟩

def KRect.contains (r : KRect) (px py : Int) : Prop :=
  r.x ≤ px ∧ px < r.x + r.w ∧ r.y ≤ py ∧ py < r.y + r.h

theorem key_rect_deflate_nonneg_and_subset_containment
    (r : KRect) (l t ri b px py : Int) (hl : 0 ≤ l) (ht : 0 ≤ t) (hr : 0 ≤ ri) (hb : 0 ≤ b) :
    0 ≤ (r.deflate l t ri b).w ∧ 0 ≤ (r.deflate l t ri b).h ∧
    ((r.deflate l t ri b).contains px py → r.contains px py) ∧
    (r.w ≤ 0 ∨ r.h ≤ 0 → ¬ r.contains px py) := by
  unfold KRect.deflate KRect.contains
  dsimp only
  omega

end FerroLean.Components.FerroBoard.FerroBoardCore.Layouts
