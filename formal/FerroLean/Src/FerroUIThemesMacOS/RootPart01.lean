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

/-- Model of `MacOSMenuBackdropBrush` / `MacOSToolbarBackdropBrush` opacity selection
    (`src/FerroUI.Themes.MacOS/settings_resources.rs`). -/
def macosBackdropUsesSolidFallback (reduceTransparency increaseContrast windowActive : Bool) : Bool :=
  reduceTransparency || increaseContrast || !windowActive

/-- `src/FerroUI.Themes.MacOS/settings_resources.rs`: composed menu and toolbar backdrop
    brushes fall back to an opaque solid brush whenever transparency is reduced, contrast is
    increased, or the window is inactive, and stay translucent iff all three permit glass. -/
theorem macos_backdrop_brush_opacity_follows_accessibility_and_activation
    (reduceTransparency increaseContrast windowActive : Bool) :
    (macosBackdropUsesSolidFallback reduceTransparency increaseContrast windowActive = false ↔
      reduceTransparency = false ∧ increaseContrast = false ∧ windowActive = true) := by
  cases reduceTransparency <;> cases increaseContrast <;> cases windowActive <;> decide

end FerroLean.Src.FerroUIThemesMacOS.RootPart01
