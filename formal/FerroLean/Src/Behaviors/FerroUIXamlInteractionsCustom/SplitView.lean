/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.SplitView
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.SplitView

def isTriggered (ws wm hs hm : Bool) : Bool :=
  match ws, hs with
  | false, false => false
  | true, false => wm
  | false, true => hm
  | true, true => wm && hm

theorem split_view_trigger_combinator_and_cmp_duality (wm hm : Bool) (a b : Int) :
    isTriggered false wm false hm = false ∧
    isTriggered true wm false hm = wm ∧
    isTriggered false wm true hm = hm ∧
    isTriggered true wm true hm = (wm && hm) ∧
    (decide (a ≥ b) = !decide (a < b)) ∧
    (decide (a > b) = !decide (a ≤ b)) := by
  refine ⟨by cases wm <;> cases hm <;> decide, by cases wm <;> cases hm <;> decide,
    by cases wm <;> cases hm <;> decide, by cases wm <;> cases hm <;> decide, ?_, ?_⟩
  · by_cases h : a < b
    · have hn : ¬ (a ≥ b) := by omega
      simp [h, hn]
    · have hy : a ≥ b := by omega
      simp [h, hy]
  · by_cases h : a ≤ b
    · have hn : ¬ (a > b) := by omega
      simp [h, hn]
    · have hy : a > b := by omega
      simp [h, hy]

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.SplitView
