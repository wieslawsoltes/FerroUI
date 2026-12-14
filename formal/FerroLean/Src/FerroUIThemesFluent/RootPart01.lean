/-!
  # FerroLean.Src.FerroUIThemesFluent.RootPart01
-/

namespace FerroLean.Src.FerroUIThemesFluent.RootPart01

-- 24. src/FerroUI.Themes.Fluent (`Accents/system_accent_colors.rs:L148-171`)
def clampUnit510 (v : Int) : Int := max 0 (min 510 v)

theorem themes_fluent_7shade_lightness_monotone (L : Int) (hL : 0 ≤ L ∧ L ≤ 510) :
    clampUnit510 (L - 149) ≤ clampUnit510 (L - 98) ∧
    clampUnit510 (L - 98) ≤ clampUnit510 (L - 57) ∧
    clampUnit510 (L - 57) ≤ L ∧
    L ≤ clampUnit510 (L + 78) ∧
    clampUnit510 (L + 78) ≤ clampUnit510 (L + 140) ∧
    clampUnit510 (L + 140) ≤ clampUnit510 (L + 206) := by
  unfold clampUnit510
  omega

end FerroLean.Src.FerroUIThemesFluent.RootPart01
