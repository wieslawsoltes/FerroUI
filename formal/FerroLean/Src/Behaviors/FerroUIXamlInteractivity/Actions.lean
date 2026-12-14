/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Actions
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Actions

def pickNode (behHost direct : Option Nat) : Option Nat :=
  behHost.orElse (fun _ => direct)

def resolveChain : List (Option Nat × Option Nat) → Option Nat
  | [] => none
  | (b, d) :: tl => (pickNode b d).orElse (fun _ => resolveChain tl)

theorem invoke_command_ancestor_search_distributes_and_prioritizes
    (xs ys : List (Option Nat × Option Nat)) (b d : Nat) :
    resolveChain [] = none ∧
    pickNode (some b) (some d) = some b ∧
    resolveChain (xs ++ ys) = (resolveChain xs).orElse (fun _ => resolveChain ys) := by
  refine ⟨rfl, rfl, ?_⟩
  induction xs with
  | nil => simp [resolveChain, Option.orElse]
  | cons p tl ih =>
    rcases p with ⟨bh, dr⟩
    simp only [List.cons_append, resolveChain]
    cases pickNode bh dr with
    | none => simpa [Option.orElse] using ih
    | some v => rfl

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Actions
