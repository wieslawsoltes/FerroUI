/-!
  # FerroLean.Src.FerroUIControls.NumericUpDown
-/

namespace FerroLean.Src.FerroUIControls.NumericUpDown

def nudClamp (v lo hi : Int) : Int := min hi (max lo v)
def nudWrap (v lo hi : Int) : Int := if v > hi then lo else if v < lo then hi else v

theorem numeric_up_down_clamp_and_wrap_in_bounds (v lo hi : Int) (h : lo ≤ hi) :
    lo ≤ nudClamp v lo hi ∧ nudClamp v lo hi ≤ hi ∧
    nudClamp (nudClamp v lo hi) lo hi = nudClamp v lo hi ∧
    lo ≤ nudWrap v lo hi ∧ nudWrap v lo hi ≤ hi := by
  unfold nudClamp nudWrap
  refine ⟨by omega, by omega, by omega, ?_, ?_⟩
  · split
    · omega
    · split <;> omega
  · split
    · exact h
    · split <;> omega

end FerroLean.Src.FerroUIControls.NumericUpDown
