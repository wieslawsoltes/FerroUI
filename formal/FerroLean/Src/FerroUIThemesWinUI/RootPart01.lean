/-!
  # FerroLean.Src.FerroUIThemesWinUI.RootPart01
-/

namespace FerroLean.Src.FerroUIThemesWinUI.RootPart01

/-- `WinUI` `TabViewEqualWidthPanel::clamp_item_width`: `minW` always wins over smaller `maxW`! -/
def winuiClampTabWidth (w minW maxW : Int) : Int :=
  max (max 0 minW) (min w maxW)

theorem themes_winui_tab_width_min_wins (w minW maxW : Int) (hMin : 0 ≤ minW) :
    minW ≤ winuiClampTabWidth w minW maxW := by
  unfold winuiClampTabWidth
  omega

end FerroLean.Src.FerroUIThemesWinUI.RootPart01
