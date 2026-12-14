import FerroLean.Core.Models.Types

/-!
  # FerroLean.Components.FerroRibbon.FerroRibbonCore.Layout
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbonCore.Layout
open FerroLean.Core.Models.Types

-- ============================================================================
-- 4. `FerroRibbon.Core`: Adaptive Layout Monotone Width Reduction
-- ============================================================================
inductive RibbonGroupState
  | large
  | medium
  | small
  | collapsed
  deriving Repr, DecidableEq

/-- Single adaptive layout reduction step (`ribbon_adaptive_layout.rs:122-139`). -/
def applyRibbonReduction (canCollapse : Bool) (curState target : RibbonGroupState)
    (total curW nextW : Nat) : RibbonGroupState × Nat :=
  if target == .collapsed && !canCollapse then
    (curState, total)
  else if nextW > curW then
    (curState, total)
  else
    (target, total - (curW - nextW))

theorem ribbon_reduction_monotone_width (canCollapse : Bool)
    (curState target : RibbonGroupState) (total curW nextW : Nat) :
    (applyRibbonReduction canCollapse curState target total curW nextW).2 ≤ total := by
  unfold applyRibbonReduction
  split
  · exact Nat.le_refl _
  · split
    · exact Nat.le_refl _
    · omega

theorem ribbon_reduction_respects_no_collapse (curState target : RibbonGroupState)
    (total curW nextW : Nat) (hcur : curState ≠ .collapsed) :
    (applyRibbonReduction false curState target total curW nextW).1 ≠ .collapsed := by
  unfold applyRibbonReduction
  cases target <;> simp [hcur]
  all_goals (split <;> simp [hcur])

end FerroLean.Components.FerroRibbon.FerroRibbonCore.Layout
