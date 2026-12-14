/-!
  # FerroLean.Src.FerroUIControls.SwipeControl
-/

namespace FerroLean.Src.FerroUIControls.SwipeControl

def swipeTrySetExec (count : Nat) : Option (Bool × Nat) :=
  if count > 1 then none else some (true, count)

def swipeTryAdd (isExec : Bool) (count : Nat) : Option (Bool × Nat) :=
  if isExec && count > 0 then none else some (isExec, count + 1)

theorem swipe_items_execute_mode_cardinality_le_1 (isExec : Bool) (count c' : Nat) (e' : Bool) :
    (swipeTrySetExec count = some (e', c') → e' = true → c' ≤ 1) ∧
    ((isExec = true → count ≤ 1) → swipeTryAdd isExec count = some (e', c') → e' = true → c' ≤ 1) := by
  unfold swipeTrySetExec swipeTryAdd
  constructor
  · intro h; split at h <;> cases h; intro _; omega
  · intro hinv h; split at h <;> cases h
    · intro he; subst he; rename_i hc; simp at hc; omega

end FerroLean.Src.FerroUIControls.SwipeControl
