/-!
  # FerroLean.Src.Dock.FerroDockModel.Core
-/

namespace FerroLean.Src.Dock.FerroDockModel.Core

def dockOpBits : List Nat := [1, 2, 4, 8, 16, 32]

theorem dock_operation_mask_six_bits_disjoint_union_63 :
    dockOpBits.foldl (· ||| ·) 0 = 63 ∧
    (dockOpBits.all fun a => dockOpBits.all fun b => !(a != b) || (a &&& b) == 0) = true := by
  decide

end FerroLean.Src.Dock.FerroDockModel.Core
