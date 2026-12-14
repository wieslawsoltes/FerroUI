/-!
  # FerroLean.Src.FerroUIControlsColorPicker.ColorView
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.ColorView

def coerceColor (alphaEn : Bool) (c : Nat × Nat × Nat × Nat) : Nat × Nat × Nat × Nat :=
  if alphaEn then c else (255, c.2.1, c.2.2.1, c.2.2.2)

theorem color_view_coerce_alpha_idempotent_preserves_rgb
    (en : Bool) (c : Nat × Nat × Nat × Nat) :
    coerceColor en (coerceColor en c) = coerceColor en c ∧
    (coerceColor en c).2 = c.2 ∧
    (coerceColor false c).1 = 255 := by
  cases en <;> simp [coerceColor]

end FerroLean.Src.FerroUIControlsColorPicker.ColorView
