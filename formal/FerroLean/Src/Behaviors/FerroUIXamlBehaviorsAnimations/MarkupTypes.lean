/-!
  # FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.MarkupTypes
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.MarkupTypes

def animSetterCounts : List Nat := [12, 43, 42, 3, 17, 7, 6, 4, 1]

theorem composition_markup_catalog_nine_types_135_setters :
    animSetterCounts.length = 9 ∧
    animSetterCounts.foldl (· + ·) 0 = 135 ∧
    (animSetterCounts.all fun n => 1 ≤ n) = true := by
  decide

end FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.MarkupTypes
