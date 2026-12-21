/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ItemsControl
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ItemsControl

def normTarget (count toIdx : Int) : Int :=
  if toIdx < 0 then count - 1 else toIdx

def admitMove (count fromIdx toIdx : Int) : Bool :=
  let t := normTarget count toIdx
  decide (0 ≤ fromIdx) && decide (fromIdx < count) &&
  decide (0 ≤ t) && decide (t < count) && decide (fromIdx ≠ t)

theorem move_item_target_normalization_and_empty_guard (count fromIdx toIdx : Int) :
    admitMove 0 fromIdx toIdx = false ∧
    (admitMove count fromIdx toIdx = true →
      0 < count ∧ 0 ≤ normTarget count toIdx ∧ normTarget count toIdx < count) := by
  unfold admitMove normTarget
  refine ⟨?_, ?_⟩
  · by_cases h1 : 0 ≤ fromIdx <;> by_cases h2 : fromIdx < 0 <;> simp [h1, h2]; omega
  · simp only [Bool.and_eq_true, decide_eq_true_eq]
    intro h; omega

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ItemsControl
