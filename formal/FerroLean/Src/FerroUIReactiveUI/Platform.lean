/-!
  # FerroLean.Src.FerroUIReactiveUI.Platform
-/

namespace FerroLean.Src.FerroUIReactiveUI.Platform

def combinePair (a b : Option Nat) : Option (Nat × Nat) :=
  match a, b with
  | some x, some y => some (x, y)
  | _, _ => none

theorem combine_latest_emits_iff_both_slots_populated (a b : Option Nat) :
    (combinePair a b).isSome = (a.isSome && b.isSome) := by
  cases a <;> cases b <;> rfl

end FerroLean.Src.FerroUIReactiveUI.Platform
