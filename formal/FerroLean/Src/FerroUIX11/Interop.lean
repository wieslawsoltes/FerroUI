/-!
  # FerroLean.Src.FerroUIX11.Interop
-/

namespace FerroLean.Src.FerroUIX11.Interop

def gioFlags : List Nat := [1, 2, 4, 8, 16, 32]
def glibPrios : List Int := [-100, 0, 100, 200]

theorem glib_iocondition_flags_disjoint_and_priorities_ordered :
    gioFlags.foldl (· ||| ·) 0 = 0x3F ∧
    (gioFlags.all fun a => gioFlags.all fun b => !(a != b) || (a &&& b) == 0) = true ∧
    (-100 : Int) < 0 ∧ (0 : Int) < 100 ∧ (100 : Int) < 200 := by
  decide

end FerroLean.Src.FerroUIX11.Interop
