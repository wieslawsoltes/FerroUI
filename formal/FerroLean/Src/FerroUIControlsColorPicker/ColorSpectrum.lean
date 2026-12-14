/-!
  # FerroLean.Src.FerroUIControlsColorPicker.ColorSpectrum
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.ColorSpectrum

inductive HsvAxis | h | s | v deriving DecidableEq

def thirdAxis (x y : HsvAxis) : HsvAxis :=
  match x, y with
  | .h, .s | .s, .h => .v
  | .h, .v | .v, .h => .s
  | _, _ => .h

theorem color_spectrum_third_component_complements_axes (x y : HsvAxis) (hne : x ≠ y) :
    thirdAxis x y ≠ x ∧ thirdAxis x y ≠ y ∧ thirdAxis x y = thirdAxis y x := by
  cases x <;> cases y <;> simp_all [thirdAxis]

end FerroLean.Src.FerroUIControlsColorPicker.ColorSpectrum
