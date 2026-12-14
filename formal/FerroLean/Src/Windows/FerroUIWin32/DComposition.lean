/-!
  # FerroLean.Src.Windows.FerroUIWin32.DComposition
-/

namespace FerroLean.Src.Windows.FerroUIWin32.DComposition

def dcompFieldSizes : List Nat := [8, 4 + 4, 8, 8, 8]
def dcompOffsets : List Nat := [0, 8, 16, 24, 32]

theorem dcomp_frame_statistics_abi_offsets_zero_padding :
    dcompFieldSizes.foldl (· + ·) 0 = 40 ∧
    (dcompOffsets.all fun o => o % 8 == 0) = true ∧
    dcompOffsets.length = dcompFieldSizes.length := by
  decide

end FerroLean.Src.Windows.FerroUIWin32.DComposition
