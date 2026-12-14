/-!
  # FerroLean.Src.FerroUIThemesMacOS.RootPart01
-/

namespace FerroLean.Src.FerroUIThemesMacOS.RootPart01

-- 25. src/FerroUI.Themes.MacOS (`Primitives/tab_view_equal_width_panel.rs:L271-273`)
def macosClampTabWidth (w minW maxW : Int) : Int :=
  max (max minW 0) (min w maxW)

theorem themes_macos_tab_clamp_min_dominates_and_nonneg (w minW maxW : Int) :
    0 ≤ macosClampTabWidth w minW maxW ∧
    max minW 0 ≤ macosClampTabWidth w minW maxW ∧
    (0 ≤ minW → minW ≤ maxW → macosClampTabWidth w minW maxW ≤ maxW) := by
  unfold macosClampTabWidth
  omega

end FerroLean.Src.FerroUIThemesMacOS.RootPart01
