/-!
  # FerroUI.Spreadsheet.Xlsx: the short hash of passwords

  The model of `turn` in `legacy_hash` in `passwords.rs`: a rotation of 15 bits.
-/

namespace FerroLean.Src.Spreadsheet.FerroUISpreadsheetXlsx.Passwords

/-- The step, with the highest bit of the hash and the fourteen bits below it. -/
def turn (high low : Nat) : Nat := high + 2 * low

/-- `passwords.rs`: the highest bit becomes the lowest one and the others move up, as the shifts and
    masks of `turn` say. -/
theorem sheet_password_step_is_a_rotation (high low : Nat) (h_high : high < 2) (h_low : low < 16384) :
    (16384 * high + low) / 16384 % 2 + (16384 * high + low) * 2 % 32768 = turn high low := by
  simp only [turn]
  omega

/-- `passwords.rs`: the step stays in 15 bits and loses none of them: another hash becomes another
    one. -/
theorem sheet_password_step_loses_nothing (high low other rest : Nat) (h_high : high < 2)
    (h_low : low < 16384) (h_other : other < 2) :
    turn high low < 32768 ∧ (turn high low = turn other rest → high = other ∧ low = rest) := by
  simp only [turn]
  omega

end FerroLean.Src.Spreadsheet.FerroUISpreadsheetXlsx.Passwords
