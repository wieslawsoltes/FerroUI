/-!
  # FerroLean.Src.FerroUIControls.Calendar
-/

namespace FerroLean.Src.FerroUIControls.Calendar

/-- Hebrew 19-year Metonic cycle (`CalendarSystem`): `monthsBefore(y + 19) = monthsBefore(y) + 235`! -/
def hebrewMonthsBefore (year : Int) : Int := (235 * year - 234) / 19

theorem controls_calendar_hebrew_metonic_period (year : Int) :
    hebrewMonthsBefore (year + 19) = hebrewMonthsBefore year + 235 := by
  unfold hebrewMonthsBefore
  have hEq : 235 * (year + 19) - 234 = (235 * year - 234) + 19 * 235 := by omega
  rw [hEq, Int.add_mul_ediv_left _ _ (by decide : (19 : Int) ≠ 0)]

end FerroLean.Src.FerroUIControls.Calendar
