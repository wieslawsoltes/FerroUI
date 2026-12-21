/-!
  # FerroLean.Components.FerroBoard.FerroBoardControls.Views
-/

namespace FerroLean.Components.FerroBoard.FerroBoardControls.Views

def alignField (w : Nat) (left : Bool) (txt : List Nat) : List Nat :=
  let pad := List.replicate (w - txt.length) 32
  if left then txt ++ pad else pad ++ txt

theorem view_helper_align_field_exact_max_length (w : Nat) (left : Bool) (txt : List Nat) :
    (alignField w left txt).length = max w txt.length ∧
    (alignField w true txt).length = (alignField w false txt).length := by
  unfold alignField
  cases left <;> simp <;> omega

end FerroLean.Components.FerroBoard.FerroBoardControls.Views
