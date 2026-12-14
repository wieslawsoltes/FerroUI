/-!
  # FerroLean.Src.Dock.FerroDockFerroThemesBrowser.Root
-/

namespace FerroLean.Src.Dock.FerroDockFerroThemesBrowser.Root

-- 14. src/Dock/FerroDock.Ferro.Themes.Browser (`browser_tab_theme.rs:L121-137`)
def browserThemeLookup (isCompact : Bool) (compactHit baseHit : Option Nat) : Option Nat :=
  if isCompact then compactHit.orElse (fun _ => baseHit) else baseHit

theorem dock_themes_browser_compact_precedence (c b : Nat) :
    browserThemeLookup true (some c) (some b) = some c ∧
    browserThemeLookup true none (some b) = some b ∧
    browserThemeLookup false (some c) (some b) = some b := by
  exact ⟨rfl, rfl, rfl⟩

end FerroLean.Src.Dock.FerroDockFerroThemesBrowser.Root
