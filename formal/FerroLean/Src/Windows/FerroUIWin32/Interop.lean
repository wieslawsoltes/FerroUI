/-!
  # FerroLean.Src.Windows.FerroUIWin32.Interop
-/

namespace FerroLean.Src.Windows.FerroUIWin32.Interop

def utf16DescBuf (units : List Nat) : List Nat := units ++ [0]

theorem win32_taskbarlist3_vtable_slots_and_utf16_nul (units : List Nat) :
    3 + 5 + 1 + 12 = 21 ∧
    (utf16DescBuf units).length = units.length + 1 ∧
    (utf16DescBuf units).getLast? = some 0 := by
  simp [utf16DescBuf]

end FerroLean.Src.Windows.FerroUIWin32.Interop
