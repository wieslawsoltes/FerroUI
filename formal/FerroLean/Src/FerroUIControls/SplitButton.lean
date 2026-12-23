/-!
  # FerroLean.Src.FerroUIControls.SplitButton
-/

namespace FerroLean.Src.FerroUIControls.SplitButton

theorem toggle_split_button_involution_fixpoint_free (b : Bool) :
    !!b = b ∧ (!b) ≠ b := by
  cases b <;> decide

end FerroLean.Src.FerroUIControls.SplitButton
