/-!
  # FerroLean.Src.Dock.FerroDockFerro.Selectors
-/

namespace FerroLean.Src.Dock.FerroDockFerro.Selectors

def pickTitle (selTitle : Option (Bool × String)) (dockTitle : String) : String :=
  match selTitle with
  | some (isBlank, s) => if isBlank then dockTitle else s
  | none => dockTitle

theorem dock_selector_item_title_fallback_preserves_flags (dockTitle : String) :
    pickTitle none dockTitle = dockTitle ∧
    pickTitle (some (true, "")) dockTitle = dockTitle ∧
    pickTitle (some (false, "Editor")) dockTitle = "Editor" := by
  exact ⟨rfl, rfl, rfl⟩

end FerroLean.Src.Dock.FerroDockFerro.Selectors
