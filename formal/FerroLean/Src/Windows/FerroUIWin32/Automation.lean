/-!
  # FerroLean.Src.Windows.FerroUIWin32.Automation
-/

namespace FerroLean.Src.Windows.FerroUIWin32.Automation

def uiaHrs : List Nat := [0x80040200, 0x80040201, 0x80040202, 0x80040203]

theorem win32_uia_hresult_failure_facility_and_distinct_codes :
    uiaHrs.length = 4 ∧ uiaHrs.Nodup ∧
    (uiaHrs.all fun hr =>
      (hr >= 0x80000000) && (((hr >>> 16) &&& 0x7FF) == 4)) = true := by
  decide

end FerroLean.Src.Windows.FerroUIWin32.Automation
