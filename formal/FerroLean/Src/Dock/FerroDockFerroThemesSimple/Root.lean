/-!
  # FerroLean.Src.Dock.FerroDockFerroThemesSimple.Root
-/

namespace FerroLean.Src.Dock.FerroDockFerroThemesSimple.Root

-- 16. src/Dock/FerroDock.Ferro.Themes.Simple (`dock_simple_theme.rs:L138-199`)
def simpleThemeOverrideCount (enabled : Bool) (_prev : Nat) : Nat :=
  if enabled then 1 else 0

theorem dock_themes_simple_override_singleton_idempotent (en : Bool) (prev : Nat) :
    simpleThemeOverrideCount en prev ≤ 1 ∧
    simpleThemeOverrideCount en (simpleThemeOverrideCount en prev) = simpleThemeOverrideCount en prev := by
  cases en <;> simp [simpleThemeOverrideCount]

end FerroLean.Src.Dock.FerroDockFerroThemesSimple.Root
