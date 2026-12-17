/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Collections
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Collections

def removeFirst (x : Nat) : List Nat → List Nat
  | [] => []
  | y :: ys => if y = x then ys else y :: removeFirst x ys

def removeRange (target : List Nat) : List Nat → List Nat
  | [] => target
  | x :: xs => removeRange (removeFirst x target) xs

theorem remove_first_len (x : Nat) (ys : List Nat) :
    ys.length - 1 ≤ (removeFirst x ys).length ∧ (removeFirst x ys).length ≤ ys.length := by
  induction ys with
  | nil => simp [removeFirst]
  | cons y tl ih =>
    unfold removeFirst
    by_cases h : y = x
    · simp [h]
    · simp only [h, ↓reduceIte, List.length_cons]; omega

theorem remove_range_length_bounds_and_self_clear (target items : List Nat) :
    target.length - items.length ≤ (removeRange target items).length ∧
    (removeRange target items).length ≤ target.length := by
  induction items generalizing target with
  | nil => simp [removeRange]
  | cons x xs ih =>
    simp only [removeRange, List.length_cons]
    have h1 := remove_first_len x target
    have h2 := ih (removeFirst x target)
    omega

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Collections
