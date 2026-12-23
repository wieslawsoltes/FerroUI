/-!
  # FerroLean.Src.FerroUIControlsItemsView.Root
-/

namespace FerroLean.Src.FerroUIControlsItemsView.Root

-- 12. src/FerroUI.Controls.ItemsView (`items_view.rs:L163-172`)
def itemsViewFilterTarget (target itemCount : Int) : Option Int :=
  if 0 ≤ target && target < itemCount then some target else none

theorem controls_itemsview_target_in_bounds_and_empty_safe (target itemCount res : Int) :
    (itemsViewFilterTarget target itemCount = some res → 0 ≤ res ∧ res < itemCount) ∧
    (itemCount ≤ 0 → itemsViewFilterTarget target itemCount = none) := by
  unfold itemsViewFilterTarget
  constructor
  · split
    · intro h; injection h with heq; subst heq
      rename_i hc; simp only [Bool.and_eq_true, decide_eq_true_eq] at hc; exact hc
    · intro h; contradiction
  · intro hle
    have hnot : ¬(decide (0 ≤ target) && decide (target < itemCount)) = true := by
      simp only [Bool.and_eq_true, decide_eq_true_eq]; omega
    simp [hnot]

end FerroLean.Src.FerroUIControlsItemsView.Root
