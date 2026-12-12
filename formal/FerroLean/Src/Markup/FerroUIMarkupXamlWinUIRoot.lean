/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlWinUIRoot
-/

namespace FerroLean.MarkupXamlWinUI.Root

def usesErrorScope (migrationOk : Bool) (hasRoot : Bool) : Bool :=
  migrationOk && !hasRoot

theorem load_winui_error_scope_iff_fresh_root (hasRoot : Bool) :
    usesErrorScope false hasRoot = false ∧
    usesErrorScope true false = true ∧
    usesErrorScope true true = false := by
  cases hasRoot <;> decide

end FerroLean.MarkupXamlWinUI.Root
