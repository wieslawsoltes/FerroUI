/-!
  # FerroUI.OpenXml.Charts: the bounds of an axis

  The model of `multiple` in `draw/scale.rs` with whole numbers, for which a division has no errors.
-/

namespace FerroLean.Src.OpenXml.FerroUIOpenXmlCharts.Scale

/-- `multiple`: the multiple of a step below a number, or the one above it. -/
def multiple (number step : Int) (up : Bool) : Int :=
  if up then -(-number / step) * step else number / step * step

/-- `draw/scale.rs`: an automatic axis has all values between its ends, which are multiples of its
    step and less than one step away. -/
theorem chart_axis_has_all_values (number step : Int) (h : 0 < step) :
    multiple number step false ≤ number ∧ number ≤ multiple number step true ∧
    number - multiple number step false < step ∧ multiple number step true - number < step ∧
    step ∣ multiple number step false ∧ step ∣ multiple number step true := by
  have h_down := Int.emod_add_mul_ediv number step
  have h_up := Int.emod_add_mul_ediv (-number) step
  have h_down_pos := Int.emod_nonneg number (by omega : step ≠ 0)
  have h_up_pos := Int.emod_nonneg (-number) (by omega : step ≠ 0)
  have h_down_lt := Int.emod_lt_of_pos number h
  have h_up_lt := Int.emod_lt_of_pos (-number) h
  have e_down : number / step * step = step * (number / step) := Int.mul_comm _ _
  have e_up : -(-number / step) * step = -(step * (-number / step)) := by
    rw [Int.neg_mul, Int.mul_comm]
  simp only [multiple, Bool.false_eq_true, ↓reduceIte, e_down, e_up]
  refine ⟨by omega, by omega, by omega, by omega, Int.dvd_mul_right _ _, ?_⟩
  exact Int.dvd_neg.mpr (Int.dvd_mul_right _ _)

/-- `draw/scale.rs`: a value that is a multiple of the step is an end of the axis itself. -/
theorem chart_axis_ends_at_a_multiple (count step : Int) (h : step ≠ 0) :
    multiple (count * step) step false = count * step ∧ multiple (count * step) step true = count * step := by
  have h_neg : -(count * step) = -count * step := (Int.neg_mul _ _).symm
  simp [multiple, h_neg, Int.mul_ediv_cancel _ h]

end FerroLean.Src.OpenXml.FerroUIOpenXmlCharts.Scale
