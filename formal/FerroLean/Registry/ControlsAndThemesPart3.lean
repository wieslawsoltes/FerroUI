import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsControlsAndThemesPart3 : List LawEntry := [
  { theoremName := "FerroLean.DirectControlsThemes.themes_fluent_7shade_lightness_monotone"
    subsystem   := "Themes/Fluent"
    sourceFile  := "src/FerroUI.Themes.Fluent/Accents/system_accent_colors.rs"
    sourceLines := "L148-L171"
    summary     := "Fluent 7-shade accent generator preserves Dark3 <= Dark2 <= Dark1 <= Base <= Light1 <= Light2 <= Light3." },
  { theoremName := "FerroLean.DirectControlsThemes.themes_macos_tab_clamp_min_dominates_and_nonneg"
    subsystem   := "Themes/MacOS"
    sourceFile  := "src/FerroUI.Themes.MacOS/Primitives/tab_view_equal_width_panel.rs"
    sourceLines := "L271-L273"
    summary     := "MacOS tab-width clamp is non-negative and min-dominant even when max < min." },
  { theoremName := "FerroLean.DirectControlsThemes.themes_simple_asset_partition_conserves_count"
    subsystem   := "Themes/Simple"
    sourceFile  := "src/FerroUI.Themes.Simple/build.rs"
    sourceLines := "L80-L105"
    summary     := "SimpleTheme compiled and excluded runtime XAML assets form an exact count-conserving partition." }
]

end FerroLean.Registry
