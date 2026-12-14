/-!
  # FerroLean.Src.FerroUIEditCore.Completion
-/

namespace FerroLean.Src.FerroUIEditCore.Completion

def moveSel (cur : Nat) (delta : Int) (n : Nat) (wrap : Bool) : Nat :=
  if n == 0 then 0
  else if wrap then (((cur : Int) + delta) % (n : Int)).toNat
  else
    let next := (cur : Int) + delta
    if next < 0 then 0 else min (n - 1) next.toNat

theorem completion_list_move_selection_always_in_bounds (cur n : Nat) (delta : Int) (wrap : Bool)
    (hn : 0 < n) :
    moveSel cur delta n wrap < n := by
  unfold moveSel
  have hne : (n == 0) = false := beq_false_of_ne (by omega)
  simp only [hne, Bool.false_eq_true, ↓reduceIte]
  cases wrap
  · simp only [Bool.false_eq_true, ↓reduceIte]; split <;> omega
  · simp only [↓reduceIte]
    have hpos : (0 : Int) < (n : Int) := by omega
    have hmod1 : 0 ≤ ((cur : Int) + delta) % (n : Int) := Int.emod_nonneg _ (by omega)
    have hmod2 : ((cur : Int) + delta) % (n : Int) < (n : Int) := Int.emod_lt_of_pos _ hpos
    omega

end FerroLean.Src.FerroUIEditCore.Completion
