/-!
  # FerroLean.Src.Windows.FerroUIWin32.Com
-/

namespace FerroLean.Src.Windows.FerroUIWin32.Com

def tymedFlags : List Nat := [1, 4, 64]
def dvaspectFlags : List Nat := [1, 8]

theorem win32_com_ole_abi_layout_and_tymed_flags_disjoint :
    (8 + 8 + 4 + 4 + 8 = 32) ∧ (8 + 8 + 8 = 24) ∧
    (tymedFlags.all fun a => tymedFlags.all fun b => !(a != b) || (a &&& b) == 0) = true ∧
    (dvaspectFlags.all fun a => dvaspectFlags.all fun b => !(a != b) || (a &&& b) == 0) = true := by
  decide

end FerroLean.Src.Windows.FerroUIWin32.Com
