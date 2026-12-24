/-!
  # FerroLean.Src.FerroUIControls.VisualState
-/

namespace FerroLean.Src.FerroUIControls.VisualState

def transScore (matchFrom matchTo : Bool) : Nat :=
  (if matchFrom then 1 else 0) + (if matchTo then 2 else 0)

theorem visual_transition_winui_score_priority_order :
    transScore false false < transScore true false ∧
    transScore true false < transScore false true ∧
    transScore false true < transScore true true ∧
    transScore true true = 3 := by
  decide

end FerroLean.Src.FerroUIControls.VisualState
