/-!
  # FerroLean.Src.FerroUIBase.MarkupTypes
-/

namespace FerroLean.Src.FerroUIBase.MarkupTypes

def admitCapacity (cap : Int) (count : Nat) : Bool :=
  decide (0 ≤ cap) && decide ((count : Int) ≤ cap)

theorem set_list_capacity_rejects_negative_and_under_count (cap : Int) (count : Nat) :
    (admitCapacity cap count = true ↔ (count : Int) ≤ cap) ∧
    (cap < 0 → admitCapacity cap count = false) := by
  unfold admitCapacity
  constructor
  · simp only [Bool.and_eq_true, decide_eq_true_eq]; omega
  · intro h; simp only [Bool.and_eq_false_iff, decide_eq_false_iff_not]; left; omega

end FerroLean.Src.FerroUIBase.MarkupTypes
