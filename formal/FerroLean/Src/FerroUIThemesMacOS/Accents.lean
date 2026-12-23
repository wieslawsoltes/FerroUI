/-!
  # FerroLean.Src.FerroUIThemesMacOS.Accents
-/

namespace FerroLean.Src.FerroUIThemesMacOS.Accents

def macOffsets : List Int := [-149, -98, -57, 0, 78, 140, 206]

theorem macos_system_accent_seven_shade_ladder_strict_order (base : Int) :
    macOffsets.length = 7 ∧ macOffsets.Pairwise (· < ·) ∧
    base - 149 < base - 98 ∧ base - 98 < base - 57 ∧
    base - 57 < base ∧ base < base + 78 ∧
    base + 78 < base + 140 ∧ base + 140 < base + 206 := by
  refine ⟨by decide, by decide, by omega, by omega, by omega, by omega, by omega, by omega⟩

end FerroLean.Src.FerroUIThemesMacOS.Accents
