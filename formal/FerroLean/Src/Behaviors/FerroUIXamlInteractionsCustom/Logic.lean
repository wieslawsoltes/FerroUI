/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Logic
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Logic

def switchDispatch (val : Nat) : List (Nat × Nat) → Option Nat
  | [] => none
  | (k, act) :: rest => if k = val then some act else switchDispatch val rest

theorem switch_case_first_match_wins_and_default_exclusive
    (cases_ : List (Nat × Nat)) (val act act2 : Nat) :
    switchDispatch val [] = none ∧
    switchDispatch val ((val, act) :: cases_) = some act ∧
    (switchDispatch val cases_ = some act →
      switchDispatch val (cases_ ++ [(val, act2)]) = some act) := by
  refine ⟨rfl, by simp [switchDispatch], ?_⟩
  induction cases_ with
  | nil => intro h; cases h
  | cons p tl ih =>
    rcases p with ⟨k, a⟩
    intro hs
    simp only [List.cons_append, switchDispatch] at hs ⊢
    by_cases h : k = val
    · simp only [h, ↓reduceIte] at hs ⊢; exact hs
    · simp only [h, ↓reduceIte] at hs ⊢; exact ih hs

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Logic
