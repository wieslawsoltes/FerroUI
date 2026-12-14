/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.FerroUIMarkupXamlWinUIRoot
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.FerroUIMarkupXamlWinUIRoot

def usesErrorScope (migrationOk : Bool) (hasRoot : Bool) : Bool :=
  migrationOk && !hasRoot

theorem load_winui_error_scope_iff_fresh_root (hasRoot : Bool) :
    usesErrorScope false hasRoot = false ∧
    usesErrorScope true false = true ∧
    usesErrorScope true true = false := by
  cases hasRoot <;> decide

end FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.FerroUIMarkupXamlWinUIRoot
