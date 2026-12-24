/-!
  # FerroLean.Src.FerroUIControlsLiveCharts.Root
-/

namespace FerroLean.Src.FerroUIControlsLiveCharts.Root

-- 14. src/FerroUI.Controls.LiveCharts (`tooltip_motion.rs:L137-147`)
def tooltipProgressScaled (elapsed dur : Int) : Int :=
  if dur ≤ 0 then 1000
  else max 0 (min 1000 ((elapsed * 1000) / dur))

theorem controls_livecharts_tooltip_progress_unit_and_zero_dur_safe (elapsed dur : Int) :
    0 ≤ tooltipProgressScaled elapsed dur ∧
    tooltipProgressScaled elapsed dur ≤ 1000 ∧
    (dur ≤ 0 → tooltipProgressScaled elapsed dur = 1000) := by
  unfold tooltipProgressScaled
  split <;> omega

end FerroLean.Src.FerroUIControlsLiveCharts.Root
