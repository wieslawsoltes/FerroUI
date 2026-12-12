/-!
  # FerroLean.Src.FerroUI.Facade
-/

namespace FerroLean.DirectControlsThemes

-- 1. src/FerroUI (`lib.rs:L139-143`)
def coreFacadeExports : List String := ["base", "controls", "markup"]

theorem ferroui_facade_always_exports_core_triad (optExtras : List String) :
    ∀ m ∈ coreFacadeExports, m ∈ coreFacadeExports ++ optExtras := by
  intro m hm
  exact List.mem_append_left optExtras hm

end FerroLean.DirectControlsThemes
