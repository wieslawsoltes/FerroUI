/-!
  # FerroUI.VisualBasic.Host: colors as numbers

  The model of `rgb_of_number` in `drawing/color.rs`, with divisions for the shifts.
-/

namespace FerroLean.Src.VisualBasic.FerroUIVisualBasicHost.Colors

/-- `rgb_of_number`, and `color_number` as well. -/
def turned (number : Nat) : Nat :=
  number % 256 * 65536 + number / 256 % 256 * 256 + number / 65536 % 256

/-- The three parts of a number that is made of three parts. -/
theorem parts_of_a_sum (a b c : Nat) (h_a : a < 256) (h_b : b < 256) (h_c : c < 256) :
    turned (a * 65536 + b * 256 + c) = c * 65536 + b * 256 + a := by
  have h_low : (a * 65536 + b * 256 + c) % 256 = c := by omega
  have h_middle : (a * 65536 + b * 256 + c) / 256 = a * 256 + b := by omega
  have h_high : (a * 65536 + b * 256 + c) / 65536 = a := by omega
  simp only [turned, h_low, h_middle, h_high]
  omega

/-- `color_number`: a color has a number that stands for the same color. -/
theorem basic_color_comes_back (color : Nat) (h : color < 16777216) : turned (turned color) = color := by
  have h_turned : turned color = color % 256 * 65536 + color / 256 % 256 * 256 + color / 65536 % 256 := rfl
  have h_div : color / 256 / 256 = color / 65536 := Nat.div_div_eq_div_mul color 256 256
  rw [h_turned, parts_of_a_sum _ _ _ (by omega) (by omega) (by omega)]
  omega

/-- `rgb_of_number`: what is above the three parts of a color does not count. -/
theorem basic_color_has_three_parts (number : Nat) :
    turned number < 16777216 ∧ turned (number % 16777216) = turned number := by
  simp only [turned]
  omega

end FerroLean.Src.VisualBasic.FerroUIVisualBasicHost.Colors
