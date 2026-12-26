/-!
  # FerroLean.Src.FerroUIControlsColorPicker.SpectrumPixels

  The pixels of a spectrum (`src/FerroUI.Controls.ColorPicker/color_spectrum/spectrum_pixels.rs`). A spectrum shows two of hue, saturation and
  value, and has one bitmap for some values of the third. One table says which component is which, and one loop fills all bitmaps.

  * The three components of a spectrum are different, so a pixel writes each once, and the third one only with the value of its bitmap.
  * The component that runs from its highest value to its lowest is one of the two shown, never the third.
  * To invert it twice is to leave it as it was, and it stays in its range. The numbers here are whole; the code has them as parts of a range.
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.SpectrumPixels

inductive Component where
  | hue
  | saturation
  | value
  deriving DecidableEq

inductive Spectrum where
  | hueValue
  | valueHue
  | hueSaturation
  | saturationHue
  | saturationValue
  | valueSaturation

/-- `components_of`: the two that are shown, and the third. -/
def componentsOf : Spectrum → Component × Component × Component
  | .hueValue => (.hue, .value, .saturation)
  | .hueSaturation => (.hue, .saturation, .value)
  | .valueHue => (.value, .hue, .saturation)
  | .valueSaturation => (.value, .saturation, .hue)
  | .saturationHue => (.saturation, .hue, .value)
  | .saturationValue => (.saturation, .value, .hue)

/-- `inverted` in `spectrum_pixels`. -/
def inverted (third : Component) : Component := if third = .value then .saturation else .value

/-- `third_values`, in degrees and in percent. -/
def thirdValues (third : Component) : List Nat := if third = .hue then [0, 60, 120, 180, 240, 300] else [0, 100]

/-- Each component is written once: no two of the three are the same. -/
theorem the_components_differ (s : Spectrum) :
    (componentsOf s).1 ≠ (componentsOf s).2.1 ∧ (componentsOf s).1 ≠ (componentsOf s).2.2 ∧ (componentsOf s).2.1 ≠ (componentsOf s).2.2 := by
  cases s <;> decide

/-- What is inverted is shown: the value of a bitmap never is. -/
theorem the_inverted_one_is_shown (s : Spectrum) :
    (inverted (componentsOf s).2.2 = (componentsOf s).1 ∨ inverted (componentsOf s).2.2 = (componentsOf s).2.1) ∧
      inverted (componentsOf s).2.2 ≠ (componentsOf s).2.2 := by
  cases s <;> decide

/-- The hue is never inverted. -/
theorem the_hue_runs_upwards (third : Component) : inverted third ≠ .hue := by
  cases third <;> decide

/-- Six bitmaps where the third is the hue, from red to purple, and otherwise two. -/
theorem the_bitmaps_of_a_spectrum (s : Spectrum) :
    (thirdValues (componentsOf s).2.2).length = (if (componentsOf s).2.2 = .hue then 6 else 2) ∧
      (thirdValues (componentsOf s).2.2).head? = some 0 := by
  cases s <;> decide

/-- `highest - v + lowest` stays in the range, and is its own inverse. -/
theorem inverted_in_its_range (lowest highest v : Int) (above : lowest ≤ v) (below : v ≤ highest) :
    lowest ≤ highest - v + lowest ∧ highest - v + lowest ≤ highest ∧ highest - (highest - v + lowest) + lowest = v := by
  omega

end FerroLean.Src.FerroUIControlsColorPicker.SpectrumPixels
