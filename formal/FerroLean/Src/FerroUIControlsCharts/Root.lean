/-!
  # FerroLean.Src.FerroUIControlsCharts.Root
-/

namespace FerroLean.Src.FerroUIControlsCharts.Root

-- 6. src/FerroUI.Controls.Charts (`linear_axis.rs:L135-164`)
def axisRangeValid (lo hi spacing : Int) : Bool :=
  decide (lo < hi) && decide (0 < spacing) && decide (spacing ≤ hi - lo)

theorem controls_charts_axis_valid_implies_pos_span (lo hi s : Int)
    (h : axisRangeValid lo hi s = true) :
    0 < hi - lo ∧ 0 < s ∧ s ≤ hi - lo := by
  unfold axisRangeValid at h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h
  omega

end FerroLean.Src.FerroUIControlsCharts.Root
