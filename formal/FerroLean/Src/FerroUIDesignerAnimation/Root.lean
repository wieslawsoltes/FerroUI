/-!
  # FerroLean.Src.FerroUIDesignerAnimation.Root
-/

namespace FerroLean.Src.FerroUIDesignerAnimation.Root

/-- `Designer.Animation` `ExponentialEaseInOut` normalized endpoints (fixes BUG 2!):
    evaluating endpoint guard `t ≤ 0 → 0`, `t ≥ 1 → 1` for ALL named easings enforces exact `(0, 1)` endpoints. -/
def normalizedEaseClamp (t inner : Int) : Int :=
  if t ≤ 0 then 0 else if t ≥ 10000 then 10000 else inner

theorem designer_animation_endpoints_exact (inner : Int) :
    normalizedEaseClamp 0 inner = 0 ∧ normalizedEaseClamp 10000 inner = 10000 := by
  unfold normalizedEaseClamp
  simp

end FerroLean.Src.FerroUIDesignerAnimation.Root
