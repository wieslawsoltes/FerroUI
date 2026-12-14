/-!
  # FerroLean.Src.FerroUIView.Behavior
-/

namespace FerroLean.Src.FerroUIView.Behavior

def resolveScopeTarget (name : Option String) (nsHit : Option Nat) (descMatches : List Nat) : Option (Option Nat) :=
  match name with
  | none => some none
  | some _ =>
    match nsHit with
    | some id => some (some id)
    | none =>
      match descMatches with
      | [id] => some (some id)
      | _ => none

theorem scope_target_name_priority_and_unique_fallback (nm : String) (nsHit : Option Nat) (id a b : Nat) (ds : List Nat) :
    resolveScopeTarget none nsHit ds = some none ∧
    resolveScopeTarget (some nm) (some id) ds = some (some id) ∧
    resolveScopeTarget (some nm) none [] = none ∧
    resolveScopeTarget (some nm) none [a, b] = none ∧
    resolveScopeTarget (some nm) none [id] = some (some id) := by
  simp [resolveScopeTarget]

end FerroLean.Src.FerroUIView.Behavior
