/-!
  # FerroLean.Src.FerroUIControlsColorPicker.ColorSlider
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.ColorSlider

inductive CComp | c1 | c2 | c3 | alpha deriving DecidableEq

def percBg (comp : CComp) (alphaVis perc : Bool) (c : Nat × Nat × Nat × Nat) :
    Nat × Nat × Nat × Nat :=
  let a := if !alphaVis && comp != .alpha then 255 else c.1
  if !perc then (a, c.2.1, c.2.2.1, c.2.2.2)
  else match comp with
  | .c1 => (a, c.2.1, 0, 0)
  | .c2 => (a, 0, c.2.2.1, 0)
  | .c3 => (a, 0, 0, c.2.2.2)
  | .alpha => (a, c.2.1, c.2.2.1, c.2.2.2)

theorem color_slider_perceptive_background_idempotent
    (comp : CComp) (av p : Bool) (c : Nat × Nat × Nat × Nat) :
    percBg comp av p (percBg comp av p c) = percBg comp av p c := by
  cases comp <;> cases av <;> cases p <;> simp [percBg]

end FerroLean.Src.FerroUIControlsColorPicker.ColorSlider
