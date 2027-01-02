/-!
  # FerroUI.VisualBasic.Syntax: dates and times

  The model of `date_from_parts` and `parse_time` in `date.rs`.
-/

namespace FerroLean.Src.VisualBasic.FerroUIVisualBasicSyntax.Dates

/-- The day of the year, counted from 1 March, before a month that is counted from March as 0. -/
def ofYear (month : Nat) : Nat := (153 * month + 2) / 5

/-- `date_from_parts`: the months from March to January have the lengths that the calendar gives them, and
    February ends the year, so that its length does not count. -/
theorem basic_months_have_their_lengths :
    (List.range 11).map (fun month => ofYear (month + 1) - ofYear month) =
      [31, 30, 31, 30, 31, 31, 30, 31, 30, 31, 31] := by
  decide

/-- `parse_time`: the hour of the day for an hour with `AM` or `PM`. -/
def hourOf (hour : Nat) (isAfternoon : Bool) : Nat := hour % 12 + if isAfternoon then 12 else 0

/-- `parse_time`: each hour from 1 to 12 with `AM` or `PM` is another hour of the day. -/
theorem basic_hours_with_am_and_pm_differ (a b : Nat) (p q : Bool) (ha : 1 ≤ a ∧ a ≤ 12) (hb : 1 ≤ b ∧ b ≤ 12)
    (h : hourOf a p = hourOf b q) : a = b ∧ p = q := by
  cases p <;> cases q <;> simp only [hourOf, Bool.false_eq_true, ↓reduceIte] at h <;>
    refine ⟨by omega, ?_⟩ <;> first | rfl | (exfalso; omega)

/-- `parse_time`: an hour with `AM` or `PM` is always one of the day, `12 AM` is its first one. -/
theorem basic_hours_with_am_and_pm_are_in_the_day (hour : Nat) (isAfternoon : Bool) :
    hourOf hour isAfternoon < 24 ∧ hourOf 12 false = 0 ∧ hourOf 12 true = 12 := by
  cases isAfternoon <;> simp [hourOf] <;> omega

end FerroLean.Src.VisualBasic.FerroUIVisualBasicSyntax.Dates
