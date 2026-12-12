/-!
  # FerroLean.Src.FerroUI.ReactiveUI.ChangeSets
-/

namespace FerroLean.ReactiveUI.ChangeSets

inductive ChangeReason | add | remove | other deriving DecidableEq

def tallyChanges : List ChangeReason → Nat × Nat
  | [] => (0, 0)
  | .add :: tl => let (a, r) := tallyChanges tl; (a + 1, r)
  | .remove :: tl => let (a, r) := tallyChanges tl; (a, r + 1)
  | .other :: tl => tallyChanges tl

theorem reactive_change_set_adds_removes_bounded_by_len (xs : List ChangeReason) :
    (tallyChanges xs).1 + (tallyChanges xs).2 ≤ xs.length := by
  induction xs with
  | nil => simp [tallyChanges]
  | cons x tl ih =>
    cases x <;> simp [tallyChanges] <;> omega

end FerroLean.ReactiveUI.ChangeSets
