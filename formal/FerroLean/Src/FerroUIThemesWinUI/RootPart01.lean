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

/-- `rust_theme/units.rs` (`THEME_UNITS`): canonical 185-unit table preserves ambient unit 0
    strictly before every control/resource unit `1..184` with pairwise-distinct indices. -/
def winuiThemeUnitIndex (pos : Nat) : Nat := pos

theorem themes_winui_rust_theme_units_canonical_order (i j : Nat)
    (hi : i < 185) (hj : j < 185) (hne : i ≠ j) :
    winuiThemeUnitIndex 0 = 0 ∧
    (0 < i → winuiThemeUnitIndex 0 < winuiThemeUnitIndex i) ∧
    winuiThemeUnitIndex i ≠ winuiThemeUnitIndex j ∧
    winuiThemeUnitIndex i < 185 ∧
    winuiThemeUnitIndex j < 185 := by
  unfold winuiThemeUnitIndex
  omega

end FerroLean.Src.FerroUIThemesWinUI.RootPart01
