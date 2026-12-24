/-!
  # FerroLean.Src.FerroUIDesignerTools.Breakpoints
-/

namespace FerroLean.Src.FerroUIDesignerTools.Breakpoints

def setPseudo (isPseudo : Bool) (token : List Char) : List Char :=
  if isPseudo then ':' :: token else token

theorem breakpoint_class_colon_prefix_involution (token : List Char) (hclean : token.head? ≠ some ':') :
    (setPseudo true token).head? = some ':' ∧
    (setPseudo false token).head? ≠ some ':' := by
  exact ⟨rfl, hclean⟩

end FerroLean.Src.FerroUIDesignerTools.Breakpoints
