/-!
  # FerroLean.Src.FerroUIReactive.Linq
-/

namespace FerroLean.Src.FerroUIReactive.Linq

def takeForwarded : Nat → Nat → Nat
  | _, 0 => 0
  | 0, _ => 0
  | rem + 1, m + 1 => 1 + takeForwarded rem m

theorem take_count_sink_forwards_exact_min_items (n m : Nat) :
    takeForwarded n m = min n m ∧ takeForwarded 0 m = 0 := by
  refine ⟨?_, by cases m <;> rfl⟩
  induction n generalizing m with
  | zero => cases m <;> simp [takeForwarded]
  | succ k ih =>
    cases m with
    | zero => simp [takeForwarded]
    | succ j =>
      simp only [takeForwarded, ih j]
      omega

end FerroLean.Src.FerroUIReactive.Linq
