/-!
  # FerroLean.Src.FerroUIControls.Animation
-/

namespace FerroLean.Src.FerroUIControls.Animation

def easeOut (scale : Int) (f : Int → Int) (t : Int) : Int := scale - f (scale - t)

theorem easing_curve_out_duality_and_endpoints (scale t : Int) (f : Int → Int)
    (h0 : f 0 = 0) (h1 : f scale = scale) :
    easeOut scale f t + f (scale - t) = scale ∧
    easeOut scale f 0 = 0 ∧ easeOut scale f scale = scale := by
  unfold easeOut
  refine ⟨by omega, ?_, ?_⟩
  · simp [h1]
  · simp [h0]

end FerroLean.Src.FerroUIControls.Animation
