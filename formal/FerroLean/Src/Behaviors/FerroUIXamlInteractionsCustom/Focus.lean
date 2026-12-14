/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Focus
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Focus

inductive NavMode | continue_ | cycle | contained | once deriving DecidableEq

def scopeFind (m : NavMode) (adj boundary : Option Nat) (cur : Nat) : Option (Option Nat) :=
  match m with
  | .contained => some (adj.orElse (fun _ => some cur))
  | .cycle => some (adj.orElse (fun _ => boundary))
  | _ => none

theorem focus_navigation_contained_traps_and_cycle_wraps (adj bd : Option Nat) (cur : Nat) :
    scopeFind .continue_ adj bd cur = none ∧
    scopeFind .once adj bd cur = none ∧
    scopeFind .contained none bd cur = some (some cur) ∧
    scopeFind .cycle none (some cur) cur = some (some cur) := by
  simp [scopeFind, Option.orElse]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Focus
