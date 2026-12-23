/-!
  # FerroLean.Src.Windows.FerroUIWin32.DirectX
-/

namespace FerroLean.Src.Windows.FerroUIWin32.DirectX

def d3dLevels : List Nat := [0x1000, 0x9100, 0x9200, 0x9300, 0xA000, 0xA100, 0xB000, 0xB100, 0xC000, 0xC100, 0xC200]
def d3dBindFlags : List Nat := [1, 2, 4, 8, 16, 32, 64, 128, 256, 512]

theorem d3d_feature_levels_strict_order_and_bind_flags_disjoint :
    (d3dLevels.all fun x => (x &&& 0xFF) == 0) = true ∧
    d3dLevels.Pairwise (· < ·) ∧
    (d3dBindFlags.all fun a => d3dBindFlags.all fun b => !(a != b) || (a &&& b) == 0) = true := by
  decide

end FerroLean.Src.Windows.FerroUIWin32.DirectX
