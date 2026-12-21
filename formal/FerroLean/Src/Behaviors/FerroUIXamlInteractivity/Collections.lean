/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Collections
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Collections

def hasPending (hasObj : Bool) (h1 h2 h3 h4 o1 o2 o3 o4 : Bool) : Bool :=
  hasObj && ((h1 && !o1) || (h2 && !o2) || (h3 && !o3) || (h4 && !o4))

theorem behavior_collection_capture_clears_pending_lifecycle (hasObj h1 h2 h3 h4 : Bool) :
    hasPending false h1 h2 h3 h4 false false false false = false ∧
    hasPending hasObj h1 h2 h3 h4 h1 h2 h3 h4 = false := by
  cases hasObj <;> cases h1 <;> cases h2 <;> cases h3 <;> cases h4 <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Collections
