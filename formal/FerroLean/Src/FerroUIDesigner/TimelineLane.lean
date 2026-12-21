/-!
  # FerroLean.Src.FerroUIDesigner.TimelineLane
-/

namespace FerroLean.Src.FerroUIDesigner.TimelineLane

def plotScale (low high : Int) : Int := max (max low.natAbs high) 1

theorem easing_plot_scale_pos_and_span_nonzero (low high bw bh padH padV : Int)
    (hlo : low ≤ 0) (hhi : 1 ≤ high) :
    1 ≤ high - low ∧
    1 ≤ plotScale low high ∧
    0 ≤ max (bw - 2 * padH) 0 ∧
    0 ≤ max (bh - 2 * padV) 0 := by
  unfold plotScale
  omega

end FerroLean.Src.FerroUIDesigner.TimelineLane
