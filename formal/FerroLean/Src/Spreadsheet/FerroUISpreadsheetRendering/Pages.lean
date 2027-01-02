/-!
  # FerroUI.Spreadsheet.Rendering: the scale of pages

  The model of `fitted_percent` in `pages/split.rs`.
-/

namespace FerroLean.Src.Spreadsheet.FerroUISpreadsheetRendering.Pages

/-- The loop of `fitted_percent`. -/
def search (fits : Nat → Bool) (low high : Nat) : Nat :=
  if low < high then
    if fits ((low + high + 1) / 2) then search fits ((low + high + 1) / 2) high
    else search fits low ((low + high + 1) / 2 - 1)
  else low
termination_by high - low
decreasing_by all_goals omega

/-- `pages/split.rs`: the percent is between the limits; the pages fit at it when they fit at the
    smallest one, and not at one percent more unless that is beyond the limit. -/
theorem sheet_fitted_percent_is_found (fits : Nat → Bool) (low high : Nat) (h : low ≤ high) :
    low ≤ search fits low high ∧ search fits low high ≤ high ∧
    (fits low = true → fits (search fits low high) = true) ∧
    (search fits low high < high → fits (search fits low high + 1) = false) := by
  fun_induction search fits low high with
  | case1 low high h_lt h_fits ih =>
    have := ih (by omega)
    exact ⟨by omega, this.2.1, fun _ => this.2.2.1 h_fits, this.2.2.2⟩
  | case2 low high h_lt h_fits ih =>
    have h_rest := ih (by omega)
    refine ⟨h_rest.1, by omega, h_rest.2.2.1, ?_⟩
    intro h_less
    by_cases h_in : search fits low ((low + high + 1) / 2 - 1) < (low + high + 1) / 2 - 1
    · exact h_rest.2.2.2 h_in
    · have h_eq : search fits low ((low + high + 1) / 2 - 1) + 1 = (low + high + 1) / 2 := by omega
      rw [h_eq]
      simpa using h_fits
  | case3 low high h_ge => exact ⟨by omega, by omega, id, by omega⟩

end FerroLean.Src.Spreadsheet.FerroUISpreadsheetRendering.Pages
