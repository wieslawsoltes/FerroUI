/-!
  # FerroLean.Src.Dock.FerroDockFerroThemesFluent.Root
-/

namespace FerroLean.Src.Dock.FerroDockFerroThemesFluent.Root

-- 15. src/Dock/FerroDock.Ferro.Themes.Fluent (`dock_fluent_theme_manager.rs:L9-29`)
def fluentPresetNames : List String := ["Default", "VSCodeDark", "Rider", "Compact", "Minimal"]

def fluentPresetUris : List String :=
  fluentPresetNames.map (fun n => "ferres://FerroDock.Ferro.Themes.Fluent/Presets/Ide/" ++ n ++ ".xaml")

theorem dock_themes_fluent_presets_bijection :
    fluentPresetNames.length = 5 ∧
    fluentPresetUris.length = fluentPresetNames.length ∧
    fluentPresetNames.Pairwise (· ≠ ·) := by
  decide

end FerroLean.Src.Dock.FerroDockFerroThemesFluent.Root
