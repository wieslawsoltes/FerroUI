/-!
  # FerroLean.Src.FerroUIControls.Shapes
-/

namespace FerroLean.Src.FerroUIControls.Shapes

def normAngle (a p : Int) : Int := a % p

theorem arc_angle_norm_in_period_and_idempotent (a p : Int) (hp : 0 < p) :
    0 ≤ normAngle a p ∧ normAngle a p < p ∧
    normAngle (normAngle a p) p = normAngle a p := by
  unfold normAngle
  have h1 : 0 ≤ a % p := Int.emod_nonneg a (by omega)
  have h2 : a % p < p := Int.emod_lt_of_pos a hp
  refine ⟨h1, h2, Int.emod_eq_of_lt h1 h2⟩

end FerroLean.Src.FerroUIControls.Shapes
