/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsResponsive.MarkupTypes
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsResponsive.MarkupTypes

def respTypes : List String := ["AdaptiveClassSetters", "AspectRatioClassSetters"]

theorem responsive_setter_lists_bijective_and_add_count (xs : List Nat) (x : Nat) :
    respTypes.length = 2 ∧ respTypes.Nodup ∧
    (xs ++ [x]).length = xs.length + 1 := by
  exact ⟨by decide, by decide, by simp⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsResponsive.MarkupTypes
