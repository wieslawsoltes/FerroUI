/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractivity.RootPart02
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.RootPart02

def execActions (f : Nat → Option Nat) : Option (List Nat) → List Nat
  | none => []
  | some xs => xs.filterMap f

theorem filter_map_app (f : Nat → Option Nat) (xs ys : List Nat) :
    (xs ++ ys).filterMap f = xs.filterMap f ++ ys.filterMap f := by
  induction xs with
  | nil => rfl
  | cons x tl ih =>
    simp only [List.cons_append, List.filterMap_cons]
    cases f x <;> simp [ih]

theorem interaction_execute_actions_len_le_and_distributes
    (f : Nat → Option Nat) (xs ys : List Nat) :
    execActions f none = [] ∧
    (execActions f (some xs)).length ≤ xs.length ∧
    execActions f (some (xs ++ ys)) = execActions f (some xs) ++ execActions f (some ys) := by
  unfold execActions
  dsimp only
  refine ⟨rfl, ?_, filter_map_app f xs ys⟩
  induction xs with
  | nil => simp
  | cons x tl ih =>
    simp only [List.filterMap_cons, List.length_cons]
    cases hfx : f x with
    | none => simp only [hfx]; omega
    | some v => simp only [hfx, List.length_cons]; omega

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.RootPart02
