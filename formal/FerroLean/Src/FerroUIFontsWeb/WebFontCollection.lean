/-!
  # FerroLean.Src.FerroUIFontsWeb.WebFontCollection
-/

namespace FerroLean.Src.FerroUIFontsWeb.WebFontCollection

def patchUrlAllowed (leadingSlash hasDotDot sameOrigin : Bool) : Bool :=
  !leadingSlash && !hasDotDot && sameOrigin

theorem ift_patch_url_rejects_traversal_and_cross_origin (ls dd so : Bool) :
    patchUrlAllowed true dd so = false ∧
    patchUrlAllowed ls true so = false ∧
    patchUrlAllowed ls dd false = false ∧
    (patchUrlAllowed ls dd so = true ↔ ls = false ∧ dd = false ∧ so = true) := by
  cases ls <;> cases dd <;> cases so <;> decide

end FerroLean.Src.FerroUIFontsWeb.WebFontCollection
