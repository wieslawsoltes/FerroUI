/-!
  # FerroLean.Src.FerroUI.Controls.SplitButton
-/

namespace FerroLean.Controls.SplitButton

theorem toggle_split_button_involution_fixpoint_free (b : Bool) :
    !!b = b ∧ (!b) ≠ b := by
  cases b <;> decide

end FerroLean.Controls.SplitButton
