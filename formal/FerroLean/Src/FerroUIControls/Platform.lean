/-!
  # FerroLean.Src.FerroUIControls.Platform
-/

namespace FerroLean.Src.FerroUIControls.Platform

def clampInt (v lo hi : Int) : Int := min hi (max lo v)

theorem screen_from_rect_intersection_area_nonneg_and_bounded (l r sl sr : Int)
    (hlr : l ≤ r) (hsl : sl ≤ sr) :
    let cl := clampInt l sl sr
    let cr := clampInt r sl sr
    sl ≤ cl ∧ cl ≤ cr ∧ cr ≤ sr ∧ 0 ≤ cr - cl ∧ cr - cl ≤ sr - sl := by
  unfold clampInt
  dsimp
  omega

end FerroLean.Src.FerroUIControls.Platform
