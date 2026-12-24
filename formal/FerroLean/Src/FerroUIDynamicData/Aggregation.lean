/-!
  # FerroLean.Src.FerroUIDynamicData.Aggregation
-/

namespace FerroLean.Src.FerroUIDynamicData.Aggregation

def isEmptyC (n : Nat) : Bool := decide (n = 0)
def isNotEmptyC (n : Nat) : Bool := decide (0 < n)

theorem dynamic_data_count_empty_complement_and_saturating_sub (n inc : Nat) :
    isEmptyC n = !(isNotEmptyC n) ∧
    isEmptyC 0 = true ∧
    (n + inc) - inc = n ∧
    0 - inc = 0 := by
  unfold isEmptyC isNotEmptyC
  cases n <;> simp

end FerroLean.Src.FerroUIDynamicData.Aggregation
