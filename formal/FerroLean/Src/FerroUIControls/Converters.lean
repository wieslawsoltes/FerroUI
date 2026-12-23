/-!
  # FerroLean.Src.FerroUIControls.Converters
-/

namespace FerroLean.Src.FerroUIControls.Converters

def filterCorner (keep : Bool) (scale val : Int) : Int := if keep then val * scale else 0

theorem corner_radius_filter_none_annihilates_and_all_id (k1 k2 : Bool) (s1 s2 v : Int) :
    filterCorner false s1 v = 0 ∧
    filterCorner true 1 v = v ∧
    filterCorner k2 s2 (filterCorner k1 s1 v) = filterCorner (k1 && k2) (s1 * s2) v := by
  unfold filterCorner
  cases k1 <;> cases k2 <;> simp [Int.mul_assoc]

end FerroLean.Src.FerroUIControls.Converters
