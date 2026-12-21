/-!
  # FerroLean.Src.FerroUIThemesMacOS.RootPart02
-/

namespace FerroLean.Src.FerroUIThemesMacOS.RootPart02

def macHeights : List Nat := [18, 22, 26, 34, 42]
def macFonts : List Nat := [9, 11, 13, 15, 17]
def macRadii : List Nat := [4, 5, 6, 17, 21]

theorem macos_control_size_monotone_and_capsule_geometry :
    macHeights.Pairwise (· < ·) ∧
    macFonts.Pairwise (· < ·) ∧
    macRadii.Pairwise (· < ·) ∧
    ((macRadii.zip macHeights).all fun p => 2 * p.1 ≤ p.2) = true := by
  decide

end FerroLean.Src.FerroUIThemesMacOS.RootPart02
